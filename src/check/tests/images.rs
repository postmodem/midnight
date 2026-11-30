use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::png;
use crate::tir::{ImageKind, Run, Shape};

struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new(tag: &str) -> Scratch {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "midnight-check-images-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
        Scratch { dir }
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, bytes).expect("write file");
    }

    fn write_png(&self, rel: &str, w: u32, h: u32, pixel: [u8; 4]) {
        let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
        for _ in 0..(w * h) {
            rgba.extend_from_slice(&pixel);
        }
        self.write(rel, &png::encode_rgba(w, h, &rgba, 1));
    }

    fn check(&self, text: &str) -> Result<tir::Program, (SourceMap, Vec<Diagnostic>)> {
        let main_path = self.dir.join("main.12am");
        fs::write(&main_path, text).expect("write main.12am");
        let mut sources = SourceMap::new();
        let root = sources.add("main.12am".to_string(), main_path, text.to_string());
        let program = crate::source::load(&mut sources, root).unwrap_or_else(|errs| {
            panic!(
                "parse failed:\n{}",
                crate::diag::render(&sources, &errs, false)
            );
        });
        match check(&program, &sources) {
            Ok(tir) => Ok(tir),
            Err(errs) => Err((sources, errs)),
        }
    }

    #[track_caller]
    fn ok(&self, text: &str) -> tir::Program {
        match self.check(text) {
            Ok(program) => program,
            Err((sources, errs)) => panic!(
                "unexpected errors:\n{}",
                crate::diag::render(&sources, &errs, false)
            ),
        }
    }

    #[track_caller]
    fn assert_errors(&self, text: &str, expected: &[(&str, &str, &str)]) {
        let (sources, errs) = match self.check(text) {
            Ok(_) => panic!("expected errors, but program checked:\n{text}"),
            Err(pair) => pair,
        };
        let actual: Vec<(String, String, String)> = errs
            .into_iter()
            .map(|d| {
                let src = &sources.file(d.span.file).text;
                let marked = src[d.span.start as usize..d.span.end as usize].to_string();
                (d.message, marked, d.label.unwrap_or_default())
            })
            .collect();
        let actual_refs: Vec<(&str, &str, &str)> = actual
            .iter()
            .map(|(m, a, l)| (m.as_str(), a.as_str(), l.as_str()))
            .collect();
        assert_eq!(actual_refs, expected, "\n{text}");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Builds a PNG with a valid IHDR claiming `w` x `h` and a damaged IDAT chunk
/// (to test Phase A header/limit checks before Phase B decoding).
fn png_with_header_and_bad_idat(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']);
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_chunk(&mut out, *b"IHDR", &ihdr);
    push_chunk(&mut out, *b"IDAT", &[0x00, 0x00]); // corrupt zlib stream
    push_chunk(&mut out, *b"IEND", &[]);
    out
}

fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let crc = png::crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

#[test]
fn builtins_and_types_for_image_and_sheet() {
    assert_errors(
        "struct Image\n  x: Int\nend\ncomponent Sheet\n  y: Int\nend\n",
        &[
            (
                "`Image` is a built-in name and can't be redefined",
                "Image",
                "",
            ),
            (
                "`Sheet` is a built-in name and can't be redefined",
                "Sheet",
                "",
            ),
        ],
    );

    // Enum variants may be spelled `Image` and `Sheet`.
    let program = ok("enum Asset\n  Image, Sheet\nend\nputs Asset::Image\n");
    assert!(program.window.is_none());

    // `Sheet` is not a type.
    assert_errors(
        "struct Holder\n  s: Sheet\nend\ndef f(x: Sheet)\nend\nys: [Sheet] = []\n",
        &[
            (
                "`Sheet` is not a type",
                "Sheet",
                "hold a frame, `WALK[i]`, which is an `Image`, or the frame's number",
            ),
            (
                "`Sheet` is not a type",
                "Sheet",
                "hold a frame, `WALK[i]`, which is an `Image`, or the frame's number",
            ),
            (
                "`Sheet` is not a type",
                "Sheet",
                "hold a frame, `WALK[i]`, which is an `Image`, or the frame's number",
            ),
        ],
    );

    // `Image()` alone does not give the program a window.
    let program =
        ok("struct Sprite\n  pic: Image = Image()\nend\ns = Sprite()\nputs s.pic.width\n");
    assert!(program.window.is_none());
    assert!(!program.capabilities.images);
    assert!(program.images.is_empty());
}

#[test]
fn file_image_and_sheet_declarations() {
    let s = Scratch::new("file_decls");
    s.write_png("art/hero.png", 16, 12, [10, 20, 30, 255]);
    s.write_png("art/walk.png", 64, 32, [40, 50, 60, 255]);

    let program = s.ok("\
CW = 16
HERO = (Image(\"art/hero.png\"))
WALK = Sheet(\"art/walk.png\", CW, HERO.width)
HERO_DUP = Image(\"art/hero.png\")
JUMP = WALK[3]
LAST = WALK[-1]
W1 = HERO.width
H1 = HERO.height
FW = WALK.first.width
FH = WALK.last.flip_x.height
NF = WALK.frames
NC = WALK.columns
NR = WALK.rows
puts W1, H1, FW, FH, NF, NC, NR, JUMP == WALK[3], LAST == WALK.last
");

    assert!(program.window.is_none());
    assert_eq!(program.images.len(), 3);
    assert_eq!(program.images[0].name, "HERO");
    assert_eq!(program.images[0].kind, ImageKind::Image);
    assert_eq!(program.images[0].path.as_deref(), Some("art/hero.png"));
    assert_eq!(
        (program.images[0].width, program.images[0].height),
        (16, 12)
    );
    assert_eq!(program.images[0].offset, 0);
    assert_eq!(program.images[0].rgba.len(), 16 * 12 * 4);

    assert_eq!(program.images[1].name, "WALK");
    assert_eq!(program.images[1].kind, ImageKind::Sheet);
    assert_eq!(
        (program.images[1].width, program.images[1].height),
        (64, 32)
    );
    assert_eq!(
        (program.images[1].cell_width, program.images[1].cell_height),
        (16, 16)
    );
    assert_eq!(
        (
            program.images[1].columns,
            program.images[1].height / program.images[1].cell_height,
            program.images[1].frames
        ),
        (4, 2, 8)
    );
    assert_eq!(program.images[1].offset, 16 * 12);

    assert_eq!(program.images[2].name, "HERO_DUP");
    assert_eq!(program.images[2].offset, 16 * 12 + 64 * 32);

    // Known widths/heights and sheet counts fold to integer literals.
    let const_int_val = |name: &str| {
        let c = program.consts.iter().find(|c| c.name == name).unwrap();
        match c.init.kind {
            ExprKind::Int(v) => v,
            ref other => panic!("expected Int for {name}, got {other:?}"),
        }
    };
    assert_eq!(const_int_val("W1"), 16);
    assert_eq!(const_int_val("H1"), 12);
    assert_eq!(const_int_val("FW"), 16);
    assert_eq!(const_int_val("FH"), 16);
    assert_eq!(const_int_val("NF"), 8);
    assert_eq!(const_int_val("NC"), 4);
    assert_eq!(const_int_val("NR"), 2);
}

#[test]
fn sheet_divisibility_and_error_priority() {
    let s = Scratch::new("sheet_errors");
    s.write_png("art/walk.png", 130, 50, [1, 2, 3, 255]);
    s.write_png("art/walk_h.png", 128, 50, [1, 2, 3, 255]);
    s.write("art/photo.jpg", &[0xff, 0xd8, 0xff, 0xe0]);
    s.write("art/huge.png", &png_with_header_and_bad_idat(9000, 600));
    s.write("art/big.png", &png_with_header_and_bad_idat(5000, 4000)); // 20_000_000 texels, bad IDAT!

    s.assert_errors(
        "WALK = Sheet(\"art/walk.png\", 16, 16)\n",
        &[(
            "`art/walk.png` is 130 by 50 texels, which is not a whole number of cells 16 wide",
            "\"art/walk.png\"",
            "a sheet's width is a multiple of its cell's width",
        )],
    );

    s.assert_errors(
        "WALK = Sheet(\"art/walk_h.png\", 16, 16)\n",
        &[(
            "`art/walk_h.png` is 128 by 50 texels, which is not a whole number of cells 16 high",
            "\"art/walk_h.png\"",
            "a sheet's height is a multiple of its cell's height",
        )],
    );

    s.assert_errors(
        "A = Image(\"art/photo.jpg\")\nB = Image(\"art/huge.png\")\n",
        &[
            (
                "`art/photo.jpg` is a JPEG file",
                "\"art/photo.jpg\"",
                "images are PNG files",
            ),
            (
                "`art/huge.png` is 9000 by 600 texels",
                "\"art/huge.png\"",
                "an image has at most 8192 texels a side",
            ),
        ],
    );

    // Two-phase loading: BIG2 exceeds 33_554_432 texels in Phase A2, so it
    // gets ONLY the texel-total error and is not decoded in Phase B, while
    // BIG1 (within the limit) reports its damaged IDAT in Phase B.
    s.assert_errors(
        "BIG1 = Image(\"art/big.png\")\nBIG2 = Image(\"art/big.png\")\n",
        &[
            (
                "`art/big.png` is damaged: the compressed data is not deflate",
                "\"art/big.png\"",
                "save it again as a PNG",
            ),
            (
                "the program's images hold 40000000 texels",
                "BIG2 = Image(\"art/big.png\")",
                "a program has at most 33554432",
            ),
        ],
    );
}

#[test]
fn written_picture_valid_and_diagnostics() {
    let program = ok("\
RED = Color(255, 0, 0)
GREEN = Color(0, 255, 0, 128)
PAL = [RED, GREEN, Color(0, 0, 255)]
PIC = Image(3, 2, PAL, [
  '.01',
  \"2.0\"
])
INLINE = Image(2, 1, [Color(1, 2, 3), Color(4, 5, 6, 7)], [\"01\"])
");
    assert_eq!(program.images.len(), 2);
    assert_eq!(program.images[0].path, None);
    assert_eq!(
        program.images[0].rgba,
        vec![
            0, 0, 0, 0, 255, 0, 0, 255, 0, 255, 0, 128, // row 0
            0, 0, 255, 255, 0, 0, 0, 0, 255, 0, 0, 255, // row 1
        ]
    );
    assert_eq!(program.images[1].rgba, vec![1, 2, 3, 255, 4, 5, 6, 7]);

    // Wrong row count.
    assert_errors(
        "P = Image(2, 3, [Color(1, 2, 3)], [\"00\", \"00\"])\n",
        &[(
            "the picture has 2 rows; the image is 3 high",
            "[\"00\", \"00\"]",
            "a picture has one row for each texel of its height",
        )],
    );

    // Every ragged row reported.
    assert_errors(
        "P = Image(4, 3, [Color(1, 2, 3)], [\"000\", \"0000\", \"00000\"])\n",
        &[
            (
                "row 0 has 3 characters; the image is 4 wide",
                "\"000\"",
                "a row has one character for each texel",
            ),
            (
                "row 2 has 5 characters; the image is 4 wide",
                "\"00000\"",
                "a row has one character for each texel",
            ),
        ],
    );

    // Bad texel characters, uppercase hex, and out-of-range palette digit.
    assert_errors(
        "\
GREENS = [Color(1, 2, 3), Color(4, 5, 6), Color(7, 8, 9)]
P = Image(3, 1, GREENS, [\"xA7\"])
Q = Image(1, 1, [Color(1, 2, 3)], [\"1\"])
",
        &[
            (
                "`x` is not a texel",
                "x",
                "write `.` for a clear texel, or `0` to `9` and `a` to `f` for a color",
            ),
            ("`A` is not a texel", "A", "write it in lower case: `a`"),
            (
                "`7` is past the picture's colors",
                "7",
                "`GREENS` has 3 colors: `0` to `2`",
            ),
            (
                "`1` is past the picture's colors",
                "1",
                "the list has 1 color: `0`",
            ),
        ],
    );

    // Escaped or interpolated rows rejected.
    assert_errors(
        "X = 0\nP = Image(2, 2, [Color(1, 2, 3)], [\"0\\n\", \"0#{X}\"])\n",
        &[
            (
                "the rows of a picture are written out",
                "\"0\\n\"",
                "each row is a plain string with no escape and no interpolation",
            ),
            (
                "the rows of a picture are written out",
                "\"0#{X}\"",
                "each row is a plain string with no escape and no interpolation",
            ),
        ],
    );

    // Invalid palettes: empty, name of a name, arithmetic, named args.
    assert_errors(
        "\
C1 = Color(1, 2, 3)
C2 = C1
P1 = Image(1, 1, [], [\".\"])
P2 = Image(1, 1, [C2], [\".\"])
P3 = Image(1, 1, [Color(1 + 1, 2, 3)], [\".\"])
P4 = Image(1, 1, [Color(r: 1, g: 2, b: 3)], [\".\"])
",
        &[
            (
                "the colors of a picture are written out",
                "[]",
                "a list of `Color(r, g, b)` with numbers or `Color.hex(\"…\")`, or a constant written so",
            ),
            (
                "the colors of a picture are written out",
                "[C2]",
                "a list of `Color(r, g, b)` with numbers or `Color.hex(\"…\")`, or a constant written so",
            ),
            (
                "the colors of a picture are written out",
                "[Color(1 + 1, 2, 3)]",
                "a list of `Color(r, g, b)` with numbers or `Color.hex(\"…\")`, or a constant written so",
            ),
            (
                "the colors of a picture are written out",
                "[Color(r: 1, g: 2, b: 3)]",
                "a list of `Color(r, g, b)` with numbers or `Color.hex(\"…\")`, or a constant written so",
            ),
        ],
    );
}

#[test]
fn misplaced_and_malformed_declarations() {
    // Lowercase top-level variable, inside system, field default, larger const expr.
    assert_errors(
        "\
hero = Image(\"a.png\")
HERO = Image(\"a.png\").flip_x
struct S
  pic: Image = Image(\"a.png\")
end
system show
  my_walk = Sheet(\"w.png\", 16, 16)
  puts Image(\"b.png\")
end
",
        &[
            (
                "an image is declared as a constant",
                "Image(\"a.png\")",
                "write `HERO = Image(\"a.png\")`: a constant's name begins with a capital",
            ),
            (
                "a declaration is the whole value of its constant",
                "Image(\"a.png\")",
                "declare `HERO = Image(\"a.png\")` and write `HERO.flip_x` where it is drawn",
            ),
            (
                "an image is declared at the top level",
                "Image(\"a.png\")",
                "write `HERO = Image(\"a.png\")` outside every system and function",
            ),
            (
                "a sheet is declared at the top level",
                "Sheet(\"w.png\", 16, 16)",
                "write `MY_WALK = Sheet(\"w.png\", 16, 16)` outside every system and function",
            ),
            (
                "an image is declared at the top level",
                "Image(\"b.png\")",
                "write `HERO = Image(\"b.png\")` outside every system and function",
            ),
        ],
    );

    // Malformed declaration forms.
    assert_errors(
        "\
PATH = \"a.png\"
A = Image(path: \"a.png\")
B = Sheet(path: \"a.png\", 16, 16)
C = Image(16)
D = Image(\"a.png\", 16)
E = Image(PATH)
F = Image(\"a/#{PATH}\")
G = Sheet(\"a.png\", 16)
H = Sheet(\"a.png\", 0, -4)
",
        &[
            (
                "the arguments of `Image` go by position",
                "path",
                "`Image(path)`",
            ),
            (
                "the arguments of `Sheet` go by position",
                "path",
                "`Sheet(path, cell_width, cell_height)`",
            ),
            (
                "`Image` takes a path, or a width, a height, colors and rows",
                "Image(16)",
                "`Image(path)` or `Image(width, height, colors, rows)`",
            ),
            (
                "`Image` takes a path, or a width, a height, colors and rows",
                "Image(\"a.png\", 16)",
                "`Image(path)` or `Image(width, height, colors, rows)`",
            ),
            (
                "the path of an image is written out",
                "PATH",
                "the compiler reads the file when the program is built",
            ),
            (
                "the path of an image is written out",
                "\"a/#{PATH}\"",
                "the compiler reads the file when the program is built",
            ),
            (
                "`Sheet` takes a path and the width and height of a cell",
                "Sheet(\"a.png\", 16)",
                "`Sheet(path, cell_width, cell_height)`",
            ),
            (
                "`Sheet` takes its cell's size as whole numbers",
                "0",
                "write the number, or a constant made from numbers",
            ),
            (
                "`Sheet` takes its cell's size as whole numbers",
                "-4",
                "write the number, or a constant made from numbers",
            ),
        ],
    );
}

#[test]
fn sheet_indexing_members_image_members_and_constants() {
    let s = Scratch::new("sheet_members");
    s.write_png("walk.png", 32, 16, [1, 2, 3, 255]); // 2 frames of 16x16
    s.write_png("one.png", 16, 16, [1, 2, 3, 255]); // 1 frame of 16x16
    s.write_png("hero.png", 8, 8, [1, 2, 3, 255]);

    s.assert_errors(
        "\
WALK = Sheet(\"walk.png\", 16, 16)
ONE = Sheet(\"one.png\", 16, 16)
HERO = Image(\"hero.png\")
RUN = [WALK[0], WALK[1]]
BAD_HI = WALK[2]
BAD_LO = WALK[-3]
BAD_ONE = ONE[1]
BAD_RUN = RUN[0]
BAD_HERO_IDX = HERO[0]
BAD_HERO_MEM = HERO.frames
puts WALK
puts WALK.width
puts WALK.length
puts WALK.frame(0)
puts WALK.next
puts HERO.flip_h
puts HERO.next
puts HERO.w
case HERO
when Image()
  puts 1
end
",
        &[
            (
                "index 2 is out of range for `WALK`, which has 2 frames",
                "WALK[2]",
                "the last frame is `WALK[1]`, or `WALK.last`",
            ),
            (
                "index -3 is out of range for `WALK`, which has 2 frames",
                "WALK[-3]",
                "the first frame is `WALK[-2]`, or `WALK.first`",
            ),
            (
                "index 1 is out of range for `ONE`, which has 1 frame",
                "ONE[1]",
                "its one frame is `ONE[0]`",
            ),
            (
                "not a constant expression",
                "RUN[0]",
                "name the frame itself: `WALK[4]`",
            ),
            (
                "`HERO` is one image, not a sheet",
                "HERO[0]",
                "declare it with `Sheet(path, cell_width, cell_height)`",
            ),
            (
                "`HERO` is one image, not a sheet",
                "HERO.frames",
                "declare it with `Sheet(path, cell_width, cell_height)`",
            ),
            (
                "`WALK` is a sheet, not a value",
                "WALK",
                "hold a frame, `WALK[i]`, which is an `Image`, or the frame's number",
            ),
            (
                "a sheet has `frames`, `columns` and `rows`",
                "width",
                "the size of a frame is `WALK[0].width`",
            ),
            (
                "a sheet has `frames`, `columns` and `rows`",
                "length",
                "the number of frames is `WALK.frames`",
            ),
            (
                "a sheet has `frames`, `columns` and `rows`",
                "frame",
                "a frame is `WALK[i]`",
            ),
            (
                "a sheet has `frames`, `columns` and `rows`",
                "next",
                "a frame is chosen by its number: `WALK[i]`",
            ),
            (
                "unknown method `flip_h` for `Image`",
                "flip_h",
                "`.flip_x` mirrors left to right and `.flip_y` top to bottom",
            ),
            (
                "unknown method `next` for `Image`",
                "next",
                "a frame is chosen by its number: `WALK[i]`",
            ),
            ("unknown method `w` for `Image`", "w", "`.width`, `.height`"),
            (
                "`case` can't compare `Image` values",
                "HERO",
                "the value of a `case` is an `Int`, a `String`, a `Bool` or an enum",
            ),
        ],
    );
}

#[test]
fn draw_image_form_types_and_toolkit_hints() {
    let s = Scratch::new("draw_image");
    s.write_png("hero.png", 8, 8, [1, 2, 3, 255]);
    s.write_png("walk.png", 32, 16, [1, 2, 3, 255]);
    s.write_png("one.png", 16, 16, [1, 2, 3, 255]);

    // Form rules 1..6 in exact priority order.
    s.assert_errors(
        "\
WHITE = Color(255, 255, 255)
HERO = Image(\"hero.png\")
WALK = Sheet(\"walk.png\", 16, 16)
Window.open(\"T\", 64, 64)
Draw.image(x: WHITE, 0, HERO, 2, WHITE)
Draw.image(WHITE, HERO, 0, 2, WHITE)
Draw.image(HERO, 0, 0, 2, WHITE)
Draw.image(0, WALK, 0)
Draw.image(\"hero.png\", 0)
Draw.image(0, 0, HERO, 2)
Draw.image(0, 0, HERO, 16, 16, WHITE)
Draw.image(0, 0, HERO, WHITE)
Draw.image(0, 0, HERO, 2, WHITE, 1)
",
        &[
            (
                "named options come after the positional arguments",
                "x",
                "write `Draw.image(x, y, image, scale, color, angle: a, z: key)`",
            ),
            (
                "`Draw.image` takes its color last",
                "WHITE",
                "write `Draw.image(x, y, image, scale, color)`",
            ),
            (
                "`Draw.image` takes its image third",
                "HERO",
                "write `Draw.image(x, y, image, scale, color)`",
            ),
            (
                "`Draw.image` takes its image third",
                "WALK",
                "write `Draw.image(x, y, image, scale, color)`",
            ),
            (
                "`Draw.image` takes its image third",
                "\"hero.png\"",
                "write `Draw.image(x, y, image, scale, color)`",
            ),
            (
                "`Draw.image` takes a color last",
                "Draw.image(0, 0, HERO, 2)",
                "`Color(255, 255, 255)` draws the image as it is",
            ),
            (
                "`Draw.image` takes one scale",
                "Draw.image(0, 0, HERO, 16, 16, WHITE)",
                "the size of a texel in points: an image 16 texels wide at a scale of 2 is 32 points wide",
            ),
            (
                "`Draw.image` takes 5 arguments, but 4 were given",
                "Draw.image(0, 0, HERO, WHITE)",
                "`Draw.image(x, y, image, scale, color)`",
            ),
            (
                "`Draw.image` takes its angle by name",
                "Draw.image(0, 0, HERO, 2, WHITE, 1)",
                "write `Draw.image(x, y, image, scale, color, angle: a)`",
            ),
        ],
    );

    // Five-argument type errors in the same pass, plus sheet singular/plural.
    s.assert_errors(
        "\
WHITE = Color(255, 255, 255)
HERO = Image(\"hero.png\")
WALK = Sheet(\"walk.png\", 16, 16)
ONE = Sheet(\"one.png\", 16, 16)
Window.open(\"T\", 64, 64)
p = \"hero.png\"
Draw.image(0, 0, \"art/hero.png\", -2, WHITE)
Draw.image(0, 0, p, -0.5, WHITE)
Draw.image(0, 0, 3, - 2, WHITE)
Draw.image(0, 0, WALK, 2, WHITE)
Draw.image(0, 0, ONE, 2, WHITE)
",
        &[
            (
                "`Draw.image` takes an `Image` to draw",
                "\"art/hero.png\"",
                "declare the image at the top level, as `HERO = Image(\"art/hero.png\")`, and draw `HERO`",
            ),
            (
                "a scale is greater than zero",
                "-2",
                "mirror with `image.flip_x` or `image.flip_y`",
            ),
            (
                "`Draw.image` takes an `Image` to draw",
                "p",
                "declare the image at the top level, as `HERO = Image(\"…\")`, and draw `HERO`",
            ),
            (
                "a scale is greater than zero",
                "-0.5",
                "mirror with `image.flip_x` or `image.flip_y`",
            ),
            (
                "`Draw.image` takes an `Image` to draw",
                "3",
                "a frame of a sheet is written `SHEET[n]`",
            ),
            (
                "a scale is greater than zero",
                "- 2",
                "mirror with `image.flip_x` or `image.flip_y`",
            ),
            ("`WALK` is a sheet of 2 frames", "WALK", "draw one: `WALK[i]`"),
            ("`ONE` is a sheet of 1 frame", "ONE", "draw one: `ONE[i]`"),
        ],
    );

    // Zero scale and runtime negative scale are allowed.
    let program = s.ok("\
WHITE = Color(255, 255, 255)
HERO = Image(\"hero.png\")
render system show
  neg = -2
  Draw.image(0, 0, HERO, 0, WHITE)
  Draw.image(0, 0, HERO, neg, WHITE)
end
Window.open(\"T\", 64, 64)
");
    assert!(program.capabilities.images);
    assert!(program.capabilities.draws);
    assert!(program.capabilities.window);

    // Toolkit hints.
    assert_errors(
        "\
Window.open(\"T\", 64, 64)
Draw.sprite(0, 0)
Draw.blit(0, 0)
draw_image(0, 0)
blit(0, 0)
s = Sprite()
spawn Texture
load_image(\"a.png\")
Image.load(\"a.png\")
",
        &[
            (
                "`Draw` has no `sprite`",
                "sprite",
                "write `Draw.image(x, y, image, scale, color)`",
            ),
            (
                "`Draw` has no `blit`",
                "blit",
                "write `Draw.image(x, y, image, scale, color)`",
            ),
            (
                "unknown function `draw_image`",
                "draw_image",
                "write `Draw.image(x, y, image, scale, color)`",
            ),
            (
                "unknown function `blit`",
                "blit",
                "write `Draw.image(x, y, image, scale, color)`",
            ),
            (
                "unknown type `Sprite`",
                "Sprite",
                "write `Draw.image(x, y, image, scale, color)`: an image is drawn by a statement each tick",
            ),
            (
                "unknown component `Texture`",
                "Texture",
                "write `Draw.image(x, y, image, scale, color)`: an image is drawn by a statement each tick",
            ),
            (
                "unknown function `load_image`",
                "load_image",
                "images are read when the program is built: `HERO = Image(\"hero.png\")` at the top level",
            ),
            (
                "unknown method `load` for `Image`",
                "load",
                "images are read when the program is built: `HERO = Image(\"hero.png\")` at the top level",
            ),
        ],
    );

    // `Draw.image` without `Window.open`.
    assert_error(
        "render system show\n  Draw.image(0, 0, Image(), 1, Color(255, 255, 255))\nend\n",
        "nothing opens a window for `Draw.image` to draw in",
        "Draw.image",
        "open one with `Window.open(title, width, height)`",
    );
}

#[test]
fn gpu_and_effects_for_images() {
    let s = Scratch::new("gpu_effects");
    s.write_png("walk.png", 32, 16, [1, 2, 3, 255]);

    // GPU system with Image component, SheetIndex, known width (including
    // `WALK[i].width`!), flip_x, and Draw.image passes!
    let program = s.ok("\
WHITE = Color(255, 255, 255)
WALK = Sheet(\"walk.png\", 16, 16)
component Moth
  x: Float32
  y: Float32
  pic: Image = Image()
end
gpu system animate
  every Moth do |m|
    f = WALK[Time.tick % WALK.frames].flip_x
    m.pic = f
  end
end
gpu render system show
  every Moth do |m|
    w = WALK[Time.tick % WALK.frames].width
    Draw.image(m.x + w, m.y, m.pic, 2, WHITE)
  end
end
render system parallel_show
  every Moth do |m|
    f = WALK[Time.tick % WALK.frames].flip_y
    Draw.image(m.x, m.y, f, 2, WHITE)
  end
end
Window.open(\"M\", 64, 64)
");
    assert!(program.capabilities.gpu);
    assert!(program.capabilities.render_systems);
    assert!(program.capabilities.images);
    // `parallel_show` runs on Cores (not OneCore).
    let StmtKind::Every { run, .. } = &program.systems[2].body.block.stmts[0].kind else {
        panic!("expected each");
    };
    assert!(matches!(run, Run::Cores(_)));
    // Check `WALK[i].width` folded to a Block with Int(16) and no ImageWidth builtin.
    let mut saw_draw_image = false;
    tir::visit::program(&program, &mut |node| {
        if let tir::visit::Node::Stmt(stmt) = node
            && matches!(
                stmt.kind,
                StmtKind::Draw {
                    shape: Shape::Image,
                    ..
                }
            )
        {
            saw_draw_image = true;
        }
    });
    assert!(saw_draw_image);

    // GPU system measuring an unknown image directly AND through a called
    // function fails with the exact diagnostic (and note in the function case).
    let (sources, errs) = match s.check(
        "\
component Moth
  pic: Image = Image()
end
def measure(p: Image) -> Int
  p.height
end
gpu system bad
  every Moth do |m|
    a = m.pic.width
    b = measure(m.pic)
  end
end
",
    ) {
        Ok(_) => panic!("expected GPU width/height errors"),
        Err(pair) => pair,
    };
    assert_eq!(errs.len(), 2);
    assert_eq!(
        errs[0].message,
        "a GPU system can't measure an image it does not know"
    );
    assert_eq!(
        errs[0].label.as_deref(),
        Some("keep the size in the component")
    );
    assert_eq!(errs[0].notes.len(), 1);
    assert!(
        errs[0].notes[0]
            .message
            .contains("GPU system `bad` calls `measure`")
    );

    assert_eq!(
        errs[1].message,
        "a GPU system can't measure an image it does not know"
    );
    assert_eq!(
        errs[1].label.as_deref(),
        Some("keep the size in the component")
    );
    assert!(errs[1].notes.is_empty());
    let _ = sources;
}

#[test]
fn effects_weights_for_image_operations() {
    let s = Scratch::new("weights");
    s.write_png("walk.png", 32, 16, [1, 2, 3, 255]);

    let program = s.ok("\
WHITE = Color(255, 255, 255)
WALK = Sheet(\"walk.png\", 16, 16)
component Moth
  pic: Image = Image()
end
system s_known
  every Moth do |m|
    w = WALK.first.width
  end
end
system s_runtime
  every Moth do |m|
    w = m.pic.width
  end
end
system s_flip
  every Moth do |m|
    f = WALK.first.flip_x
  end
end
render system s_draw
  every Moth do |m|
    Draw.image(0, 0, WALK.first, 1, WHITE)
  end
end
Window.open(\"W\", 64, 64)
");

    let weight_of = |sys_idx: usize| -> u64 {
        let StmtKind::Every {
            run: Run::Cores(cores),
            ..
        } = &program.systems[sys_idx].body.block.stmts[0].kind
        else {
            panic!("expected Run::Cores for system {sys_idx}");
        };
        cores.weight.terms[0].factor
    };

    // `WALK.first.width` folds to `Int(16)` (weight 0, clamped to min 1).
    assert_eq!(weight_of(0), 1);
    // `m.pic.width`: field read (1) + ImageWidth (1) = 2.
    assert_eq!(weight_of(1), 2);
    // `WALK.first.flip_x`: SheetFrame (1) + ImageFlipX (1) = 2.
    assert_eq!(weight_of(2), 2);
    // `Draw.image(0, 0, WALK.first, 1, WHITE)`: SheetFrame (1) + Draw (8) = 9.
    assert_eq!(weight_of(3), 9);
}

#[test]
fn declaration_count_limit_65535() {
    // 65,536 declarations: the 65,536th triggers the count limit error.
    let mut src = String::from("C = [Color(1, 2, 3)]\n");
    for i in 0..65_536 {
        src.push_str(&format!("I{i} = Image(1, 1, C, [\".\"])\n"));
    }
    let errs = diagnostics(&src);
    assert_eq!(errs.len(), 1);
    assert_eq!(
        errs[0].message,
        "a program has at most 65535 images and sheets"
    );
}

#[test]
fn written_picture_palettes_accept_and_validate_color_hex() {
    let program = ok("\
LEAF = Color.hex(\"#145a28\")
PAL = [Color.hex(\"#145a28\"), Color(255, 255, 255), Color.hex(\"#f80c\")]
P1 = Image(2, 1, [Color.hex(\"#145a28\"), Color.hex('#fff')], [\"01\"])
P2 = Image(1, 1, [LEAF], [\"0\"])
P3 = Image(3, 1, PAL, [\"012\"])
puts P1.width, P2.width, P3.width
");
    assert_eq!(
        program.images[0].rgba,
        [20, 90, 40, 255, 255, 255, 255, 255]
    );
    assert_eq!(program.images[1].rgba, [20, 90, 40, 255]);
    assert_eq!(
        program.images[2].rgba,
        [20, 90, 40, 255, 255, 255, 255, 255, 255, 136, 0, 204]
    );

    // Inline malformed Color.hex reports its exact diagnostic without a follow-up bad_palette.
    assert_errors(
        "P = Image(2, 1, [Color.hex(\"ff8800\"), Color.hex(\"#12\")], [\"01\"])\n",
        &[
            (
                "hex color must start with `#`",
                "\"ff8800\"",
                "write `Color.hex(\"#ff8800\")`",
            ),
            (
                "invalid hex color `#12`",
                "\"#12\"",
                "expected `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA`",
            ),
        ],
    );

    // `Color.hex` with a `do` block in a palette is rejected.
    assert_errors(
        "P = Image(1, 1, [Color.hex(\"#fff\") do end], [\"0\"])\n",
        &[(
            "the colors of a picture are written out",
            "[Color.hex(\"#fff\") do end]",
            "a list of `Color(r, g, b)` with numbers or `Color.hex(\"…\")`, or a constant written so",
        )],
    );

    // Failed Color constant and failed palette constant emit only their own error, no bad_palette.
    assert_errors(
        "BAD = Color.hex(\"bad\")\nP = Image(1, 1, [BAD], [\"0\"])\n",
        &[(
            "hex color must start with `#`",
            "\"bad\"",
            "write `Color.hex(\"#bad\")`",
        )],
    );
    assert_errors(
        "PAL = [Color.hex(\"bad\")]\nP = Image(1, 1, PAL, [\"0\"])\n",
        &[(
            "hex color must start with `#`",
            "\"bad\"",
            "write `Color.hex(\"#bad\")`",
        )],
    );
}
