//! Image and sheet declarations, written pictures, compile-time image sizes,
//! and declaration placement diagnostics.

use std::fs;

use crate::ast;
use crate::path::{PathKind, resolve_source_path};
use crate::png::{self, MAX_SIDE};
use crate::source::Span;
use crate::tir::{self, Builtin, ExprKind, ImageId, ImageKind, Type};

use super::{Checker, ConstState, ConstUse, Global, mk, util};

/// Maximum number of image and sheet declarations in one program.
pub(super) const MAX_DECLS: usize = 65_535;

/// Maximum total texels across all declarations in one program (128 MiB).
pub(super) const MAX_TEXELS: u64 = 33_554_432;

/// One top-level `Image(…)` or `Sheet(…)` declaration tracked by the checker.
pub(super) struct ImageDeclInfo<'a> {
    pub(super) name: String,
    pub(super) span: Span,
    pub(super) decl_span: Span,
    pub(super) kind: ImageKind,
    pub(super) expr: &'a ast::Expr,
    pub(super) decl_order: usize,
    pub(super) state: ImageState,
}

impl ImageDeclInfo<'_> {
    pub(super) fn header_ok(&self) -> bool {
        matches!(self.state, ImageState::HeaderOk { .. })
    }

    pub(super) fn dims(&self) -> Option<(u32, u32)> {
        match &self.state {
            ImageState::HeaderOk {
                cell_width,
                cell_height,
                ..
            } => Some((*cell_width, *cell_height)),
            _ => None,
        }
    }

    pub(super) fn sheet_counts(&self) -> Option<(u32, u32, u32)> {
        match &self.state {
            ImageState::HeaderOk {
                columns,
                rows,
                frames,
                ..
            } => Some((*columns, *rows, *frames)),
            _ => None,
        }
    }
}

pub(super) enum ImageState {
    Pending,
    Failed,
    HeaderOk {
        path: Option<String>,
        width: u32,
        height: u32,
        cell_width: u32,
        cell_height: u32,
        columns: u32,
        rows: u32,
        frames: u32,
        offset: u32,
        /// For PNG files waiting for Phase B full decode: `(display, path_span, bytes)`.
        pending_file: Option<(String, Span, Vec<u8>)>,
        rgba: Vec<u8>,
    },
}

/// Whether `expr` is an `Image(…)` (with arguments) or `Sheet(…)` declaration
/// form. `Image()` with zero arguments is the empty image expression, not a
/// declaration.
pub(super) fn is_decl_form(expr: &ast::Expr) -> Option<ImageKind> {
    match &expr.kind {
        ast::ExprKind::Construct { name, args } if name.name == "Image" && !args.is_empty() => {
            Some(ImageKind::Image)
        }
        ast::ExprKind::Construct { name, .. } if name.name == "Sheet" => Some(ImageKind::Sheet),
        _ => None,
    }
}

/// The text of a string literal with no interpolation, or `None`.
pub(super) fn plain_string(expr: &ast::Expr) -> Option<String> {
    let ast::ExprKind::Str(parts) = &expr.kind else {
        return None;
    };
    let mut text = String::new();
    for part in parts {
        match part {
            ast::StrPart::Lit(s) => text.push_str(s),
            ast::StrPart::Expr(_) => return None,
        }
    }
    Some(text)
}

/// Whether `expr` is a number literal strictly below zero (`-2`, `-0.5`,
/// `- 2`, `-(2)`). Zero and `-0.0` return false.
pub(super) fn is_negative_number_literal(expr: &ast::Expr) -> bool {
    match &expr.kind {
        ast::ExprKind::Int(n) => *n < 0,
        ast::ExprKind::Float(f) => *f < 0.0,
        ast::ExprKind::Unary {
            op: ast::UnaryOp::Neg,
            expr: inner,
        } => match &inner.kind {
            ast::ExprKind::Int(n) => *n > 0,
            ast::ExprKind::Float(f) => *f > 0.0,
            _ => false,
        },
        _ => false,
    }
}

/// Why a hex color literal is invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HexColorError {
    MissingHashSuggest,
    MissingHash,
    InvalidDigit,
    WrongLength,
}

fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => 10 + (b - b'a'),
        b'A'..=b'F' => 10 + (b - b'A'),
        _ => unreachable!("validated as ASCII hex digit"),
    }
}

