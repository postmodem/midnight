//! Source path validation and exact-name resolution.
//!
//! Used by both `require` (in [`crate::source`]) and asset declarations
//! (`Image`, `Sheet` in [`crate::check`]).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::diag::Diagnostic;
use crate::source::{FileId, SourceMap, Span};

const CHAR_SET_LABEL: &str =
    "use letters, digits, \"_\", \"-\", \".\" and spaces, and rename the file to match";

/// The kind of declaration that named a source path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    /// A `require "path"` statement; `stmt_span` covers the whole statement
    /// (used for `can't find`), while other path errors point at the string.
    Require { stmt_span: Span },
    /// An `Image("path")` or `Sheet("path", …)` declaration; every path error
    /// points at the string.
    Image,
}

/// The result of matching one path part against a directory's entry names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryMatch {
    /// An entry matched byte for byte.
    Exact,
    /// No exact match, but at least one entry differed only in ASCII letter
    /// case; carries the first such entry in byte order.
    CaseMismatch(String),
    /// No entry matched, even ignoring ASCII case.
    Missing,
}

/// A source path that passed validation, exact-name lookup, and confinement
/// to the program's directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedFile {
    /// Path on disk to open (preserving symlink names in source).
    pub disk: PathBuf,
    /// Path as shown in diagnostics: relative to the directory the root file
    /// was named in.
    pub display: String,
    /// Canonical path on disk, inside the program's directory.
    pub canonical: PathBuf,
}

/// The program's directory: the canonical directory holding `root_file` after
/// resolving every symbolic link in its path, the file's own included.
///
/// Falls back cleanly when `root_file` does not exist on disk (for instance in
/// synthetic unit tests).
pub fn program_dir(root_file: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(root_file) {
        return canonical
            .parent()
            .map_or_else(|| PathBuf::from("/"), Path::to_path_buf);
    }
    match root_file.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => {
            if let Ok(canonical) = fs::canonicalize(dir) {
                canonical
            } else if dir.is_absolute() {
                dir.to_path_buf()
            } else if let Ok(cwd) = std::env::current_dir() {
                cwd.join(dir)
            } else {
                dir.to_path_buf()
            }
        }
        _ => match std::env::current_dir() {
            Ok(cwd) => fs::canonicalize(&cwd).unwrap_or(cwd),
            Err(_) => PathBuf::from("."),
        },
    }
}

/// Matches `part` against a directory's entry names byte for byte.
///
/// When no entry matches exactly, returns [`EntryMatch::CaseMismatch`] with
/// the first entry in byte order that differs only in ASCII letter case, or
/// [`EntryMatch::Missing`] when there is none.
pub fn match_entry(entries: &[String], part: &str) -> EntryMatch {
    let mut mismatch: Option<&str> = None;
    for entry in entries {
        if entry == part {
            return EntryMatch::Exact;
        }
        if entry.eq_ignore_ascii_case(part) && mismatch.is_none_or(|best| entry.as_str() < best) {
            mismatch = Some(entry.as_str());
        }
    }
    match mismatch {
        Some(name) => EntryMatch::CaseMismatch(name.to_string()),
        None => EntryMatch::Missing,
    }
}

