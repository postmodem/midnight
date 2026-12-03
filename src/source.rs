//! Source files: positions, loading, and `require` resolution.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::ast;
use crate::diag::Diagnostic;
use crate::parser;

/// Index of a file in the [`SourceMap`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId(pub u32);

/// A range of bytes in one file. `start` is inclusive, `end` exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(file: FileId, start: u32, end: u32) -> Span {
        Span { file, start, end }
    }

    /// The smallest span covering both `self` and `other` (same file).
    pub fn to(self, other: Span) -> Span {
        Span {
            file: self.file,
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

pub struct SourceFile {
    /// The path as shown in diagnostics and runtime errors: the root file as
    /// given on the command line, a required file relative to it.
    pub name: String,
    pub path: PathBuf,
    pub text: String,
    /// Byte offset of the start of each line.
    line_starts: Vec<u32>,
}

impl SourceFile {
    /// 1-based line number of a byte offset.
    pub fn line_of(&self, offset: u32) -> u32 {
        match self.line_starts.binary_search(&offset) {
            Ok(i) => i as u32 + 1,
            Err(i) => i as u32,
        }
    }

    /// Text of a 1-based line, without its newline.
    pub fn line_text(&self, line: u32) -> &str {
        let start = self.line_starts[line as usize - 1] as usize;
        let end = self
            .line_starts
            .get(line as usize)
            .map_or(self.text.len(), |&e| e as usize);
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }

    /// 1-based line and 1-based column (in characters) of a byte offset.
    pub fn line_col(&self, offset: u32) -> (u32, u32) {
        let line = self.line_of(offset);
        let start = self.line_starts[line as usize - 1] as usize;
        let end = (offset as usize).min(self.text.len());
        let col = self.text[start..end].chars().count() as u32 + 1;
        (line, col)
    }
}

#[derive(Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
    root: Option<FileId>,
    program_dir: PathBuf,
    program_dir_display: String,
}

impl SourceMap {
    pub fn new() -> SourceMap {
        SourceMap::default()
    }

    pub fn add(&mut self, name: String, path: PathBuf, text: String) -> FileId {
        let mut line_starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i as u32 + 1);
            }
        }
        let is_first = self.files.is_empty();
        self.files.push(SourceFile {
            name,
            path,
            text,
            line_starts,
        });
        let id = FileId(self.files.len() as u32 - 1);
        if is_first {
            self.set_root(id);
        }
        id
    }

    /// Sets the root file and computes the program's directory from it.
    pub fn set_root(&mut self, root: FileId) {
        let dir = crate::path::program_dir(&self.files[root.0 as usize].path);
        self.program_dir_display = dir.to_string_lossy().into_owned();
        self.program_dir = dir;
        self.root = Some(root);
    }

    pub fn root(&self) -> Option<FileId> {
        self.root
    }

    pub fn program_dir(&self) -> &Path {
        &self.program_dir
    }

    pub fn program_dir_display(&self) -> &str {
        &self.program_dir_display
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn file_ids(&self) -> impl Iterator<Item = FileId> {
        (0..self.files.len()).map(|i| FileId(i as u32))
    }

    pub fn file(&self, id: FileId) -> &SourceFile {
        &self.files[id.0 as usize]
    }

    /// 1-based line on which a span starts.
    pub fn line(&self, span: Span) -> u32 {
        self.file(span.file).line_of(span.start)
    }
}

/// Canonicalizes `path` for use as a file-identity key, falling back to `path`
/// unchanged when canonicalization fails (for instance on synthetic paths).
pub fn canonical_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Parses the root file and every file it requires, each once, and returns
/// one program: a required file's items stand where its first `require` was.
pub fn load(sources: &mut SourceMap, root: FileId) -> Result<ast::Program, Vec<Diagnostic>> {
    load_with_overrides(sources, root, &HashMap::new())
}

/// Like [`load`], but reads any required file whose canonical or disk path is
/// present in `overrides` from memory instead of from disk.
pub fn load_with_overrides(
    sources: &mut SourceMap,
    root: FileId,
    overrides: &HashMap<PathBuf, String>,
) -> Result<ast::Program, Vec<Diagnostic>> {
    sources.set_root(root);
    let mut loaded = HashSet::new();
    if let Ok(canonical) = sources.file(root).path.canonicalize() {
        loaded.insert(canonical);
    }
    let mut items = Vec::new();
    let mut errors = Vec::new();
    load_file(
        sources,
        root,
        overrides,
        &mut loaded,
        &mut items,
        &mut errors,
    );
    if errors.is_empty() {
        Ok(with_builtins(sources, items))
    } else {
        Err(errors)
    }
}