/// Parses `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` into `[r, g, b, a]`.
pub(super) fn parse_hex_color(s: &str) -> Result<[u8; 4], HexColorError> {
    let Some(rest) = s.strip_prefix('#') else {
        if matches!(s.len(), 3 | 4 | 6 | 8) && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(HexColorError::MissingHashSuggest);
        }
        return Err(HexColorError::MissingHash);
    };
    if rest.is_empty() {
        return Err(HexColorError::WrongLength);
    }
    if !rest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(HexColorError::InvalidDigit);
    }
    let b = rest.as_bytes();
    match b.len() {
        3 => Ok([
            hex_nibble(b[0]) * 17,
            hex_nibble(b[1]) * 17,
            hex_nibble(b[2]) * 17,
            255,
        ]),
        4 => Ok([
            hex_nibble(b[0]) * 17,
            hex_nibble(b[1]) * 17,
            hex_nibble(b[2]) * 17,
            hex_nibble(b[3]) * 17,
        ]),
        6 => Ok([
            hex_nibble(b[0]) * 16 + hex_nibble(b[1]),
            hex_nibble(b[2]) * 16 + hex_nibble(b[3]),
            hex_nibble(b[4]) * 16 + hex_nibble(b[5]),
            255,
        ]),
        8 => Ok([
            hex_nibble(b[0]) * 16 + hex_nibble(b[1]),
            hex_nibble(b[2]) * 16 + hex_nibble(b[3]),
            hex_nibble(b[4]) * 16 + hex_nibble(b[5]),
            hex_nibble(b[6]) * 16 + hex_nibble(b[7]),
        ]),
        _ => Err(HexColorError::WrongLength),
    }
}

/// If `expr` is `Color.hex` or `Color.hex(…)` with no `do` block, returns its
/// arguments (`None` when called without parentheses).
fn color_hex_args(expr: &ast::Expr) -> Option<Option<&[ast::Arg]>> {
    let ast::ExprKind::Member {
        recv,
        name,
        args,
        block: None,
        ..
    } = &expr.kind
    else {
        return None;
    };
    if matches!(&recv.kind, ast::ExprKind::Const(owner) if owner == "Color") && name.name == "hex" {
        Some(args.as_deref())
    } else {
        None
    }
}

/// Silently decodes a valid `Color.hex("…")` literal into `[r, g, b, a]`.
fn parse_color_hex_lit(args: Option<&[ast::Arg]>) -> Option<[u8; 4]> {
    let [arg] = args? else {
        return None;
    };
    if arg.name.is_some() {
        return None;
    }
    let text = plain_string(&arg.value)?;
    parse_hex_color(&text).ok()
}

/// Parses `Color(r, g, b)` or `Color(r, g, b, a)` with positional integer
/// literals in `0..=255`.
fn parse_color_lit(args: &[ast::Arg]) -> Option<[u8; 4]> {
    if args.len() != 3 && args.len() != 4 {
        return None;
    }
    let mut bytes = [0u8, 0, 0, 255];
    for (i, arg) in args.iter().enumerate() {
        if arg.name.is_some() {
            return None;
        }
        let ast::ExprKind::Int(v) = arg.value.kind else {
            return None;
        };
        if !(0..=255).contains(&v) {
            return None;
        }
        bytes[i] = v as u8;
    }
    Some(bytes)
}

impl<'a> Checker<'a> {
    /// Phase A1 for one top-level `Image(…)` or `Sheet(…)` declaration:
    /// validates the form, reads PNG headers (or written picture rows), and
    /// checks sheet cell divisibility.
    pub(super) fn check_image_header(&mut self, id: ImageId) {
        if !matches!(self.image_decls[id.0].state, ImageState::Pending) {
            return;
        }
        if id.0 >= MAX_DECLS {
            if !self.image_decl_limit_reported {
                self.image_decl_limit_reported = true;
                let span = self.image_decls[id.0].decl_span;
                self.err(
                    format!("a program has at most {MAX_DECLS} images and sheets"),
                    span,
                );
            }
            self.image_decls[id.0].state = ImageState::Failed;
            return;
        }

        let expr = self.image_decls[id.0].expr;
        let kind = self.image_decls[id.0].kind;
        let decl_order = self.image_decls[id.0].decl_order;
        let decl_name = self.image_decls[id.0].name.clone();
        let ast::ExprKind::Construct { args, .. } = &expr.kind else {
            unreachable!("an image declaration is a construct form");
        };

        let result = match kind {
            ImageKind::Sheet => self.check_sheet_header(expr, args, decl_order),
            ImageKind::Image => self.check_single_image_header(&decl_name, expr, args, decl_order),
        };

        self.image_decls[id.0].state = match result {
            Some(state) => state,
            None => ImageState::Failed,
        };
    }

