//! `midnight assets`: lists declared images and sheets, and optionally writes
//! each declaration as a PNG file.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::json::Object;
use crate::png::{MAX_SIDE, crc32, encode_rgba};
use crate::source::SourceMap;
use crate::tir::{ImageKind, Program};

/// Maximum total texels allowed across all image declarations in a program.
pub const TEXEL_LIMIT: u64 = 33_554_432;

/// `N word` or `N words`.
fn counted(n: u64, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// Formats declared images and sheets as aligned text columns followed by a
/// summary line.
pub fn format_text(program: &Program, sources: &SourceMap) -> String {
    if program.images.is_empty() {
        return format!("0 declarations, 0 texels of {TEXEL_LIMIT}\n");
    }

    let mut rows: Vec<[String; 7]> = Vec::with_capacity(program.images.len());
    let mut total_texels: u64 = 0;

    for decl in &program.images {
        let file = &sources.file(decl.span.file).name;
        let line = sources.line(decl.span);
        let kind = match decl.kind {
            ImageKind::Image => "image",
            ImageKind::Sheet => "sheet",
        };
        let source = match &decl.path {
            Some(path) => format!("\"{path}\""),
            None => "written".to_string(),
        };
        let frames_col = match decl.kind {
            ImageKind::Sheet => format!(
                "{} of {}x{}, {} a row",
                counted(u64::from(decl.frames), "frame"),
                decl.cell_width,
                decl.cell_height,
                decl.columns,
            ),
            ImageKind::Image => String::new(),
        };
        let crc = format!("crc {:08x}", crc32(&decl.rgba));
        total_texels += u64::from(decl.width) * u64::from(decl.height);
        rows.push([
            format!("{file}:{line}"),
            decl.name.clone(),
            kind.to_string(),
            format!("{}x{}", decl.width, decl.height),
            source,
            frames_col,
            crc,
        ]);
    }

    let width = |column: usize| {
        rows.iter()
            .map(|row| row[column].chars().count())
            .max()
            .unwrap_or(0)
    };
    let widths = [width(0), width(1), width(2), width(3), width(4), width(5)];

    let mut out = String::new();
    for [c0, c1, c2, c3, c4, c5, c6] in &rows {
        out.push_str(&format!(
            "{c0:w0$}  {c1:w1$}  {c2:w2$}  {c3:w3$}  {c4:w4$}  {c5:w5$}  {c6}\n",
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2],
            w3 = widths[3],
            w4 = widths[4],
            w5 = widths[5],
        ));
    }
    out.push_str(&format!(
        "{}, {} of {TEXEL_LIMIT}\n",
        counted(rows.len() as u64, "declaration"),
        counted(total_texels, "texel"),
    ));
    out
}

/// Formats declared images and sheets as JSON lines: one `asset` line per
/// declaration, followed by one `assets` summary line.
pub fn format_json(program: &Program, sources: &SourceMap) -> String {
    let mut out = String::new();
    let mut total_texels: u64 = 0;

    for decl in &program.images {
        let file = &sources.file(decl.span.file).name;
        let line_no = sources.line(decl.span);
        let kind = match decl.kind {
            ImageKind::Image => "image",
            ImageKind::Sheet => "sheet",
        };
        let crc = format!("{:08x}", crc32(&decl.rgba));
        total_texels += u64::from(decl.width) * u64::from(decl.height);

        let mut line = Object::new("asset");
        line.str("file", file)
            .int("line", i64::from(line_no))
            .str("name", &decl.name)
            .str("type", kind)
            .int("width", i64::from(decl.width))
            .int("height", i64::from(decl.height))
            .str("crc", &crc);
        if let Some(path) = &decl.path {
            line.str("path", path);
        }
        if decl.kind == ImageKind::Sheet {
            line.int("cell_width", i64::from(decl.cell_width))
                .int("cell_height", i64::from(decl.cell_height))
                .int("frames", i64::from(decl.frames))
                .int("columns", i64::from(decl.columns));
        }
        out.push_str(&line.line());
    }

    let mut summary = Object::new("assets");
    summary
        .int("count", program.images.len() as i64)
        .int("texels", total_texels as i64)
        .int("limit", TEXEL_LIMIT as i64);
    out.push_str(&summary.line());
    out
}