/// The built-in declarations written in Midnight. `Window` has fields the
/// source cannot name: `open`, which `Window.open?` reads, `focused`, which
/// `Window.focused?` reads, and `resizable`, which `Window.resizable?` reads;
/// `Mouse` has `inside`, which `Mouse.inside?` reads. `Key` lists its
/// variants in the order of `MN_KEYS` in `midnight_rt.h`, and `MouseButton`
/// in that of `MN_MOUSE_BUTTONS`.
const COLOR: &str = "\
struct Color
  r: UInt8 = 0
  g: UInt8 = 0
  b: UInt8 = 0
  a: UInt8 = 255
end
";

const FILTER: &str = "\
enum Filter
  Crisp
  Pixel
  Smooth
end
";

/// `Gradient`'s fields are the first color, the second and the direction
/// (0 down, 1 right, 2 out); the source names none of them, and makes a
/// gradient only with `Gradient.down`, `Gradient.right` and `Gradient.out`.
const GRADIENT: &str = "\
struct Gradient
  from: Color
  to: Color
  way: UInt8
end
";

const BLEND: &str = "\
enum Blend
  Over
  Add
end
";

const CAMERA2D: &str = "\
struct Camera2D
  x: Float = 0.0
  y: Float = 0.0
  zoom: Float = 1.0
  angle: Float = 0.0
end
";

const WINDOW: &str = "\
resource Window
  width: Int = 0
  height: Int = 0
  pixel_width: Int = 0
  pixel_height: Int = 0
  background: Color = Color(0, 0, 0)
  open: Bool = false
  focused: Bool = false
  resizable: Bool = false
end

resource View
  width: Float = 0.0
  height: Float = 0.0
  scale: Float = 0.0
  letterbox: Color = Color(0, 0, 0)
  filter: Filter = Filter::Crisp
end

event WindowResized
  width: Int
  height: Int
  pixel_width: Int
  pixel_height: Int
end

event WindowClosed
end

resource Mouse
  x: Float = 0.0
  y: Float = 0.0
  wheel_x: Float = 0.0
  wheel_y: Float = 0.0
  inside: Bool = false
end

event KeyPressed
  key: Key
end

event KeyReleased
  key: Key
end

event MousePressed
  button: MouseButton
  x: Float
  y: Float
end

event MouseReleased
  button: MouseButton
  x: Float
  y: Float
end

event WindowFocused
end

event WindowUnfocused
end
";

const KEYS: &str = "\
enum Key
  A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z
  Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0
  Enter, Escape, Backspace, Tab, Space, Minus, Equal, BracketLeft, BracketRight
  Backslash, Semicolon, Quote, Backquote, Comma, Period, Slash, CapsLock
  F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12
  PrintScreen, ScrollLock, Pause, Insert, Home, PageUp, Delete, End, PageDown
  ArrowRight, ArrowLeft, ArrowDown, ArrowUp
  NumLock, NumpadDivide, NumpadMultiply, NumpadSubtract, NumpadAdd, NumpadEnter
  Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9
  Numpad0, NumpadDecimal, IntlBackslash, ContextMenu
  ControlLeft, ShiftLeft, AltLeft, MetaLeft
  ControlRight, ShiftRight, AltRight, MetaRight
end

enum MouseButton
  Left, Middle, Right, Back, Forward
end
";

/// The names that give a program a window.
const WINDOW_NAMES: [&str; 13] = [
    "Window",
    "View",
    "WindowResized",
    "WindowClosed",
    "Keyboard",
    "Mouse",
    "KeyPressed",
    "KeyReleased",
    "MousePressed",
    "MouseReleased",
    "WindowFocused",
    "WindowUnfocused",
    "Draw",
];