    fn check_sheet_header(
        &mut self,
        expr: &ast::Expr,
        args: &[ast::Arg],
        decl_order: usize,
    ) -> Option<ImageState> {
        let mut has_named = false;
        for arg in args {
            if let Some(keyword) = &arg.name {
                self.err_label(
                    "the arguments of `Sheet` go by position",
                    keyword.span,
                    "`Sheet(path, cell_width, cell_height)`",
                );
                has_named = true;
            }
        }
        if has_named {
            return None;
        }
        if args.len() != 3 {
            self.err_label(
                "`Sheet` takes a path and the width and height of a cell",
                expr.span,
                "`Sheet(path, cell_width, cell_height)`",
            );
            return None;
        }

        let path_expr = &args[0].value;
        let Some(written) = plain_string(path_expr) else {
            self.err_label(
                "the path of an image is written out",
                path_expr.span,
                "the compiler reads the file when the program is built",
            );
            return None;
        };

        let cw = self.eval_known_int(&args[1].value, decl_order);
        let ch = self.eval_known_int(&args[2].value, decl_order);
        let mut size_ok = true;
        if cw.is_none_or(|v| v <= 0) {
            self.err_label(
                "`Sheet` takes its cell's size as whole numbers",
                args[1].value.span,
                "write the number, or a constant made from numbers",
            );
            size_ok = false;
        }
        if ch.is_none_or(|v| v <= 0) {
            self.err_label(
                "`Sheet` takes its cell's size as whole numbers",
                args[2].value.span,
                "write the number, or a constant made from numbers",
            );
            size_ok = false;
        }
        if !size_ok {
            return None;
        }
        let cw = cw?;
        let ch = ch?;

        let (display, bytes, header) = self.read_png_header(&written, path_expr.span)?;
        if i64::from(header.width) % cw != 0 {
            self.err_label(
                format!(
                    "`{display}` is {} by {} texels, which is not a whole number of cells {cw} wide",
                    header.width, header.height
                ),
                path_expr.span,
                "a sheet's width is a multiple of its cell's width",
            );
            return None;
        }
        if i64::from(header.height) % ch != 0 {
            self.err_label(
                format!(
                    "`{display}` is {} by {} texels, which is not a whole number of cells {ch} high",
                    header.width, header.height
                ),
                path_expr.span,
                "a sheet's height is a multiple of its cell's height",
            );
            return None;
        }

        let cell_width = cw as u32;
        let cell_height = ch as u32;
        let columns = header.width / cell_width;
        let rows = header.height / cell_height;
        Some(ImageState::HeaderOk {
            path: Some(written),
            width: header.width,
            height: header.height,
            cell_width,
            cell_height,
            columns,
            rows,
            frames: columns * rows,
            offset: 0,
            pending_file: Some((display, path_expr.span, bytes)),
            rgba: Vec::new(),
        })
    }

    fn check_single_image_header(
        &mut self,
        decl_name: &str,
        expr: &ast::Expr,
        args: &[ast::Arg],
        decl_order: usize,
    ) -> Option<ImageState> {
        let mut has_named = false;
        let form = match args.len() {
            1 => "`Image(path)`",
            4 => "`Image(width, height, colors, rows)`",
            _ => "`Image(path)` or `Image(width, height, colors, rows)`",
        };
        for arg in args {
            if let Some(keyword) = &arg.name {
                self.err_label(
                    "the arguments of `Image` go by position",
                    keyword.span,
                    form,
                );
                has_named = true;
            }
        }
        if has_named {
            return None;
        }

        match args.len() {
            1 => {
                let path_expr = &args[0].value;
                if let Some(written) = plain_string(path_expr) {
                    let (display, bytes, header) =
                        self.read_png_header(&written, path_expr.span)?;
                    return Some(ImageState::HeaderOk {
                        path: Some(written),
                        width: header.width,
                        height: header.height,
                        cell_width: header.width,
                        cell_height: header.height,
                        columns: 1,
                        rows: 1,
                        frames: 1,
                        offset: 0,
                        pending_file: Some((display, path_expr.span, bytes)),
                        rgba: Vec::new(),
                    });
                }
                if self.looks_like_string(path_expr, decl_order) {
                    self.err_label(
                        "the path of an image is written out",
                        path_expr.span,
                        "the compiler reads the file when the program is built",
                    );
                } else {
                    self.err_label(
                        "`Image` takes a path, or a width, a height, colors and rows",
                        expr.span,
                        "`Image(path)` or `Image(width, height, colors, rows)`",
                    );
                }
                None
            }
            4 => self.check_written_picture(decl_name, args, decl_order),
            _ => {
                self.err_label(
                    "`Image` takes a path, or a width, a height, colors and rows",
                    expr.span,
                    "`Image(path)` or `Image(width, height, colors, rows)`",
                );
                None
            }
        }
    }

