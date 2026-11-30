//! `midnight tidy`: fixes redundant parentheses in place using verified,
//! meaning-preserving byte-span edits from the checker.

use std::collections::{HashMap, HashSet};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use crate::check;
use crate::diag::{self, Diagnostic};
use crate::driver;
use crate::json::{self, Format, Object};
use crate::source::{self, FileId, SourceMap, Span};

/// Maximum number of edit-and-reload passes before stopping.
const MAX_PASSES: usize = 4;

/// Exit status when `--check` finds changes or an error occurs.
const FAILURE: u8 = 1;

/// One byte-range replacement within a single source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
    pub replacement: String,
}

/// A logical tidy fix reported as one line and applied atomically.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TidyChange {
    pub rule: &'static str,
    pub message: String,
    pub place: Span,
    pub edits: Vec<TextEdit>,
}

/// A change accepted during a pass, with coordinates anchored to that pass.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AppliedChange {
    file: String,
    line: u32,
    column: u32,
    rule: &'static str,
    message: String,
}

/// Runs `midnight tidy FILE [--check] [--format text|json]`.
pub fn run(path: &Path, check_only: bool, format: Format) -> u8 {
    let json = format == Format::Json;
    if json {
        print!("{}", json::first_line());
    }
    let report_stderr = |text: &str| {
        if json {
            eprint!("{}", json::first_line());
        }
        eprint!("{text}");
    };

    let root_text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            let name = path.to_string_lossy();
            let rendered = match format {
                Format::Text => format!("midnight: can't read `{name}`: {error}\n"),
                Format::Json => {
                    let mut line = Object::new("cant_read");
                    line.str("file", &name).str("message", &error.to_string());
                    line.line()
                }
            };
            report_stderr(&rendered);
            return FAILURE;
        }
    };

    let root_name = path.to_string_lossy().into_owned();
    let mut sources = SourceMap::new();
    let mut root = sources.add(root_name.clone(), path.to_owned(), root_text);
    let mut program = match source::load(&mut sources, root) {
        Ok(program) => program,
        Err(diagnostics) => {
            let rendered = render_diagnostics(&sources, &diagnostics, format);
            report_stderr(&rendered);
            return FAILURE;
        }
    };

    let mut initial_texts: HashMap<PathBuf, String> = HashMap::new();
    let mut current_texts: HashMap<PathBuf, String> = HashMap::new();
    for id in sources.file_ids() {
        if Some(id) == program.builtins {
            continue;
        }
        let file = sources.file(id);
        let key = source::canonical_key(&file.path);
        initial_texts
            .entry(key.clone())
            .or_insert_with(|| file.text.clone());
        current_texts
            .entry(key)
            .or_insert_with(|| file.text.clone());
    }
    let root_key = source::canonical_key(&sources.file(root).path);

    let mut applied_log: Vec<AppliedChange> = Vec::new();
    for _pass in 0..MAX_PASSES {
        let candidates = check::check_for_tidy(&program, &sources);
        let accepted = select_changes(candidates, &sources, program.builtins);
        if accepted.iter().all(Vec::is_empty) {
            break;
        }

        for (index, mut changes) in accepted.into_iter().enumerate() {
            if changes.is_empty() {
                continue;
            }
            let file_id = FileId(index as u32);
            let file = sources.file(file_id);

            changes.sort_by_key(|c| (c.place.start, c.place.end, c.rule));
            let mut file_edits = Vec::new();
            for change in &changes {
                let (line, column) = file.line_col(change.place.start);
                applied_log.push(AppliedChange {
                    file: file.name.clone(),
                    line,
                    column,
                    rule: change.rule,
                    message: change.message.clone(),
                });
                file_edits.extend(change.edits.iter().cloned());
            }

            let updated = apply_edits(&file.text, &file_edits);
            let key = source::canonical_key(&file.path);
            current_texts.insert(key, updated);
        }

        let next_root_text = current_texts
            .get(&root_key)
            .cloned()
            .unwrap_or_else(|| sources.file(root).text.clone());
        let mut next_sources = SourceMap::new();
        let next_root = next_sources.add(root_name.clone(), path.to_owned(), next_root_text);
        match source::load_with_overrides(&mut next_sources, next_root, &current_texts) {
            Ok(next_program) => {
                sources = next_sources;
                root = next_root;
                program = next_program;
            }
            Err(diagnostics) => {
                let rendered = match format {
                    Format::Text => format!(
                        "midnight: internal error: tidied output failed to parse\n{}",
                        render_diagnostics(&next_sources, &diagnostics, format)
                    ),
                    Format::Json => render_diagnostics(&next_sources, &diagnostics, format),
                };
                report_stderr(&rendered);
                return FAILURE;
            }
        }
    }

    let mut changed_files: Vec<FileId> = Vec::new();
    for id in sources.file_ids() {
        if Some(id) == program.builtins {
            continue;
        }
        let file = sources.file(id);
        let key = source::canonical_key(&file.path);
        let initial = initial_texts.get(&key).map(String::as_str);
        if initial != Some(file.text.as_str()) {
            changed_files.push(id);
        }
    }

    if !check_only {
        for &id in &changed_files {
            let file = sources.file(id);
            if let Err(error) = std::fs::write(&file.path, &file.text) {
                let message = driver::Message::CantWrite {
                    file: file.path.display().to_string(),
                    error: error.to_string(),
                };
                report_stderr(&message.render(format));
                return FAILURE;
            }
        }
    }

    let out = match format {
        Format::Text => format_text(&applied_log, changed_files.len(), check_only),
        Format::Json => format_json(&applied_log, changed_files.len(), check_only),
    };
    print!("{out}");

    if check_only && (!applied_log.is_empty() || !changed_files.is_empty()) {
        FAILURE
    } else {
        0
    }
}