/// Writes each declared image and sheet to `dir/NAME.png` at `scale` pixels
/// per texel. Validates ASCII case collisions and the 8192-pixel side limit
/// before creating `dir` or writing any file.
pub fn write_images(program: &Program, dir: &Path, scale: u32) -> Result<(), String> {
    let mut seen: HashMap<String, &str> = HashMap::with_capacity(program.images.len());
    for decl in &program.images {
        let lower = decl.name.to_ascii_lowercase();
        if let Some(first) = seen.insert(lower, decl.name.as_str()) {
            return Err(format!(
                "`{first}` and `{}` differ only in letter case and can't both be written with `--write`",
                decl.name
            ));
        }
    }

    for decl in &program.images {
        let scaled_w = u64::from(decl.width) * u64::from(scale);
        let scaled_h = u64::from(decl.height) * u64::from(scale);
        if scaled_w > u64::from(MAX_SIDE) || scaled_h > u64::from(MAX_SIDE) {
            let max_dim = decl.width.max(decl.height).max(1);
            let largest = MAX_SIDE / max_dim;
            return Err(format!(
                "`{}` at scale {scale} would be {scaled_w}x{scaled_h} pixels, over {MAX_SIDE}; the largest scale that fits is {largest}",
                decl.name
            ));
        }
    }

    fs::create_dir_all(dir)
        .map_err(|error| format!("can't create `{}`: {error}", dir.display()))?;

    for decl in &program.images {
        let path = dir.join(format!("{}.png", decl.name));
        let bytes = encode_rgba(decl.width, decl.height, &decl.rgba, scale);
        fs::write(&path, bytes)
            .map_err(|error| format!("can't write `{}`: {error}", path.display()))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::png::decode;
    use crate::source::{FileId, Span};
    use crate::tir::{Block, Body, Capabilities, ImageDecl};

    struct ScratchDir {
        path: PathBuf,
    }

    impl ScratchDir {
        fn new(tag: &str) -> ScratchDir {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "midnight-assets-test-{tag}-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            ScratchDir { path }
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn empty_program(images: Vec<ImageDecl>) -> Program {
        Program {
            records: Vec::new(),
            enums: Vec::new(),
            components: Vec::new(),
            resources: Vec::new(),
            events: Vec::new(),
            consts: Vec::new(),
            funcs: Vec::new(),
            summaries: Vec::new(),
            systems: Vec::new(),
            main: Body {
                locals: Vec::new(),
                block: Block {
                    stmts: Vec::new(),
                    value: None,
                },
            },
            window: None,
            camera2d: None,
            gradient: None,
            images,
            capabilities: Capabilities::default(),
        }
    }

    fn sample_sources() -> (SourceMap, FileId) {
        let mut sources = SourceMap::new();
        let text = "\n".repeat(25);
        let file = sources.add("moths.12am".to_string(), PathBuf::from("moths.12am"), text);
        (sources, file)
    }

    fn span_at_line(file: FileId, line: u32) -> Span {
        let offset = line.saturating_sub(1);
        Span::new(file, offset, offset + 1)
    }

    fn make_image(
        file: FileId,
        line: u32,
        name: &str,
        path: Option<&str>,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> ImageDecl {
        ImageDecl {
            name: name.to_string(),
            span: span_at_line(file, line),
            kind: ImageKind::Image,
            path: path.map(str::to_string),
            width,
            height,
            cell_width: width,
            cell_height: height,
            columns: 1,
            frames: 1,
            offset: 0,
            rgba,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make_sheet(
        file: FileId,
        line: u32,
        name: &str,
        path: &str,
        width: u32,
        height: u32,
        cell_width: u32,
        cell_height: u32,
        rgba: Vec<u8>,
    ) -> ImageDecl {
        let columns = width / cell_width;
        let rows = height / cell_height;
        ImageDecl {
            name: name.to_string(),
            span: span_at_line(file, line),
            kind: ImageKind::Sheet,
            path: Some(path.to_string()),
            width,
            height,
            cell_width,
            cell_height,
            columns,
            frames: columns * rows,
            offset: 0,
            rgba,
        }
    }

    #[test]
    fn format_text_and_json_empty() {
        let (sources, _) = sample_sources();
        let program = empty_program(Vec::new());
        assert_eq!(
            format_text(&program, &sources),
            "0 declarations, 0 texels of 33554432\n"
        );
        assert_eq!(
            format_json(&program, &sources),
            "{\"kind\":\"assets\",\"count\":0,\"texels\":0,\"limit\":33554432}\n"
        );
    }

    #[test]
    fn format_text_and_json_with_sheets_and_images() {
        let (sources, file) = sample_sources();
        let moth_rgba = vec![10u8; 64 * 16 * 4];
        let moon_rgba = vec![20u8; 24 * 24 * 4];
        let lamp_rgba = vec![30u8; 8 * 12 * 4];
        let star_rgba = vec![40u8; 5 * 5 * 4];
        let moth_crc = format!("{:08x}", crc32(&moth_rgba));
        let moon_crc = format!("{:08x}", crc32(&moon_rgba));
        let lamp_crc = format!("{:08x}", crc32(&lamp_rgba));
        let star_crc = format!("{:08x}", crc32(&star_rgba));

        let program = empty_program(vec![
            make_sheet(file, 2, "MOTH", "art/moth.png", 64, 16, 16, 16, moth_rgba),
            make_image(file, 3, "MOON", Some("art/moon.png"), 24, 24, moon_rgba),
            make_image(file, 6, "LAMP", None, 8, 12, lamp_rgba),
            make_image(file, 21, "STAR", None, 5, 5, star_rgba),
        ]);

        let expected_text = format!(
            "moths.12am:2   MOTH  sheet  64x16  \"art/moth.png\"  4 frames of 16x16, 4 a row  crc {moth_crc}\n\
             moths.12am:3   MOON  image  24x24  \"art/moon.png\"                              crc {moon_crc}\n\
             moths.12am:6   LAMP  image  8x12   written                                     crc {lamp_crc}\n\
             moths.12am:21  STAR  image  5x5    written                                     crc {star_crc}\n\
             4 declarations, 1721 texels of 33554432\n"
        );
        assert_eq!(format_text(&program, &sources), expected_text);

        let expected_json = format!(
            "{{\"kind\":\"asset\",\"file\":\"moths.12am\",\"line\":2,\"name\":\"MOTH\",\"type\":\"sheet\",\"width\":64,\"height\":16,\"crc\":\"{moth_crc}\",\"path\":\"art/moth.png\",\"cell_width\":16,\"cell_height\":16,\"frames\":4,\"columns\":4}}\n\
             {{\"kind\":\"asset\",\"file\":\"moths.12am\",\"line\":3,\"name\":\"MOON\",\"type\":\"image\",\"width\":24,\"height\":24,\"crc\":\"{moon_crc}\",\"path\":\"art/moon.png\"}}\n\
             {{\"kind\":\"asset\",\"file\":\"moths.12am\",\"line\":6,\"name\":\"LAMP\",\"type\":\"image\",\"width\":8,\"height\":12,\"crc\":\"{lamp_crc}\"}}\n\
             {{\"kind\":\"asset\",\"file\":\"moths.12am\",\"line\":21,\"name\":\"STAR\",\"type\":\"image\",\"width\":5,\"height\":5,\"crc\":\"{star_crc}\"}}\n\
             {{\"kind\":\"assets\",\"count\":4,\"texels\":1721,\"limit\":33554432}}\n"
        );
        assert_eq!(format_json(&program, &sources), expected_json);
    }

    #[test]
    fn format_text_without_sheets_keeps_empty_sixth_column() {
        let mut sources = SourceMap::new();
        let file = sources.add(
            "a.12am".to_string(),
            PathBuf::from("a.12am"),
            "\n".repeat(12),
        );
        let hero_rgba = vec![1u8; 16 * 16 * 4];
        let dot_rgba = vec![2u8; 2 * 2 * 4];
        let hero_crc = format!("{:08x}", crc32(&hero_rgba));
        let dot_crc = format!("{:08x}", crc32(&dot_rgba));

        let program = empty_program(vec![
            make_image(file, 1, "HERO", Some("art/hero.png"), 16, 16, hero_rgba),
            make_image(file, 10, "DOT", None, 2, 2, dot_rgba),
        ]);

        let expected = format!(
            "a.12am:1   HERO  image  16x16  \"art/hero.png\"    crc {hero_crc}\n\
             a.12am:10  DOT   image  2x2    written           crc {dot_crc}\n\
             2 declarations, 260 texels of 33554432\n"
        );
        assert_eq!(format_text(&program, &sources), expected);
    }

    #[test]
    fn format_text_singular_counts() {
        let mut sources = SourceMap::new();
        let file = sources.add(
            "one.12am".to_string(),
            PathBuf::from("one.12am"),
            "\n".into(),
        );
        let rgba = vec![255, 0, 0, 255];
        let crc = format!("{:08x}", crc32(&rgba));
        let program = empty_program(vec![make_sheet(
            file, 1, "ONE", "one.png", 1, 1, 1, 1, rgba,
        )]);
        let expected = format!(
            "one.12am:1  ONE  sheet  1x1  \"one.png\"  1 frame of 1x1, 1 a row  crc {crc}\n\
             1 declaration, 1 texel of 33554432\n"
        );
        assert_eq!(format_text(&program, &sources), expected);
    }

    #[test]
    fn write_images_normal_scale_and_determinism() {
        let (_, file) = sample_sources();
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, // row 0
            0, 0, 255, 255, 10, 20, 30, 128, // row 1
        ];
        let program = empty_program(vec![make_image(file, 1, "DOT", None, 2, 2, rgba.clone())]);

        let dir1 = ScratchDir::new("write1");
        let dir2 = ScratchDir::new("write2");
        write_images(&program, &dir1.path, 1).unwrap();
        write_images(&program, &dir2.path, 1).unwrap();

        let bytes1 = fs::read(dir1.path.join("DOT.png")).unwrap();
        let bytes2 = fs::read(dir2.path.join("DOT.png")).unwrap();
        assert_eq!(bytes1, bytes2, "identical texels produce identical bytes");

        let decoded = decode(&bytes1).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 2));
        assert_eq!(decoded.rgba, rgba);

        let dir3 = ScratchDir::new("write-scale3");
        write_images(&program, &dir3.path, 3).unwrap();
        let scaled = decode(&fs::read(dir3.path.join("DOT.png")).unwrap()).unwrap();
        assert_eq!((scaled.width, scaled.height), (6, 6));
        // Top-left 3x3 block is red; bottom-right 3x3 block is (10, 20, 30, 128).
        assert_eq!(&scaled.rgba[0..4], &[255, 0, 0, 255]);
        let br = (5 * 6 + 5) * 4;
        assert_eq!(&scaled.rgba[br..br + 4], &[10, 20, 30, 128]);
    }

    #[test]
    fn write_images_rejects_ascii_case_collision_before_creating_dir() {
        let (_, file) = sample_sources();
        let program = empty_program(vec![
            make_image(file, 1, "Hero", None, 1, 1, vec![0; 4]),
            make_image(file, 2, "HERO", None, 1, 1, vec![255; 4]),
        ]);
        let dir = ScratchDir::new("collision");
        let err = write_images(&program, &dir.path, 1).unwrap_err();
        assert!(err.contains("`Hero`"), "{err}");
        assert!(err.contains("`HERO`"), "{err}");
        assert!(
            !dir.path.exists(),
            "must not create dir on validation error"
        );
    }

    #[test]
    fn write_images_rejects_scale_overflow_with_largest_fitting_scale() {
        let (_, file) = sample_sources();
        let program = empty_program(vec![
            make_image(file, 1, "SMALL", None, 10, 10, vec![0; 10 * 10 * 4]),
            make_image(file, 2, "WIDE", None, 3000, 100, vec![0; 3000 * 100 * 4]),
        ]);
        let dir = ScratchDir::new("overflow");
        let err = write_images(&program, &dir.path, 3).unwrap_err();
        assert!(err.contains("`WIDE`"), "{err}");
        assert!(err.contains("2"), "largest scale for 3000 is 2: {err}");
        assert!(!dir.path.exists(), "must not write anything on scale error");
    }
}