    fn read_png_header(
        &mut self,
        written: &str,
        path_span: Span,
    ) -> Option<(String, Vec<u8>, png::PngHeader)> {
        let resolved = match resolve_source_path(
            self.sources,
            path_span.file,
            written,
            path_span,
            PathKind::Image,
        ) {
            Ok(resolved) => resolved,
            Err(diag) => {
                self.error(diag);
                return None;
            }
        };
        let bytes = match fs::read(&resolved.disk) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.err(
                    format!("can't read `{}`: {err}", resolved.display),
                    path_span,
                );
                return None;
            }
        };
        let header = match png::read_header(&bytes) {
            Ok(header) => header,
            Err(err) => {
                self.err_label(err.message(&resolved.display), path_span, err.label());
                return None;
            }
        };
        Some((resolved.display, bytes, header))
    }

    fn check_written_picture(
        &mut self,
        decl_name: &str,
        args: &[ast::Arg],
        decl_order: usize,
    ) -> Option<ImageState> {
        let w = self.eval_known_int(&args[0].value, decl_order);
        let h = self.eval_known_int(&args[1].value, decl_order);
        let mut size_ok = true;
        if w.is_none_or(|v| v <= 0) {
            self.err_label(
                "`Image` takes its size as whole numbers",
                args[0].value.span,
                "write the number, or a constant made from numbers",
            );
            size_ok = false;
        }
        if h.is_none_or(|v| v <= 0) {
            self.err_label(
                "`Image` takes its size as whole numbers",
                args[1].value.span,
                "write the number, or a constant made from numbers",
            );
            size_ok = false;
        }
        if !size_ok {
            return None;
        }
        let (w, h) = (w?, h?);
        if w > i64::from(MAX_SIDE) || h > i64::from(MAX_SIDE) {
            self.err_label(
                format!("`{decl_name}` is {w} by {h} texels"),
                args[0].value.span.to(args[1].value.span),
                format!("an image has at most {MAX_SIDE} texels a side"),
            );
            return None;
        }
        let (w, h) = (w as u32, h as u32);

        let colors = self.parse_palette(&args[2].value, decl_order);
        let mut ok = colors.is_some();

        let rows_arg = &args[3].value;
        let ast::ExprKind::List(row_exprs) = &rows_arg.kind else {
            self.err_label(
                "the rows of a picture are written out",
                rows_arg.span,
                "a list of plain strings, with no escape and no interpolation",
            );
            return None;
        };
        if row_exprs.len() != h as usize {
            let count = if row_exprs.len() == 1 {
                "1 row".to_string()
            } else {
                format!("{} rows", row_exprs.len())
            };
            self.err_label(
                format!("the picture has {count}; the image is {h} high"),
                rows_arg.span,
                "a picture has one row for each texel of its height",
            );
            return None;
        }

        let mut rgba = if ok {
            Vec::with_capacity((w as usize) * (h as usize) * 4)
        } else {
            Vec::new()
        };

        for (row_index, row_expr) in row_exprs.iter().enumerate() {
            let Some((interior, interior_start)) = self.plain_row_string(row_expr) else {
                self.err_label(
                    "the rows of a picture are written out",
                    row_expr.span,
                    "each row is a plain string with no escape and no interpolation",
                );
                ok = false;
                continue;
            };
            let len = interior.chars().count();
            if len != w as usize {
                let chars = if len == 1 {
                    "1 character".to_string()
                } else {
                    format!("{len} characters")
                };
                self.err_label(
                    format!("row {row_index} has {chars}; the image is {w} wide"),
                    row_expr.span,
                    "a row has one character for each texel",
                );
                ok = false;
                continue;
            }
            for (byte_idx, ch) in interior.char_indices() {
                let ch_span = Span::new(
                    row_expr.span.file,
                    interior_start + byte_idx as u32,
                    interior_start + (byte_idx + ch.len_utf8()) as u32,
                );
                match ch {
                    '.' => {
                        if ok {
                            rgba.extend_from_slice(&[0, 0, 0, 0]);
                        }
                    }
                    '0'..='9' | 'a'..='f' => {
                        let idx = if ch.is_ascii_digit() {
                            (ch as u8 - b'0') as usize
                        } else {
                            10 + (ch as u8 - b'a') as usize
                        };
                        if let Some((ref palette, ref const_name)) = colors {
                            if idx >= palette.len() {
                                let who = match const_name {
                                    Some(name) => format!("`{name}`"),
                                    None => "the list".to_string(),
                                };
                                let label = if palette.len() == 1 {
                                    format!("{who} has 1 color: `0`")
                                } else {
                                    let last = char::from_digit((palette.len() - 1) as u32, 16)
                                        .expect("palette has at most 16 colors");
                                    format!("{who} has {} colors: `0` to `{last}`", palette.len())
                                };
                                self.err_label(
                                    format!("`{ch}` is past the picture's colors"),
                                    ch_span,
                                    label,
                                );
                                ok = false;
                            } else if ok {
                                rgba.extend_from_slice(&palette[idx]);
                            }
                        }
                    }
                    'A'..='F' => {
                        self.err_label(
                            format!("`{ch}` is not a texel"),
                            ch_span,
                            format!("write it in lower case: `{}`", ch.to_ascii_lowercase()),
                        );
                        ok = false;
                    }
                    _ => {
                        self.err_label(
                            format!("`{ch}` is not a texel"),
                            ch_span,
                            "write `.` for a clear texel, or `0` to `9` and `a` to `f` for a color",
                        );
                        ok = false;
                    }
                }
            }
        }

        ok.then_some(ImageState::HeaderOk {
            path: None,
            width: w,
            height: h,
            cell_width: w,
            cell_height: h,
            columns: 1,
            rows: 1,
            frames: 1,
            offset: 0,
            pending_file: None,
            rgba,
        })
    }

    /// Checks `Color.hex(…)` arguments and returns the decoded `[r, g, b, a]`.
    /// When `probe` is true, probes invalid or extra argument expressions so
    /// independent errors inside them are reported in the same pass.
    pub(super) fn check_color_hex(
        &mut self,
        args: Option<&[ast::Arg]>,
        span: Span,
        probe: bool,
    ) -> Option<[u8; 4]> {
        let arg_slice = args.unwrap_or(&[]);
        self.no_keywords("Color.hex", arg_slice);
        let has_keyword = arg_slice.iter().any(|a| a.name.is_some());
        if !self.arity("Color.hex", 1, arg_slice.len(), span) {
            if probe {
                for arg in arg_slice {
                    self.probe(&arg.value);
                }
            }
            return None;
        }
        let arg = &arg_slice[0].value;
        let Some(text) = plain_string(arg) else {
            self.err_label(
                "the argument of `Color.hex` is written out",
                arg.span,
                "write a plain hex string literal, like `Color.hex(\"#ff8800\")`",
            );
            if probe {
                self.probe(arg);
            }
            return None;
        };
        let bytes = match parse_hex_color(&text) {
            Ok(bytes) => bytes,
            Err(HexColorError::MissingHashSuggest) => {
                self.err_label(
                    "hex color must start with `#`",
                    arg.span,
                    format!("write `Color.hex(\"#{text}\")`"),
                );
                return None;
            }
            Err(HexColorError::MissingHash) => {
                self.err_label(
                    "hex color must start with `#`",
                    arg.span,
                    "write `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA`",
                );
                return None;
            }
            Err(err @ (HexColorError::InvalidDigit | HexColorError::WrongLength)) => {
                let message = if text.chars().count() <= 32
                    && !text.chars().any(|c| c.is_control() || c == '`')
                {
                    format!("invalid hex color `{text}`")
                } else {
                    "invalid hex color".to_string()
                };
                let label = match err {
                    HexColorError::InvalidDigit => {
                        "use hex digits `0` to `9`, `a` to `f` or `A` to `F`"
                    }
                    HexColorError::WrongLength => {
                        "expected `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA`"
                    }
                    _ => unreachable!(),
                };
                self.err_label(message, arg.span, label);
                return None;
            }
        };
        (!has_keyword).then_some(bytes)
    }

    /// Parses the `colors` argument of a written picture. Reports an error on
    /// `arg.span` if invalid.
    fn parse_palette(
        &mut self,
        arg: &ast::Expr,
        decl_order: usize,
    ) -> Option<(Vec<[u8; 4]>, Option<String>)> {
        let (items, const_name, item_order_limit) = match &arg.kind {
            ast::ExprKind::List(items) => (items.as_slice(), None, decl_order),
            ast::ExprKind::Const(name) => {
                let Some(Global::Const(id)) = self.global(name) else {
                    self.bad_palette(arg.span);
                    return None;
                };
                let c_order = self.consts[id.0].decl_order;
                if c_order >= decl_order {
                    self.err_label(
                        format!("constant `{name}` is used before it is defined"),
                        arg.span,
                        "a constant can use only the constants defined above it",
                    );
                    return None;
                }
                self.force_const(id);
                self.const_type(id)?;
                let value = self.consts[id.0].value;
                let ast::ExprKind::List(items) = &value.kind else {
                    self.bad_palette(arg.span);
                    return None;
                };
                (items.as_slice(), Some(name.clone()), c_order)
            }
            _ => {
                self.bad_palette(arg.span);
                return None;
            }
        };

        if items.is_empty() || items.len() > 16 {
            self.bad_palette(arg.span);
            return None;
        }

        let mut palette = Vec::with_capacity(items.len());
        let mut failed = false;
        for item in items {
            if let Some(hex_args) = color_hex_args(item) {
                let color = if const_name.is_none() {
                    self.check_color_hex(hex_args, item.span, false)
                } else {
                    parse_color_hex_lit(hex_args)
                };
                match color {
                    Some(c) => palette.push(c),
                    None if const_name.is_none() => failed = true,
                    None => {
                        self.bad_palette(arg.span);
                        return None;
                    }
                }
                continue;
            }
            let color = match &item.kind {
                ast::ExprKind::Construct { name, args } if name.name == "Color" => {
                    parse_color_lit(args)
                }
                ast::ExprKind::Const(cname) => match self.global(cname) {
                    Some(Global::Const(cid))
                        if self.consts[cid.0].decl_order < item_order_limit =>
                    {
                        self.force_const(cid);
                        self.const_type(cid)?;
                        let value = self.consts[cid.0].value;
                        if let Some(hex_args) = color_hex_args(value) {
                            parse_color_hex_lit(hex_args)
                        } else if let ast::ExprKind::Construct { name, args } = &value.kind
                            && name.name == "Color"
                        {
                            parse_color_lit(args)
                        } else {
                            None
                        }
                    }
                    _ => None,
                },
                _ => None,
            };
            let Some(color) = color else {
                if !failed {
                    self.bad_palette(arg.span);
                }
                return None;
            };
            palette.push(color);
        }
        if failed {
            return None;
        }
        Some((palette, const_name))
    }

    fn bad_palette(&mut self, span: Span) {
        self.err_label(
            "the colors of a picture are written out",
            span,
            "a list of `Color(r, g, b)` with numbers or `Color.hex(\"…\")`, or a constant written so",
        );
    }

    /// Returns the raw interior text and starting byte offset of a plain
    /// string literal with no interpolation and no escape sequences.
    fn plain_row_string(&self, expr: &ast::Expr) -> Option<(String, u32)> {
        let decoded = plain_string(expr)?;
        let file = &self.sources.file(expr.span.file).text;
        let bytes = file.as_bytes();
        let mut start = expr.span.start as usize;
        let mut end = expr.span.end as usize;
        while start + 1 < end && bytes[start] == b'(' && bytes[end - 1] == b')' {
            start += 1;
            end -= 1;
            while start < end && bytes[start].is_ascii_whitespace() {
                start += 1;
            }
            while end > start && bytes[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
        }
        if end < start + 2 {
            return None;
        }
        let open = bytes[start];
        let close = bytes[end - 1];
        if !matches!(open, b'"' | b'\'') || open != close {
            return None;
        }
        let interior = &file[start + 1..end - 1];
        if interior != decoded {
            return None;
        }
        Some((decoded, (start + 1) as u32))
    }

    /// Phase A2 (running texel limit in declaration order) followed by Phase B
    /// (full PNG decode of every file declaration that passed Phase A).
    pub(super) fn check_texel_limit_and_decode(&mut self) {
        let mut total: u64 = 0;
        let mut limit_hit = false;
        for i in 0..self.image_decls.len() {
            let (texels, decl_span) = match &self.image_decls[i].state {
                ImageState::HeaderOk { width, height, .. } => (
                    u64::from(*width) * u64::from(*height),
                    self.image_decls[i].decl_span,
                ),
                _ => continue,
            };
            let next = total + texels;
            if limit_hit {
                self.image_decls[i].state = ImageState::Failed;
            } else if next > MAX_TEXELS {
                self.err_label(
                    format!("the program's images hold {next} texels"),
                    decl_span,
                    format!("a program has at most {MAX_TEXELS}"),
                );
                limit_hit = true;
                self.image_decls[i].state = ImageState::Failed;
            } else {
                if let ImageState::HeaderOk { offset, .. } = &mut self.image_decls[i].state {
                    *offset = total as u32;
                }
                total = next;
            }
        }

        // Phase B: decode PNG files whose headers and total passed Phase A.
        for i in 0..self.image_decls.len() {
            let pending = match &mut self.image_decls[i].state {
                ImageState::HeaderOk { pending_file, .. } => pending_file.take(),
                _ => None,
            };
            let Some((display, path_span, bytes)) = pending else {
                continue;
            };
            match png::decode(&bytes) {
                Ok(img) => {
                    if let ImageState::HeaderOk { rgba, .. } = &mut self.image_decls[i].state {
                        *rgba = img.rgba;
                    }
                }
                Err(err) => {
                    self.err_label(err.message(&display), path_span, err.label());
                    self.image_decls[i].state = ImageState::Failed;
                }
            }
        }
    }

    /// Evaluates an `ast::Expr` to a compile-time known `Int` without emitting
    /// errors. Used for declaration sizes (`Sheet` cell sizes and written
    /// picture dimensions).
    fn eval_known_int(&mut self, expr: &ast::Expr, decl_order: usize) -> Option<i64> {
        match &expr.kind {
            ast::ExprKind::Int(v) => Some(*v),
            ast::ExprKind::Unary {
                op: ast::UnaryOp::Neg,
                expr: inner,
            } => Some(self.eval_known_int(inner, decl_order)?.wrapping_neg()),
            ast::ExprKind::Binary { op, lhs, rhs } => {
                let a = self.eval_known_int(lhs, decl_order)?;
                let b = self.eval_known_int(rhs, decl_order)?;
                match op {
                    ast::BinaryOp::Add => Some(a.wrapping_add(b)),
                    ast::BinaryOp::Sub => Some(a.wrapping_sub(b)),
                    ast::BinaryOp::Mul => Some(a.wrapping_mul(b)),
                    ast::BinaryOp::Div => util::floor_div(a, b),
                    ast::BinaryOp::Mod => util::floor_mod(a, b),
                    ast::BinaryOp::Pow => util::wrapping_pow(a, b),
                    _ => None,
                }
            }
            ast::ExprKind::Const(name) => match self.global(name) {
                Some(Global::Const(id)) if self.consts[id.0].decl_order < decl_order => {
                    self.force_const(id);
                    match self.consts[id.0].state {
                        ConstState::Done { int, .. } => int,
                        _ => None,
                    }
                }
                _ => None,
            },
            ast::ExprKind::Member {
                recv,
                name,
                args,
                parens,
                block: None,
            } if args.as_ref().is_none_or(Vec::is_empty) => {
                if let ast::ExprKind::Const(owner) = &recv.kind
                    && let Some(Global::Sheet(img_id)) = self.global(owner)
                    && self.image_decls[img_id.0].decl_order < decl_order
                {
                    let (cols, rows, frames) = self.image_decls[img_id.0].sheet_counts()?;
                    let value = match name.name.as_str() {
                        "frames" => i64::from(frames),
                        "columns" => i64::from(cols),
                        "rows" => i64::from(rows),
                        _ => return None,
                    };
                    if let Some(parens) = *parens {
                        let full = format!("{owner}.{}", name.name);
                        self.reject_empty_call_parens(
                            &full,
                            &full,
                            name.span.end,
                            parens,
                            false,
                            Some(&full),
                        );
                    }
                    return Some(value);
                }
                if matches!(name.name.as_str(), "width" | "height") {
                    let (w, h) = self.eval_known_image_ast(recv, decl_order)?;
                    if let Some(parens) = *parens {
                        self.reject_empty_member_parens(recv, name, parens, false);
                    }
                    return Some(i64::from(if name.name == "width" { w } else { h }));
                }
                None
            }
            _ => None,
        }
    }

    /// Dimensions of a compile-time known image written as an AST expression
    /// before `decl_order`, without emitting errors.
    fn eval_known_image_ast(&mut self, expr: &ast::Expr, decl_order: usize) -> Option<(u32, u32)> {
        match &expr.kind {
            ast::ExprKind::Construct { name, args } if name.name == "Image" && args.is_empty() => {
                Some((0, 0))
            }
            ast::ExprKind::Const(name) => match self.global(name) {
                Some(Global::Const(id)) if self.consts[id.0].decl_order < decl_order => {
                    self.force_const(id);
                    match &self.consts[id.0].state {
                        ConstState::Done {
                            init: Some(init), ..
                        } => self.known_image_size(init).map(|(w, h, _)| (w, h)),
                        _ => None,
                    }
                }
                _ => None,
            },
            ast::ExprKind::Index { recv, index } => {
                let ast::ExprKind::Const(owner) = &recv.kind else {
                    return None;
                };
                let Some(Global::Sheet(img_id)) = self.global(owner) else {
                    return None;
                };
                if self.image_decls[img_id.0].decl_order >= decl_order {
                    return None;
                }
                let (_, _, frames) = self.image_decls[img_id.0].sheet_counts()?;
                let i = self.eval_known_int(index, decl_order)?;
                let frames = i64::from(frames);
                if i < -frames || i >= frames {
                    return None;
                }
                self.image_decls[img_id.0].dims()
            }
            ast::ExprKind::Member {
                recv,
                name,
                args,
                parens,
                block: None,
            } if args.as_ref().is_none_or(Vec::is_empty) => match name.name.as_str() {
                "first" | "last" => {
                    let ast::ExprKind::Const(owner) = &recv.kind else {
                        return None;
                    };
                    let Some(Global::Sheet(img_id)) = self.global(owner) else {
                        return None;
                    };
                    if self.image_decls[img_id.0].decl_order >= decl_order {
                        return None;
                    }
                    let dims = self.image_decls[img_id.0].dims()?;
                    if let Some(parens) = *parens {
                        let full = format!("{owner}.{}", name.name);
                        self.reject_empty_call_parens(
                            &full,
                            &full,
                            name.span.end,
                            parens,
                            false,
                            Some(&full),
                        );
                    }
                    Some(dims)
                }
                "flip_x" | "flip_y" | "turn_180" => {
                    let dims = self.eval_known_image_ast(recv, decl_order)?;
                    if let Some(parens) = *parens {
                        self.reject_empty_member_parens(recv, name, parens, false);
                    }
                    Some(dims)
                }
                "turn_cw" | "turn_ccw" => {
                    let (w, h) = self.eval_known_image_ast(recv, decl_order)?;
                    if let Some(parens) = *parens {
                        self.reject_empty_member_parens(recv, name, parens, false);
                    }
                    Some((h, w))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Heuristic for distinguishing a non-literal `String` path (e.g. a string
    /// constant, variable, interpolation, or concatenation) from a non-string
    /// argument in `Image(x)`.
    fn looks_like_string(&mut self, expr: &ast::Expr, decl_order: usize) -> bool {
        match &expr.kind {
            ast::ExprKind::Str(_) | ast::ExprKind::Var(_) => true,
            ast::ExprKind::Const(name) => match self.global(name) {
                Some(Global::Const(id)) if self.consts[id.0].decl_order < decl_order => {
                    self.force_const(id);
                    self.const_type(id) == Some(Type::String)
                }
                _ => false,
            },
            ast::ExprKind::Binary {
                op: ast::BinaryOp::Add,
                lhs,
                rhs,
            } => self.looks_like_string(lhs, decl_order) || self.looks_like_string(rhs, decl_order),
            ast::ExprKind::Member { name, .. } => matches!(
                name.name.as_str(),
                "to_s" | "upcase" | "downcase" | "ljust" | "rjust"
            ),
            _ => false,
        }
    }

    /// Compile-time dimensions `(width, height, has_side_effect)` of a typed
    /// `Image` expression, when the compiler knows the image.
    ///
    /// `has_side_effect` is true when evaluating the expression includes a
    /// runtime `SheetIndex` whose bounds must still be checked.
    pub(super) fn known_image_size(&self, expr: &tir::Expr) -> Option<(u32, u32, bool)> {
        match &expr.kind {
            ExprKind::ImageEmpty => Some((0, 0, false)),
            ExprKind::ImageDecl(id) => {
                let (w, h) = self.image_decls[id.0].dims()?;
                Some((w, h, false))
            }
            ExprKind::SheetFrame { image, .. } => {
                let (w, h) = self.image_decls[image.0].dims()?;
                Some((w, h, false))
            }
            ExprKind::SheetIndex { image, .. } => {
                let (w, h) = self.image_decls[image.0].dims()?;
                Some((w, h, true))
            }
            ExprKind::Builtin {
                op: Builtin::ImageFlipX | Builtin::ImageFlipY | Builtin::ImageTurn180,
                args,
            } if args.len() == 1 => self.known_image_size(&args[0]),
            ExprKind::Builtin {
                op: Builtin::ImageTurnCw | Builtin::ImageTurnCcw,
                args,
            } if args.len() == 1 => self
                .known_image_size(&args[0])
                .map(|(w, h, eff)| (h, w, eff)),
            ExprKind::Read(tir::Place {
                kind: tir::PlaceKind::Const(id),
                ..
            }) => match &self.consts[id.0].state {
                ConstState::Done {
                    init: Some(init), ..
                } => {
                    let (w, h, _) = self.known_image_size(init)?;
                    Some((w, h, false))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Returns `(sheet_name, ImageId)` when `expr` is a bare declared sheet
    /// name.
    pub(super) fn sheet_arg(&self, expr: &ast::Expr) -> Option<(String, ImageId)> {
        let ast::ExprKind::Const(name) = &expr.kind else {
            return None;
        };
        match self.global(name) {
            Some(Global::Sheet(id)) => Some((name.clone(), id)),
            _ => None,
        }
    }

    /// Reports a misplaced `Image(…)` or `Sheet(…)` declaration form.
    ///
    /// - `top_level_var`: directly in a top-level variable declaration or
    ///   assignment (`hero = Image("a.png")`).
    /// - `assign_var`: the variable name when directly assigned to one.
    pub(super) fn report_misplaced_decl(
        &mut self,
        expr: &ast::Expr,
        kind: ImageKind,
        assign_var: Option<&str>,
        top_level_var: bool,
    ) {
        let default_name = match kind {
            ImageKind::Image => "HERO",
            ImageKind::Sheet => "WALK",
        };
        let suggested = assign_var
            .map(str::to_ascii_uppercase)
            .filter(|name| name.starts_with(|c: char| c.is_ascii_uppercase()))
            .unwrap_or_else(|| default_name.to_string());
        let form = self.decl_form_snippet(expr, kind);

        if top_level_var {
            let subject = match kind {
                ImageKind::Image => "an image",
                ImageKind::Sheet => "a sheet",
            };
            self.err_label(
                format!("{subject} is declared as a constant"),
                expr.span,
                format!("write `{suggested} = {form}`: a constant's name begins with a capital"),
            );
            return;
        }

        if let Some(ConstUse::Constant(const_id)) = self.cx.const_use() {
            let const_name = self.consts[const_id.0].name.clone();
            let whole_span = self.consts[const_id.0].value.span;
            let label = match self.replace_span_text(whole_span, expr.span, &const_name) {
                Some(replaced) => {
                    format!(
                        "declare `{const_name} = {form}` and write `{replaced}` where it is drawn"
                    )
                }
                None => format!(
                    "declare `{const_name} = {form}` and use `{const_name}` where it is drawn"
                ),
            };
            self.err_label(
                "a declaration is the whole value of its constant",
                expr.span,
                label,
            );
            return;
        }

        let subject = match kind {
            ImageKind::Image => "an image",
            ImageKind::Sheet => "a sheet",
        };
        self.err_label(
            format!("{subject} is declared at the top level"),
            expr.span,
            format!("write `{suggested} = {form}` outside every system and function"),
        );
    }

    fn decl_form_snippet(&self, expr: &ast::Expr, kind: ImageKind) -> String {
        let text = &self.sources.file(expr.span.file).text;
        if let Some(slice) = text.get(expr.span.start as usize..expr.span.end as usize)
            && !slice.contains('\n')
            && slice.chars().count() <= 60
        {
            return slice.to_string();
        }
        match kind {
            ImageKind::Image => "Image(…)".to_string(),
            ImageKind::Sheet => "Sheet(…)".to_string(),
        }
    }

    fn replace_span_text(&self, whole: Span, inner: Span, replacement: &str) -> Option<String> {
        if whole.file != inner.file || whole.start > inner.start || inner.end > whole.end {
            return None;
        }
        let text = &self.sources.file(whole.file).text;
        let before = text.get(whole.start as usize..inner.start as usize)?;
        let after = text.get(inner.end as usize..whole.end as usize)?;
        let combined = format!("{before}{replacement}{after}");
        (!combined.contains('\n') && combined.chars().count() <= 60).then_some(combined)
    }

    /// Creates the `tir::Expr` for a declared single image constant.
    pub(super) fn image_decl_init(&self, id: ImageId, span: Span) -> tir::Expr {
        mk(ExprKind::ImageDecl(id), Type::Image, span)
    }
}