/// The program of `items`, from every file in `sources`, preceded by the
/// built-in declarations the files name: all window declarations when one
/// names something of the window, view, keyboard, mouse, or draws; `Key` and
/// `MouseButton`, `Color`, `Gradient` (with `Color`), `Filter`, `Blend` (also
/// for a `blend:` clause), or `Camera2D` alone when only they are named.
pub fn with_builtins(sources: &mut SourceMap, items: Vec<ast::Item>) -> ast::Program {
    let mut names = HashSet::new();
    let mut has_render = false;
    for file in &sources.files {
        if let Ok(tokens) = crate::lexer::lex(FileId(0), &file.text) {
            collect_names(&tokens, &mut names, &mut has_render);
        }
    }
    let has_camera_clause = items.iter().any(|item| {
        matches!(
            item,
            ast::Item::System(system)
                if system
                    .clauses
                    .iter()
                    .any(|clause| clause.kind == ast::SystemClauseKind::Camera)
        )
    });
    let has_blend_clause = items.iter().any(|item| {
        matches!(
            item,
            ast::Item::System(system)
                if system
                    .clauses
                    .iter()
                    .any(|clause| clause.kind == ast::SystemClauseKind::Blend)
        )
    });
    let window = has_render || WINDOW_NAMES.iter().any(|name| names.contains(*name));
    let keys = names.contains("Key") || names.contains("MouseButton");
    let gradient = names.contains("Gradient");
    let mut parts = Vec::new();
    if window || gradient || names.contains("Color") {
        parts.push(COLOR);
    }
    if gradient {
        parts.push(GRADIENT);
    }
    if window || names.contains("Filter") {
        parts.push(FILTER);
    }
    if names.contains("Camera2D") || has_camera_clause {
        parts.push(CAMERA2D);
    }
    if window || keys {
        parts.push(KEYS);
    }
    if window {
        parts.push(WINDOW);
    }
    // Last, so that the lines of the other declarations are those of a
    // program without it.
    if names.contains("Blend") || has_blend_clause {
        parts.push(BLEND);
    }
    if parts.is_empty() {
        return ast::Program {
            items,
            builtins: None,
        };
    }
    let text = parts.join("\n");
    let file = sources.add("<built-in>".to_string(), PathBuf::from("<built-in>"), text);
    let mut all =
        parser::parse(file, &sources.file(file).text).expect("the built-in declarations parse");
    all.extend(items);
    ast::Program {
        items: all,
        builtins: Some(file),
    }
}

/// Every capitalized name among the tokens, interpolations included, but
/// for the variants of an enum: those declared in an `enum` and those
/// written after `::`.
fn collect_names(
    tokens: &[crate::lexer::Token],
    names: &mut HashSet<String>,
    has_render: &mut bool,
) {
    use crate::lexer::{Kw, StrPiece, TokenKind};
    // 0 outside an enum, 1 before its name, 2 among its variants.
    let mut in_enum = 0;
    let mut after_path = false;
    for token in tokens {
        let path = std::mem::replace(&mut after_path, token.kind == TokenKind::ColonColon);
        match &token.kind {
            TokenKind::Kw(Kw::Render) => *has_render = true,
            TokenKind::Kw(Kw::Enum) => in_enum = 1,
            TokenKind::Kw(Kw::End) if in_enum == 2 => in_enum = 0,
            TokenKind::Const(name) => {
                if in_enum == 1 {
                    in_enum = 2;
                    names.insert(name.clone());
                } else if in_enum == 0 && !path {
                    names.insert(name.clone());
                }
            }
            TokenKind::Str(pieces) => {
                for piece in pieces {
                    if let StrPiece::Interp(inner) = piece {
                        collect_names(inner, names, has_render);
                    }
                }
            }
            _ => {}
        }
    }
}