fn render_diagnostics(sources: &SourceMap, diagnostics: &[Diagnostic], format: Format) -> String {
    match format {
        Format::Text => {
            let color = std::io::stderr().is_terminal();
            diag::render(sources, diagnostics, color)
        }
        Format::Json => diag::render_json(sources, diagnostics),
    }
}

/// Groups candidate changes by `FileId`, skips `<built-in>`, and selects
/// non-overlapping changes per file.
fn select_changes(
    candidates: Vec<TidyChange>,
    sources: &SourceMap,
    builtins: Option<FileId>,
) -> Vec<Vec<TidyChange>> {
    let mut per_file: Vec<Vec<TidyChange>> = vec![Vec::new(); sources.len()];
    for change in candidates {
        let file = change.place.file;
        if Some(file) == builtins {
            continue;
        }
        let Some(bucket) = per_file.get_mut(file.0 as usize) else {
            continue;
        };
        bucket.push(change);
    }

    per_file
        .into_iter()
        .enumerate()
        .map(|(index, changes)| {
            let file_id = FileId(index as u32);
            if changes.is_empty() || Some(file_id) == builtins {
                Vec::new()
            } else {
                select_for_file(&sources.file(file_id).text, file_id, changes)
            }
        })
        .collect()
}

/// Sorts, deduplicates, validates, and atomically accepts non-overlapping
/// changes for a single file.
fn select_for_file(text: &str, file_id: FileId, changes: Vec<TidyChange>) -> Vec<TidyChange> {
    let mut valid: Vec<TidyChange> = Vec::new();
    for mut change in changes {
        if change.edits.is_empty()
            || change.place.file != file_id
            || !change.edits.iter().all(|e| e.file == file_id)
        {
            continue;
        }
        change.edits.sort_by(|a, b| {
            a.start
                .cmp(&b.start)
                .then(a.end.cmp(&b.end))
                .then_with(|| a.replacement.cmp(&b.replacement))
        });
        if !edits_valid(text, &change.edits) {
            continue;
        }
        valid.push(change);
    }

    valid.sort_by_key(change_sort_key);

    let mut seen: HashSet<Vec<(u32, u32, String)>> = HashSet::new();
    let mut accepted: Vec<TidyChange> = Vec::new();
    let mut accepted_ranges: Vec<(u32, u32)> = Vec::new();

    for change in valid {
        let key: Vec<(u32, u32, String)> = change
            .edits
            .iter()
            .map(|e| (e.start, e.end, e.replacement.clone()))
            .collect();
        if !seen.insert(key) {
            continue;
        }
        let conflicts = change.edits.iter().any(|edit| {
            accepted_ranges
                .iter()
                .any(|&(a, b)| ranges_conflict(edit.start, edit.end, a, b))
        });
        if conflicts {
            continue;
        }
        for edit in &change.edits {
            accepted_ranges.push((edit.start, edit.end));
        }
        accepted.push(change);
    }

    accepted
}