/// Validates a path written in source and returns its `/`-separated parts.
///
/// Checks rules from left to right and reports the first rule broken at
/// `path_span`.
pub fn validate_parts(written: &str, path_span: Span) -> Result<Vec<&str>, Diagnostic> {
    if written.starts_with('/') {
        return Err(Diagnostic::new("a path in source is relative", path_span)
            .label("name the file from this file's directory"));
    }
    if written.is_empty() {
        return Err(Diagnostic::new("a path has an empty part", path_span)
            .label("parts are names with one \"/\" between them"));
    }
    let mut parts = Vec::new();
    for part in written.split('/') {
        if part.is_empty() {
            return Err(Diagnostic::new("a path has an empty part", path_span)
                .label("parts are names with one \"/\" between them"));
        }
        if part == "." || part == ".." {
            return Err(
                Diagnostic::new(format!("a path can't have `{part}`"), path_span)
                    .label("a file names files in its own directory or below it"),
            );
        }
        if part.starts_with(' ') {
            return Err(Diagnostic::new(
                "a part of a path can't begin or end with a space",
                path_span,
            )
            .label(CHAR_SET_LABEL));
        }
        for ch in part.chars() {
            if ch == '\\' {
                return Err(
                    Diagnostic::new("a path separates its parts with `/`", path_span)
                        .label("write `/` on every system"),
                );
            }
            if !is_allowed_part_char(ch) {
                let shown = if ch.is_control() {
                    format!("U+{:04X}", ch as u32)
                } else {
                    format!("`{ch}`")
                };
                return Err(
                    Diagnostic::new(format!("a path can't have {shown}"), path_span)
                        .label(CHAR_SET_LABEL),
                );
            }
        }
        if part.ends_with(' ') {
            return Err(Diagnostic::new(
                "a part of a path can't begin or end with a space",
                path_span,
            )
            .label(CHAR_SET_LABEL));
        }
        if part.ends_with('.') {
            return Err(
                Diagnostic::new("a part of a path can't end with `.`", path_span)
                    .label(CHAR_SET_LABEL),
            );
        }
        parts.push(part);
    }
    Ok(parts)
}

/// Validates and resolves `written` relative to `from_file`, checking exact
/// entry names on disk and confinement to `sources.program_dir()`.
pub fn resolve_source_path(
    sources: &SourceMap,
    from_file: FileId,
    written: &str,
    path_span: Span,
    kind: PathKind,
) -> Result<ResolvedFile, Diagnostic> {
    let parts = validate_parts(written, path_span)?;
    let mut lookup: Vec<String> = parts.iter().map(|s| (*s).to_string()).collect();
    if matches!(kind, PathKind::Require { .. })
        && let Some(last) = lookup.last_mut()
    {
        last.push_str(".12am");
    }
    let rel = lookup.join("/");
    let from = sources.file(from_file);
    let display = sibling(Path::new(&from.name), &rel)
        .to_string_lossy()
        .into_owned();

    let mut dir = if sources.root() == Some(from_file) {
        sources.program_dir().to_path_buf()
    } else {
        file_dir(&from.path)
    };

    for part in &lookup {
        let read_dir = match fs::read_dir(&dir) {
            Ok(iter) => iter,
            Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                return Err(cant_find(&display, written, path_span, kind, None));
            }
            Err(err) => {
                if let Ok(canon_dir) = fs::canonicalize(&dir)
                    && !canon_dir.starts_with(sources.program_dir())
                {
                    return Err(outside_program_dir(&display, path_span, sources));
                }
                return Err(Diagnostic::new(
                    format!("can't read `{display}`: {err}"),
                    path_span,
                ));
            }
        };
        let mut entries = Vec::new();
        for entry in read_dir {
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    return Err(Diagnostic::new(
                        format!("can't read `{display}`: {err}"),
                        path_span,
                    ));
                }
            };
            if let Ok(name) = entry.file_name().into_string() {
                entries.push(name);
            }
        }
        match match_entry(&entries, part) {
            EntryMatch::Exact => {
                dir.push(part);
            }
            EntryMatch::CaseMismatch(actual) => {
                return Err(cant_find(&display, written, path_span, kind, Some(actual)));
            }
            EntryMatch::Missing => {
                return Err(cant_find(&display, written, path_span, kind, None));
            }
        }
    }

    let disk = dir;
    match fs::metadata(&disk) {
        Ok(meta) if meta.is_dir() => {
            return Err(Diagnostic::new(
                format!("`{display}` is a directory"),
                path_span,
            ));
        }
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Err(cant_find(&display, written, path_span, kind, None));
        }
        Err(err) => {
            return Err(Diagnostic::new(
                format!("can't read `{display}`: {err}"),
                path_span,
            ));
        }
    }

    let canonical = match fs::canonicalize(&disk) {
        Ok(canonical) => canonical,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Err(cant_find(&display, written, path_span, kind, None));
        }
        Err(err) => {
            return Err(Diagnostic::new(
                format!("can't read `{display}`: {err}"),
                path_span,
            ));
        }
    };

    if !canonical.starts_with(sources.program_dir()) {
        return Err(outside_program_dir(&display, path_span, sources));
    }

    Ok(ResolvedFile {
        disk,
        display,
        canonical,
    })
}