fn load_file(
    sources: &mut SourceMap,
    file: FileId,
    overrides: &HashMap<PathBuf, String>,
    loaded: &mut HashSet<PathBuf>,
    out: &mut Vec<ast::Item>,
    errors: &mut Vec<Diagnostic>,
) {
    let parsed = match parser::parse(file, &sources.file(file).text) {
        Ok(items) => items,
        Err(error) => {
            errors.push(error);
            return;
        }
    };
    for item in parsed {
        let ast::Item::Require(require) = item else {
            out.push(item);
            continue;
        };
        let resolved = match crate::path::resolve_source_path(
            sources,
            file,
            &require.path,
            require.path_span,
            crate::path::PathKind::Require {
                stmt_span: require.span,
            },
        ) {
            Ok(resolved) => resolved,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        if loaded.contains(&resolved.canonical) {
            continue;
        }
        let overridden = overrides
            .get(&resolved.canonical)
            .or_else(|| overrides.get(&resolved.disk))
            .cloned();
        loaded.insert(resolved.canonical);
        let text = match overridden {
            Some(text) => text,
            None => match std::fs::read_to_string(&resolved.disk) {
                Ok(text) => text,
                Err(err) => {
                    errors.push(Diagnostic::new(
                        format!("can't read `{}`: {err}", resolved.display),
                        require.path_span,
                    ));
                    continue;
                }
            },
        };
        let id = sources.add(resolved.display, resolved.disk, text);
        load_file(sources, id, overrides, loaded, out, errors);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of an X-macro list in `midnight_rt.h`, in order: the first
    /// argument of each `X(…)` in the definition of `macro`.
    fn header_list(macro_name: &str) -> Vec<String> {
        let header = include_str!("../runtime/midnight_rt.h");
        let start = header
            .find(&format!("#define {macro_name}(X)"))
            .expect("the header defines the list");
        let mut names = Vec::new();
        for line in header[start..].lines().skip(1) {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("X(") else {
                break;
            };
            names.push(rest.split(',').next().unwrap().trim().to_string());
            if !line.ends_with('\\') {
                break;
            }
        }
        names
    }

    /// The variants of `name` in the built-in declarations.
    fn builtin_variants(name: &str) -> Vec<String> {
        let mut sources = SourceMap::new();
        let file = sources.add("t".to_string(), PathBuf::from("t"), KEYS.to_string());
        let items = parser::parse(file, &sources.file(file).text).unwrap();
        items
            .into_iter()
            .find_map(|item| match item {
                ast::Item::Enum(decl) if decl.name.name == name => {
                    Some(decl.variants.into_iter().map(|v| v.name).collect())
                }
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn keys_and_buttons_match_the_runtime() {
        let keys = builtin_variants("Key");
        assert_eq!(keys.len(), 105);
        assert_eq!(keys, header_list("MN_KEYS"));
        assert_eq!(
            builtin_variants("MouseButton"),
            header_list("MN_MOUSE_BUTTONS")
        );
    }

    /// The built-in structs `text` is given.
    fn builtin_structs(text: &str) -> Vec<String> {
        let mut sources = SourceMap::new();
        let file = sources.add("t".to_string(), PathBuf::from("t"), text.to_string());
        let items = parser::parse(file, &sources.file(file).text).unwrap();
        let program = with_builtins(&mut sources, items);
        let Some(builtins) = program.builtins else {
            return Vec::new();
        };
        program
            .items
            .iter()
            .filter_map(|item| match item {
                ast::Item::Record(d)
                    if d.span.file == builtins && d.kind == ast::RecordKind::Struct =>
                {
                    Some(d.name.name.clone())
                }
                _ => None,
            })
            .collect()
    }

    fn builtin_names(text: &str) -> Vec<String> {
        let mut sources = SourceMap::new();
        let file = sources.add("t".to_string(), PathBuf::from("t"), text.to_string());
        let items = parser::parse(file, &sources.file(file).text).unwrap();
        let program = with_builtins(&mut sources, items);
        let Some(builtins) = program.builtins else {
            return Vec::new();
        };
        program
            .items
            .iter()
            .filter_map(|item| match item {
                ast::Item::Enum(d) if d.span.file == builtins => Some(d.name.name.clone()),
                ast::Item::Record(d)
                    if d.span.file == builtins && d.kind == ast::RecordKind::Resource =>
                {
                    Some(d.name.name.clone())
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn names_that_give_the_built_ins() {
        assert_eq!(builtin_names("puts 1\n"), Vec::<String>::new());
        assert_eq!(builtin_names("x = Key::A\n"), ["Key", "MouseButton"]);
        assert_eq!(builtin_names("f = Filter::Pixel\n"), ["Filter"]);
        assert_eq!(builtin_names("b = Blend::Add\n"), ["Blend"]);
        assert_eq!(
            builtin_names("render system s, blend: 1\nend\n"),
            [
                "Filter",
                "Key",
                "MouseButton",
                "Window",
                "View",
                "Mouse",
                "Blend"
            ]
        );
        assert_eq!(builtin_names("c = Camera2D()\n"), Vec::<String>::new());
        assert_eq!(builtin_structs("puts 1\n"), Vec::<String>::new());
        assert_eq!(
            builtin_structs("g = Gradient.down(c, d)\n"),
            ["Color", "Gradient"]
        );
        assert_eq!(builtin_structs("c = Color(1, 2, 3)\n"), ["Color"]);
        assert_eq!(
            builtin_structs("enum Paint\n  Gradient\nend\nputs Paint::Gradient\n"),
            Vec::<String>::new()
        );
        assert_eq!(
            builtin_names("puts Mouse.x\n"),
            ["Filter", "Key", "MouseButton", "Window", "View", "Mouse"]
        );
        assert_eq!(
            builtin_names("View.fit(320, 200)\n"),
            ["Filter", "Key", "MouseButton", "Window", "View", "Mouse"]
        );
        assert_eq!(
            builtin_names("enum Shape\n  Mouse, Window, View\nend\nputs Shape::Keyboard\n"),
            Vec::<String>::new()
        );
        assert_eq!(
            builtin_names("Draw.rect(0, 0, 1, 1, Color(0, 0, 0))\n"),
            ["Filter", "Key", "MouseButton", "Window", "View", "Mouse"]
        );
        assert_eq!(
            builtin_names("enum Shape\n  Draw\nend\nputs Shape::Draw\n"),
            Vec::<String>::new()
        );
        assert_eq!(
            builtin_names("render system show\nend\n"),
            ["Filter", "Key", "MouseButton", "Window", "View", "Mouse"]
        );
    }

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> TempDir {
            use std::sync::atomic::{AtomicU64, Ordering};

            static NEXT: AtomicU64 = AtomicU64::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "midnight-source-test-{tag}-{}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp dir");
            TempDir { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn source_map_len_and_file_ids() {
        let mut sources = SourceMap::new();
        assert_eq!(sources.len(), 0);
        assert_eq!(sources.file_ids().collect::<Vec<_>>(), Vec::<FileId>::new());

        let a = sources.add("a.12am".to_string(), PathBuf::from("a.12am"), String::new());
        let b = sources.add("b.12am".to_string(), PathBuf::from("b.12am"), String::new());
        assert_eq!(sources.len(), 2);
        assert_eq!(sources.file_ids().collect::<Vec<_>>(), vec![a, b]);
    }

    #[test]
    fn canonical_key_falls_back_on_missing_path() {
        let missing = PathBuf::from("definitely-nonexistent-midnight-source-file.12am");
        assert_eq!(canonical_key(&missing), missing);

        let dir = TempDir::new("canonical");
        let file = dir.path.join("a.12am");
        std::fs::write(&file, "puts 1\n").unwrap();
        assert_eq!(canonical_key(&file), std::fs::canonicalize(&file).unwrap());
    }

    #[test]
    fn load_with_overrides_reads_required_file_from_memory() {
        let dir = TempDir::new("overrides");
        let root_path = dir.path.join("main.12am");
        let helper_path = dir.path.join("helper.12am");
        let root_text = "require \"helper\"\nputs helper\n".to_string();
        std::fs::write(&root_path, &root_text).unwrap();
        std::fs::write(&helper_path, "def helper -> Int\n  1\nend\n").unwrap();

        let mut disk_sources = SourceMap::new();
        let disk_root = disk_sources.add(
            "main.12am".to_string(),
            root_path.clone(),
            root_text.clone(),
        );
        let disk_prog = load(&mut disk_sources, disk_root).expect("disk load");
        assert_eq!(disk_sources.len(), 2);
        assert_eq!(
            disk_sources.file(FileId(1)).text,
            "def helper -> Int\n  1\nend\n"
        );
        assert_eq!(disk_prog.items.len(), 2);

        let mut overrides = HashMap::new();
        overrides.insert(
            canonical_key(&helper_path),
            "def helper -> Int\n  42\nend\n".to_string(),
        );
        let mut mem_sources = SourceMap::new();
        let mem_root = mem_sources.add("main.12am".to_string(), root_path, root_text);
        let mem_prog =
            load_with_overrides(&mut mem_sources, mem_root, &overrides).expect("override load");
        assert_eq!(mem_sources.len(), 2);
        assert_eq!(
            mem_sources.file(FileId(1)).text,
            "def helper -> Int\n  42\nend\n"
        );
        let ast::Item::Def(func) = &mem_prog.items[0] else {
            panic!("expected def from helper");
        };
        let ast::StmtKind::Expr(expr) = &func.body.stmts[0].kind else {
            panic!("expected return expression");
        };
        assert_eq!(expr.kind, ast::ExprKind::Int(42));
    }
}