fn change_sort_key(change: &TidyChange) -> (u32, u32, u32, u32, &'static str) {
    let min_start = change.edits.iter().map(|e| e.start).min().unwrap_or(0);
    let max_end = change.edits.iter().map(|e| e.end).max().unwrap_or(0);
    (
        min_start,
        max_end,
        change.place.start,
        change.place.end,
        change.rule,
    )
}

/// Whether every edit in `sorted_edits` is in bounds on UTF-8 char boundaries
/// and no two edits within the same change conflict.
fn edits_valid(text: &str, sorted_edits: &[TextEdit]) -> bool {
    for (i, edit) in sorted_edits.iter().enumerate() {
        let start = edit.start as usize;
        let end = edit.end as usize;
        if start > end
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            return false;
        }
        if let Some(prev) = i.checked_sub(1).and_then(|p| sorted_edits.get(p))
            && ranges_conflict(prev.start, prev.end, edit.start, edit.end)
        {
            return false;
        }
    }
    true
}

/// Whether two half-open byte ranges conflict (overlap, identical empty span,
/// or an empty span strictly inside a non-empty span).
fn ranges_conflict(a_start: u32, a_end: u32, b_start: u32, b_end: u32) -> bool {
    (a_start < b_end && b_start < a_end)
        || (a_start == a_end && b_start == b_end && a_start == b_start)
        || (a_start == a_end && b_start < a_start && a_start < b_end)
        || (b_start == b_end && a_start < b_start && b_start < a_end)
}