fn is_allowed_part_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ' ')
}

fn cant_find(
    display: &str,
    written: &str,
    path_span: Span,
    kind: PathKind,
    actual: Option<String>,
) -> Diagnostic {
    let (span, default_label) = match kind {
        PathKind::Require { stmt_span } => (stmt_span, format!("required here as \"{written}\"")),
        PathKind::Image => (path_span, format!("declared here as \"{written}\"")),
    };
    let label = match actual {
        Some(name) => format!("the file is named `{name}`"),
        None => default_label,
    };
    Diagnostic::new(format!("can't find `{display}`"), span).label(label)
}

fn outside_program_dir(display: &str, path_span: Span, sources: &SourceMap) -> Diagnostic {
    Diagnostic::new(
        format!("`{display}` is outside the program's directory"),
        path_span,
    )
    .label(format!(
        "a symbolic link on the way leads out of {}",
        sources.program_dir_display()
    ))
}

/// `name` in the directory that holds `file`.
fn sibling(file: &Path, name: &str) -> PathBuf {
    match file.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(name),
        _ => PathBuf::from(name),
    }
}

/// The directory holding `file`, or `.` when `file` has no parent component.
fn file_dir(file: &Path) -> PathBuf {
    match file.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::source;

    fn dummy_span() -> Span {
        Span::new(FileId(0), 0, 1)
    }

    struct ScratchDir {
        path: PathBuf,
    }

    impl ScratchDir {
        fn new(tag: &str) -> ScratchDir {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "midnight-path-test-{tag}-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch dir");
            ScratchDir { path }
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn match_entry_exact_case_mismatch_and_missing() {
        let ci_listing = vec!["Hero.png".to_string()];
        assert_eq!(
            match_entry(&ci_listing, "hero.png"),
            EntryMatch::CaseMismatch("Hero.png".to_string())
        );
        assert_eq!(match_entry(&ci_listing, "Hero.png"), EntryMatch::Exact);
        assert_eq!(match_entry(&ci_listing, "other.png"), EntryMatch::Missing);

        // Multiple case-different entries (as on a case-sensitive filesystem):
        // first in byte order wins regardless of listing order.
        let cs_listing_a = vec!["Hero.png".to_string(), "HERO.png".to_string()];
        assert_eq!(
            match_entry(&cs_listing_a, "hero.png"),
            EntryMatch::CaseMismatch("HERO.png".to_string())
        );
        let cs_listing_b = vec!["HERO.png".to_string(), "Hero.png".to_string()];
        assert_eq!(
            match_entry(&cs_listing_b, "hero.png"),
            EntryMatch::CaseMismatch("HERO.png".to_string())
        );

        // Exact match always wins even when case-mismatched entries appear first.
        let both = vec![
            "HERO.png".to_string(),
            "Hero.png".to_string(),
            "hero.png".to_string(),
        ];
        assert_eq!(match_entry(&both, "hero.png"), EntryMatch::Exact);
    }

    #[test]
    fn validate_parts_accepts_valid_paths() {
        assert_eq!(
            validate_parts("hero.png", dummy_span()).unwrap(),
            ["hero.png"]
        );
        assert_eq!(
            validate_parts("art/my hero_01-a.png", dummy_span()).unwrap(),
            ["art", "my hero_01-a.png"]
        );
        assert_eq!(
            validate_parts(".hidden/a..b.png", dummy_span()).unwrap(),
            [".hidden", "a..b.png"]
        );
    }

    #[test]
    fn validate_parts_reports_first_rule_broken_left_to_right() {
        let check_err = |written: &str, msg: &str, label: &str| {
            let err = validate_parts(written, dummy_span())
                .expect_err(&format!("expected `{written}` to fail"));
            assert_eq!(err.message, msg, "for `{written}`");
            assert_eq!(err.label.as_deref(), Some(label), "for `{written}`");
        };

        // 1. Begins with `/`
        check_err(
            "/art/hero.png",
            "a path in source is relative",
            "name the file from this file's directory",
        );
        check_err(
            "/a\\b",
            "a path in source is relative",
            "name the file from this file's directory",
        );

        // 2. Contains `\`
        check_err(
            "art\\hero.png",
            "a path separates its parts with `/`",
            "write `/` on every system",
        );
        check_err(
            "\\hero.png",
            "a path separates its parts with `/`",
            "write `/` on every system",
        );
        check_err(
            "a\\b ",
            "a path separates its parts with `/`",
            "write `/` on every system",
        );

        // 3. Empty part
        check_err(
            "",
            "a path has an empty part",
            "parts are names with one \"/\" between them",
        );
        check_err(
            "a//b",
            "a path has an empty part",
            "parts are names with one \"/\" between them",
        );
        check_err(
            "art/",
            "a path has an empty part",
            "parts are names with one \"/\" between them",
        );
        check_err(
            "a//b\\c",
            "a path has an empty part",
            "parts are names with one \"/\" between them",
        );

        // 4. `.` or `..`
        check_err(
            ".",
            "a path can't have `.`",
            "a file names files in its own directory or below it",
        );
        check_err(
            "..",
            "a path can't have `..`",
            "a file names files in its own directory or below it",
        );
        check_err(
            "art/../hero.png",
            "a path can't have `..`",
            "a file names files in its own directory or below it",
        );
        check_err(
            "../a\\b",
            "a path can't have `..`",
            "a file names files in its own directory or below it",
        );

        // 5. Character outside the allowed set
        check_err("art/hé.png", "a path can't have `é`", CHAR_SET_LABEL);
        check_err("a:b/..", "a path can't have `:`", CHAR_SET_LABEL);
        check_err("a\nb", "a path can't have U+000A", CHAR_SET_LABEL);
        check_err("é\\a", "a path can't have `é`", CHAR_SET_LABEL);

        // 6. Begins or ends with a space
        check_err(
            " hero.png",
            "a part of a path can't begin or end with a space",
            CHAR_SET_LABEL,
        );
        check_err(
            "art/hero.png ",
            "a part of a path can't begin or end with a space",
            CHAR_SET_LABEL,
        );
        check_err(
            " a\\b",
            "a part of a path can't begin or end with a space",
            CHAR_SET_LABEL,
        );

        // 7. Ends with `.`
        check_err(
            "hero.",
            "a part of a path can't end with `.`",
            CHAR_SET_LABEL,
        );
        check_err(
            "art./hero.png",
            "a part of a path can't end with `.`",
            CHAR_SET_LABEL,
        );
        check_err("...", "a part of a path can't end with `.`", CHAR_SET_LABEL);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_outside_inside_and_rooted_through_symlink() {
        use std::os::unix::fs::symlink;

        let scratch = ScratchDir::new("symlinks");
        let prog = scratch.path.join("prog");
        let sibling_prefix = scratch.path.join("prog_outside");
        fs::create_dir_all(prog.join("sub")).unwrap();
        fs::create_dir_all(&sibling_prefix).unwrap();

        let root_path = prog.join("main.12am");
        fs::write(&root_path, "puts 1\n").unwrap();
        fs::write(prog.join("sub/real.png"), b"png").unwrap();
        fs::write(sibling_prefix.join("secret.png"), b"no").unwrap();

        // Symlink inside program directory -> accepted
        symlink("sub/real.png", prog.join("inside.png")).unwrap();
        // Symlink pointing outside (into sibling dir sharing a name prefix) -> refused
        symlink(sibling_prefix.join("secret.png"), prog.join("outside.png")).unwrap();
        // Symlinked directory pointing outside -> refused
        symlink(&sibling_prefix, prog.join("escape_dir")).unwrap();
        // Broken symlink -> can't find
        symlink("sub/does_not_exist.png", prog.join("broken.png")).unwrap();
        // Symlinked directory pointing to prog -> root named through symlinked dir
        let linked_dir = scratch.path.join("link_to_prog");
        symlink(&prog, &linked_dir).unwrap();
        // Root file itself is a symlink -> program_dir resolves through the file's link too
        let linked_root_file = scratch.path.join("entry.12am");
        symlink(&root_path, &linked_root_file).unwrap();

        let mut sources = SourceMap::new();
        let root = sources.add(
            "prog/main.12am".to_string(),
            root_path.clone(),
            "puts 1\n".to_string(),
        );
        let span = Span::new(root, 0, 1);

        let inside = resolve_source_path(&sources, root, "inside.png", span, PathKind::Image)
            .expect("symlink staying inside program_dir is allowed");
        assert_eq!(inside.display, "prog/inside.png");
        assert_eq!(
            inside.canonical,
            fs::canonicalize(prog.join("sub/real.png")).unwrap()
        );

        let expected_label = format!(
            "a symbolic link on the way leads out of {}",
            sources.program_dir_display()
        );
        let err = resolve_source_path(&sources, root, "outside.png", span, PathKind::Image)
            .expect_err("symlink escaping program_dir must fail");
        assert_eq!(
            err.message,
            "`prog/outside.png` is outside the program's directory"
        );
        assert_eq!(err.label.as_deref(), Some(expected_label.as_str()));

        let dir_escape = resolve_source_path(
            &sources,
            root,
            "escape_dir/secret.png",
            span,
            PathKind::Image,
        )
        .expect_err("symlinked directory escaping program_dir must fail");
        assert_eq!(
            dir_escape.message,
            "`prog/escape_dir/secret.png` is outside the program's directory"
        );
        assert_eq!(dir_escape.label.as_deref(), Some(expected_label.as_str()));

        let broken = resolve_source_path(&sources, root, "broken.png", span, PathKind::Image)
            .expect_err("broken symlink must report can't find");
        assert_eq!(broken.message, "can't find `prog/broken.png`");
        assert_eq!(
            broken.label.as_deref(),
            Some("declared here as \"broken.png\"")
        );

        // Root file named through a symlinked directory: program_dir resolves to real prog.
        let mut linked_sources = SourceMap::new();
        let linked_root = linked_sources.add(
            "link_to_prog/main.12am".to_string(),
            linked_dir.join("main.12am"),
            "puts 1\n".to_string(),
        );
        assert_eq!(
            linked_sources.program_dir(),
            fs::canonicalize(&prog).unwrap()
        );
        let ok = resolve_source_path(
            &linked_sources,
            linked_root,
            "inside.png",
            Span::new(linked_root, 0, 1),
            PathKind::Image,
        )
        .expect("sibling resolves when root is named through a linked directory");
        assert_eq!(ok.display, "link_to_prog/inside.png");

        // Root file itself is a symlink: program_dir resolves to real prog.
        let mut file_link_sources = SourceMap::new();
        let file_link_root = file_link_sources.add(
            "entry.12am".to_string(),
            linked_root_file,
            "puts 1\n".to_string(),
        );
        assert_eq!(
            file_link_sources.program_dir(),
            fs::canonicalize(&prog).unwrap()
        );
        let ok = resolve_source_path(
            &file_link_sources,
            file_link_root,
            "inside.png",
            Span::new(file_link_root, 0, 1),
            PathKind::Image,
        )
        .expect("sibling resolves when root file itself is a symlink");
        assert_eq!(ok.display, "inside.png");
    }

    #[test]
    fn require_diagnostics_same_across_naming_forms() {
        let scratch = ScratchDir::new("cwd");
        let prog = scratch.path.join("app");
        fs::create_dir_all(&prog).unwrap();
        let main_path = prog.join("main.12am");
        let src = "require \"../escape\"\nrequire \"Helper\"\nrequire \"dot.\"\n";
        fs::write(&main_path, src).unwrap();
        fs::write(prog.join("helper.12am"), "puts 1\n").unwrap();

        let load_with = |name: &str, path: PathBuf| {
            let mut sources = SourceMap::new();
            let root = sources.add(name.to_string(), path, src.to_string());
            source::load(&mut sources, root).expect_err("expected errors")
        };

        let from_parent = load_with("app/main.12am", main_path.clone());
        let from_self = load_with("main.12am", main_path);

        assert_eq!(from_parent.len(), 3);
        assert_eq!(from_self.len(), 3);

        // First error: `..` rule at the string literal
        assert_eq!(from_parent[0].message, "a path can't have `..`");
        assert_eq!(from_self[0].message, from_parent[0].message);
        assert_eq!(from_self[0].label, from_parent[0].label);
        assert_eq!(from_parent[0].span.start, 8);
        assert_eq!(from_parent[0].span.end, 19);

        // Second error: case mismatch on `Helper.12am` -> `helper.12am` at statement span
        assert_eq!(from_parent[1].message, "can't find `app/Helper.12am`");
        assert_eq!(from_self[1].message, "can't find `Helper.12am`");
        assert_eq!(
            from_parent[1].label.as_deref(),
            Some("the file is named `helper.12am`")
        );
        assert_eq!(from_self[1].label, from_parent[1].label);
        // Statement span starts at `require`
        assert_eq!(from_parent[1].span.start, 20);
        assert_eq!(from_parent[1].span.end, 36);

        // Third error: trailing `.` checked BEFORE `.12am` is appended, at the string literal
        assert_eq!(
            from_parent[2].message,
            "a part of a path can't end with `.`"
        );
        assert_eq!(from_self[2].message, from_parent[2].message);
        assert_eq!(from_parent[2].span.start, 45);
        assert_eq!(from_parent[2].span.end, 51);
    }

    #[test]
    fn directory_non_directory_and_case_mismatch_on_disk() {
        let scratch = ScratchDir::new("dir");
        let prog = scratch.path.join("app");
        fs::create_dir_all(prog.join("art")).unwrap();
        let main_path = prog.join("main.12am");
        fs::write(&main_path, "puts 1\n").unwrap();
        fs::write(prog.join("art/Hero.png"), b"1").unwrap();
        fs::write(prog.join("art/HERO.png"), b"2").unwrap();

        let mut sources = SourceMap::new();
        let root = sources.add(
            "app/main.12am".to_string(),
            main_path,
            "puts 1\n".to_string(),
        );
        let span = Span::new(root, 0, 5);

        let err = resolve_source_path(&sources, root, "art", span, PathKind::Image)
            .expect_err("directory must fail");
        assert_eq!(err.message, "`app/art` is a directory");
        assert_eq!(err.label, None);

        let missing = resolve_source_path(&sources, root, "art/none.png", span, PathKind::Image)
            .expect_err("missing must fail");
        assert_eq!(missing.message, "can't find `app/art/none.png`");
        assert_eq!(
            missing.label.as_deref(),
            Some("declared here as \"art/none.png\"")
        );

        let through_file = resolve_source_path(
            &sources,
            root,
            "art/Hero.png/sub.png",
            span,
            PathKind::Image,
        )
        .expect_err("path through regular file must report can't find");
        assert_eq!(
            through_file.message,
            "can't find `app/art/Hero.png/sub.png`"
        );
        assert_eq!(
            through_file.label.as_deref(),
            Some("declared here as \"art/Hero.png/sub.png\"")
        );

        let mismatch = resolve_source_path(&sources, root, "art/hero.png", span, PathKind::Image)
            .expect_err("case mismatch must fail");
        assert_eq!(mismatch.message, "can't find `app/art/hero.png`");
        assert_eq!(
            mismatch.label.as_deref(),
            Some("the file is named `HERO.png`")
        );
    }
}