/// Applies disjoint, in-bounds UTF-8 `edits` to `text`, inserting a space
/// where a deletion would otherwise glue adjacent tokens.
fn apply_edits(text: &str, edits: &[TextEdit]) -> String {
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|e| (e.start, e.end));

    let mut out = String::with_capacity(text.len());
    let mut cursor: usize = 0;
    let bytes = text.as_bytes();

    for (index, edit) in sorted.iter().enumerate() {
        let start = edit.start as usize;
        let end = edit.end as usize;
        out.push_str(&text[cursor..start]);
        if edit.replacement.is_empty() {
            let prev = out.as_bytes().last().copied();
            let (next, next_next) = next_surviving_bytes(bytes, &sorted, index + 1, end);
            if needs_separator(prev, next, next_next) {
                out.push(' ');
            }
        } else {
            out.push_str(&edit.replacement);
        }
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Returns the next two surviving bytes following an edit ending at `pos`,
/// taking into account any subsequent edits starting at or after `pos`.
fn next_surviving_bytes(
    text: &[u8],
    edits: &[TextEdit],
    mut next_idx: usize,
    mut pos: usize,
) -> (Option<u8>, Option<u8>) {
    let mut found = [None, None];
    let mut count = 0;

    while count < 2 {
        if let Some(edit) = edits.get(next_idx) {
            let edit_start = edit.start as usize;
            let edit_end = edit.end as usize;
            if pos < edit_start {
                for &b in &text[pos..edit_start] {
                    found[count] = Some(b);
                    count += 1;
                    if count == 2 {
                        return (found[0], found[1]);
                    }
                }
            }
            for &b in edit.replacement.as_bytes() {
                found[count] = Some(b);
                count += 1;
                if count == 2 {
                    return (found[0], found[1]);
                }
            }
            pos = edit_end;
            next_idx += 1;
        } else {
            for &b in &text[pos..] {
                found[count] = Some(b);
                count += 1;
                if count == 2 {
                    return (found[0], found[1]);
                }
            }
            break;
        }
    }

    (found[0], found[1])
}

fn is_ascii_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn needs_separator(prev: Option<u8>, next: Option<u8>, next_next: Option<u8>) -> bool {
    let (Some(prev), Some(next)) = (prev, next) else {
        return false;
    };
    if is_ascii_word(prev) {
        is_ascii_word(next) || next == b'?' || (next == b'!' && next_next != Some(b'='))
    } else if matches!(prev, b'?' | b'!' | b'@' | b'"' | b'\'') {
        is_ascii_word(next)
    } else {
        false
    }
}

fn counted(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

fn format_text(changes: &[AppliedChange], changed_files: usize, check_only: bool) -> String {
    if changes.is_empty() {
        return String::new();
    }
    let prefixes: Vec<String> = changes
        .iter()
        .map(|c| format!("{}:{}:{}", c.file, c.line, c.column))
        .collect();
    let width = prefixes
        .iter()
        .map(|p| p.chars().count())
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for (prefix, change) in prefixes.iter().zip(changes) {
        let pad = " ".repeat(width - prefix.chars().count());
        out.push_str(&format!("{prefix}{pad}  {}\n", change.message));
    }
    let files = counted(changed_files, "file");
    let count = counted(changes.len(), "change");
    if check_only {
        out.push_str(&format!("{files} would change, {count}\n"));
    } else {
        out.push_str(&format!("tidied {files}, {count}\n"));
    }
    out
}

fn format_json(changes: &[AppliedChange], changed_files: usize, check_only: bool) -> String {
    let mut out = String::new();
    for change in changes {
        let mut line = Object::new("tidy_change");
        line.str("file", &change.file)
            .int("line", i64::from(change.line))
            .int("column", i64::from(change.column))
            .str("rule", change.rule)
            .str("message", &change.message);
        out.push_str(&line.line());
    }
    let mut summary = Object::new("tidy");
    summary
        .bool("check", check_only)
        .int("files", changed_files as i64)
        .int("changes", changes.len() as i64)
        .bool("written", !check_only && changed_files > 0);
    out.push_str(&summary.line());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(start: u32, end: u32, replacement: &str) -> TextEdit {
        TextEdit {
            file: FileId(0),
            start,
            end,
            replacement: replacement.to_string(),
        }
    }

    fn delete_parens(text: &str) -> String {
        let start = text.find("()").expect("contains ()") as u32;
        apply_edits(text, &[edit(start, start + 2, "")])
    }

    #[test]
    fn apply_edits_token_gluing_boundaries() {
        assert_eq!(delete_parens("flag()? 1 : 2"), "flag ? 1 : 2");
        assert_eq!(delete_parens("xs.each()do |x| end"), "xs.each do |x| end");
        assert_eq!(delete_parens("def foo()end"), "def foo end");
        assert_eq!(delete_parens("def -@()end"), "def -@ end");
        assert_eq!(delete_parens("ready?()if c"), "ready? if c");
        assert_eq!(delete_parens("reset!()if c"), "reset! if c");
        assert_eq!(delete_parens("flag()!= true"), "flag!= true");
        assert_eq!(delete_parens("flag()!x"), "flag !x");
        assert_eq!(delete_parens("ready?().to_s"), "ready?.to_s");
        assert_eq!(delete_parens("\"#{foo()}\""), "\"#{foo}\"");

        // Command parens followed directly by a keyword with string/char literal before `)`.
        assert_eq!(
            apply_edits("puts(\"hi\")if c", &[edit(4, 5, " "), edit(9, 10, "")]),
            "puts \"hi\" if c"
        );
        assert_eq!(
            apply_edits("puts('a')if c", &[edit(4, 5, " "), edit(8, 9, "")]),
            "puts 'a' if c"
        );

        // Nested deletions: `puts(foo())if c` -> `puts foo if c` (single space).
        assert_eq!(
            apply_edits(
                "puts(foo())if c",
                &[edit(4, 5, " "), edit(8, 10, ""), edit(10, 11, "")],
            ),
            "puts foo if c"
        );
        // Same with trailing horizontal whitespace before `)`.
        assert_eq!(
            apply_edits(
                "puts(foo() )if c",
                &[edit(4, 5, " "), edit(8, 10, ""), edit(10, 12, "")],
            ),
            "puts foo if c"
        );
    }

    #[test]
    fn apply_edits_preserves_utf8_content() {
        let text = "puts(\"café — 🌙\", foo())\n";
        let open = text.find('(').unwrap() as u32;
        let inner = text.find("()").unwrap() as u32;
        let close = text.rfind(')').unwrap() as u32;
        let result = apply_edits(
            text,
            &[
                edit(open, open + 1, " "),
                edit(inner, inner + 2, ""),
                edit(close, close + 1, ""),
            ],
        );
        assert_eq!(result, "puts \"café — 🌙\", foo\n");
    }

    #[test]
    fn select_for_file_dedups_sorts_and_rejects_overlaps_atomically() {
        let text = "puts(foo())if c\n";
        let file = FileId(0);

        let puts_change = TidyChange {
            rule: "command_parens",
            message: "removed parentheses on `puts`".to_string(),
            place: Span::new(file, 4, 11),
            edits: vec![edit(10, 11, ""), edit(4, 5, " ")],
        };
        let puts_dup = TidyChange {
            rule: "command_parens",
            message: "removed parentheses on `puts`".to_string(),
            place: Span::new(file, 4, 11),
            edits: vec![edit(4, 5, " "), edit(10, 11, "")],
        };
        let foo_change = TidyChange {
            rule: "call_parens",
            message: "removed `()` on `foo`".to_string(),
            place: Span::new(file, 8, 10),
            edits: vec![edit(8, 10, "")],
        };
        // First edit [6, 7) is disjoint, but second edit [10, 11) overlaps
        // puts_change; the whole change must be rejected atomically.
        let overlapping_multi = TidyChange {
            rule: "call_parens",
            message: "overlapping".to_string(),
            place: Span::new(file, 6, 11),
            edits: vec![edit(6, 7, "x"), edit(10, 11, "")],
        };

        let accepted = select_for_file(
            text,
            file,
            vec![foo_change, puts_dup, overlapping_multi, puts_change],
        );
        assert_eq!(accepted.len(), 2);
        assert_eq!(accepted[0].rule, "command_parens");
        assert_eq!(accepted[1].rule, "call_parens");
        assert_eq!(accepted[0].edits, vec![edit(4, 5, " "), edit(10, 11, "")]);
    }

    #[test]
    fn select_for_file_rejects_non_char_boundary_and_oob_edits() {
        let text = "café()\n";
        let file = FileId(0);
        // `é` spans bytes 3..5; byte 4 is not a UTF-8 char boundary.
        let bad_utf8 = TidyChange {
            rule: "call_parens",
            message: "bad utf8".to_string(),
            place: Span::new(file, 4, 6),
            edits: vec![edit(4, 6, "")],
        };
        let oob = TidyChange {
            rule: "call_parens",
            message: "oob".to_string(),
            place: Span::new(file, 5, 99),
            edits: vec![edit(5, 99, "")],
        };
        let good = TidyChange {
            rule: "call_parens",
            message: "good".to_string(),
            place: Span::new(file, 5, 7),
            edits: vec![edit(5, 7, "")],
        };
        let accepted = select_for_file(text, file, vec![bad_utf8, oob, good]);
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].message, "good");
    }

    #[test]
    fn format_text_empty_singular_plural_and_unicode_alignment() {
        assert_eq!(format_text(&[], 0, false), "");
        assert_eq!(format_text(&[], 0, true), "");

        let one = vec![AppliedChange {
            file: "a.12am".to_string(),
            line: 2,
            column: 9,
            rule: "def_parens",
            message: "removed `()` on `def f`".to_string(),
        }];
        assert_eq!(
            format_text(&one, 1, false),
            "a.12am:2:9  removed `()` on `def f`\ntidied 1 file, 1 change\n"
        );
        assert_eq!(
            format_text(&one, 1, true),
            "a.12am:2:9  removed `()` on `def f`\n1 file would change, 1 change\n"
        );

        let many = vec![
            AppliedChange {
                file: "café.12am".to_string(),
                line: 4,
                column: 10,
                rule: "def_parens",
                message: "removed `()` on `def reset`".to_string(),
            },
            AppliedChange {
                file: "move.12am".to_string(),
                line: 18,
                column: 14,
                rule: "call_parens",
                message: "removed `()` on `e.despawn`".to_string(),
            },
            AppliedChange {
                file: "move.12am".to_string(),
                line: 25,
                column: 6,
                rule: "command_parens",
                message: "removed parentheses on `spawn`".to_string(),
            },
        ];
        // "café.12am:4:10" is 14 Unicode scalars (15 bytes); "move.12am:18:14" is 15.
        let expected = "\
café.12am:4:10   removed `()` on `def reset`
move.12am:18:14  removed `()` on `e.despawn`
move.12am:25:6   removed parentheses on `spawn`
tidied 2 files, 3 changes
";
        assert_eq!(format_text(&many, 2, false), expected);
    }

    #[test]
    fn format_json_empty_and_with_changes() {
        assert_eq!(
            format_json(&[], 0, false),
            "{\"kind\":\"tidy\",\"check\":false,\"files\":0,\"changes\":0,\"written\":false}\n"
        );
        assert_eq!(
            format_json(&[], 0, true),
            "{\"kind\":\"tidy\",\"check\":true,\"files\":0,\"changes\":0,\"written\":false}\n"
        );

        let changes = vec![
            AppliedChange {
                file: "move.12am".to_string(),
                line: 4,
                column: 10,
                rule: "def_parens",
                message: "removed `()` on `def reset`".to_string(),
            },
            AppliedChange {
                file: "move.12am".to_string(),
                line: 18,
                column: 14,
                rule: "call_parens",
                message: "removed `()` on `e.despawn`".to_string(),
            },
        ];
        let expected_write = concat!(
            "{\"kind\":\"tidy_change\",\"file\":\"move.12am\",\"line\":4,\"column\":10,\"rule\":\"def_parens\",\"message\":\"removed `()` on `def reset`\"}\n",
            "{\"kind\":\"tidy_change\",\"file\":\"move.12am\",\"line\":18,\"column\":14,\"rule\":\"call_parens\",\"message\":\"removed `()` on `e.despawn`\"}\n",
            "{\"kind\":\"tidy\",\"check\":false,\"files\":1,\"changes\":2,\"written\":true}\n",
        );
        assert_eq!(format_json(&changes, 1, false), expected_write);

        let expected_check = concat!(
            "{\"kind\":\"tidy_change\",\"file\":\"move.12am\",\"line\":4,\"column\":10,\"rule\":\"def_parens\",\"message\":\"removed `()` on `def reset`\"}\n",
            "{\"kind\":\"tidy_change\",\"file\":\"move.12am\",\"line\":18,\"column\":14,\"rule\":\"call_parens\",\"message\":\"removed `()` on `e.despawn`\"}\n",
            "{\"kind\":\"tidy\",\"check\":true,\"files\":1,\"changes\":2,\"written\":false}\n",
        );
        assert_eq!(format_json(&changes, 1, true), expected_check);
    }
}
