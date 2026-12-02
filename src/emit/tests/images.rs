//! Emission of `Image` values, declarations, operations and `Draw.image`.

use std::process::Command;

use crate::source::{FileId, Span};
use crate::tir::*;

use super::build::*;
use super::{
    SOURCE, assert_has, assert_lacks, assert_seq, check, emit, expect_output, function_text,
    runtime_is_complete, scratch,
};

fn add_image(p: &mut Program, name: &str, width: u32, height: u32, offset: u32) -> ImageId {
    let id = ImageId(p.images.len());
    p.images.push(ImageDecl {
        name: name.to_string(),
        span: S,
        kind: ImageKind::Image,
        path: None,
        width,
        height,
        cell_width: width,
        cell_height: height,
        columns: 1,
        frames: 1,
        offset,
        rgba: Vec::new(),
    });
    id
}

fn add_sheet(
    p: &mut Program,
    name: &str,
    cell_width: u32,
    cell_height: u32,
    columns: u32,
    rows: u32,
    offset: u32,
) -> ImageId {
    let id = ImageId(p.images.len());
    p.images.push(ImageDecl {
        name: name.to_string(),
        span: S,
        kind: ImageKind::Sheet,
        path: Some("sheet.png".to_string()),
        width: cell_width * columns,
        height: cell_height * rows,
        cell_width,
        cell_height,
        columns,
        frames: columns * rows,
        offset,
        rgba: Vec::new(),
    });
    id
}

fn img_empty() -> Expr {
    ex(ExprKind::ImageEmpty, Type::Image)
}

fn img_decl(id: ImageId) -> Expr {
    ex(ExprKind::ImageDecl(id), Type::Image)
}

fn sheet_frame(image: ImageId, frame: u32) -> Expr {
    ex(ExprKind::SheetFrame { image, frame }, Type::Image)
}

fn sheet_index(image: ImageId, index: Expr) -> Expr {
    ex(
        ExprKind::SheetIndex {
            image,
            index: Box::new(index),
        },
        Type::Image,
    )
}

#[test]
fn program_without_images_emits_no_image_table() {
    let mut p = empty_program();
    p.main = Locals::default().body(blk(vec![puts(vec![text("ok")])]));
    let c = emit(&p);
    assert_lacks(&c, "mn_image_table");
    assert_lacks(&c, "mn_images");
    assert_lacks(&c, "mn_image_count");
    expect_output("images_none", &c, "ok\n");
}

#[test]
fn image_table_and_values() {
    let mut p = empty_program();
    let hero = add_image(&mut p, "HERO", 16, 24, 0);
    let walk = add_sheet(&mut p, "WALK", 16, 16, 4, 2, 384);

    let mut l = Locals::default();
    let empty = l.var("empty", &Type::Image);
    let a = l.var("a", &Type::Image);
    let b = l.var("b", &Type::Image);
    let idx = l.var("idx", &Type::Int);
    let c_img = l.var("c", &Type::Image);
    let neg = l.var("neg", &Type::Image);
    let fx = l.var("fx", &Type::Image);
    let fxy = l.var("fxy", &Type::Image);
    let label = l.var("label", &Type::String);
    let s_only = l.var("s_only", &Type::String);

    p.main = l.body(blk(vec![
        let_(&empty, img_empty()),
        let_(&a, img_decl(hero)),
        let_(&b, sheet_frame(walk, 3)),
        let_(&idx, int(5)),
        let_(&c_img, sheet_index(walk, rd(&idx))),
        let_(&neg, sheet_index(walk, int(-1))),
        let_(&fx, bi(Builtin::ImageFlipX, vec![rd(&a)], Type::Image)),
        let_(&fxy, bi(Builtin::ImageFlipY, vec![rd(&fx)], Type::Image)),
        let_(&label, concat(vec![text("pic="), to_s(rd(&fxy))])),
        let_(&s_only, to_s(rd(&fxy))),
        puts(vec![rd(&empty)]),
        puts(vec![rd(&a)]),
        puts(vec![rd(&b)]),
        puts(vec![rd(&c_img)]),
        puts(vec![rd(&neg)]),
        puts(vec![rd(&fx)]),
        puts(vec![rd(&fxy)]),
        puts(vec![rd(&label)]),
        puts(vec![rd(&s_only)]),
        puts(vec![to_s(bi(
            Builtin::ImageWidth,
            vec![rd(&empty)],
            Type::Int,
        ))]),
        puts(vec![to_s(bi(Builtin::ImageWidth, vec![rd(&a)], Type::Int))]),
        puts(vec![to_s(bi(
            Builtin::ImageHeight,
            vec![rd(&a)],
            Type::Int,
        ))]),
        puts(vec![to_s(bi(
            Builtin::ImageWidth,
            vec![rd(&c_img)],
            Type::Int,
        ))]),
        puts(vec![to_s(bi(
            Builtin::ImageHeight,
            vec![rd(&c_img)],
            Type::Int,
        ))]),
    ]));

    let c = emit(&p);
    assert_seq(
        &c,
        &[
            "static const MnImageDecl mn_image_table[2] = {",
            "{\"HERO\", 16u, 24u, 16u, 24u, 1u, 1u, 0u, false},",
            "{\"WALK\", 64u, 32u, 16u, 16u, 4u, 8u, 384u, true},",
            "};",
        ],
    );
    let main_fn = function_text(&c, "int main(void)");
    assert_seq(
        main_fn,
        &[
            "mn_images = mn_image_table;",
            "mn_image_count = 2;",
            "mn_start(&program);",
        ],
    );
    let run_main = function_text(&c, "static void run_main(void)");
    assert_has(run_main, "MnImage empty_0 = MN_IMAGE_EMPTY;");
    assert_has(run_main, "MnImage a_1 = (MnImage){1u, 0u};");
    assert_has(run_main, "MnImage b_2 = (MnImage){2u, 3u};");
    assert_has(
        run_main,
        "MnImage c_4 = mn_sheet_frame(2u, idx_3, \"WALK\", 8u, (MnLoc){src0, 1});",
    );
    assert_has(run_main, "mn_image_flip_x(a_1)");
    assert_has(run_main, "mn_image_flip_y(fx_6)");
    assert_has(run_main, "mn_image_width(a_1)");
    assert_has(run_main, "mn_image_height(a_1)");
    assert_has(run_main, "mn_out_image(a_1);");
    assert_has(run_main, "mn_sb_image(&sb");
    assert_has(run_main, "mn_to_s_image(fxy_7)");

    expect_output(
        "images_values",
        &c,
        "Image()\nHERO\nWALK[3]\nWALK[5]\nWALK[7]\nHERO.flip_x\nHERO.flip_x.flip_y\npic=HERO.flip_x.flip_y\nHERO.flip_x.flip_y\n0\n16\n24\n16\n16\n",
    );
}

#[test]
fn image_equality_structs_and_lists() {
    let mut p = empty_program();
    let hero = add_image(&mut p, "HERO", 8, 8, 0);
    let walk = add_sheet(&mut p, "WALK", 8, 8, 2, 1, 64);

    let sprite = structure(
        &mut p,
        "Sprite",
        &[("pic", Type::Image), ("name", Type::String)],
    );
    let (_icon, _icon_ty) = component(&mut p, "Icon", &[("pic", Type::Image)]);
    let _art = resource(&mut p, "Art", vec![("pic", Type::Image, img_decl(hero))]);

    let mut l = Locals::default();
    let s1 = l.var("s1", &sprite);
    let s2 = l.var("s2", &sprite);
    let s3 = l.var("s3", &sprite);
    let list_ty = list_of(&Type::Image);
    let xs = l.var("xs", &list_ty);
    let ys = l.var("ys", &list_ty);

    let flipped_twice = bi(
        Builtin::ImageFlipX,
        vec![bi(Builtin::ImageFlipX, vec![img_decl(hero)], Type::Image)],
        Type::Image,
    );
    let flipped_empty = bi(Builtin::ImageFlipY, vec![img_empty()], Type::Image);

    p.main = l.body(blk(vec![
        puts(vec![to_s(bin(BinOp::Eq, img_empty(), flipped_empty))]),
        puts(vec![to_s(bin(BinOp::Eq, img_decl(hero), flipped_twice))]),
        puts(vec![to_s(bin(
            BinOp::Ne,
            img_decl(hero),
            bi(Builtin::ImageFlipX, vec![img_decl(hero)], Type::Image),
        ))]),
        puts(vec![to_s(bin(
            BinOp::Eq,
            sheet_index(walk, int(-1)),
            sheet_frame(walk, 1),
        ))]),
        let_(&s1, make(&sprite, vec![img_decl(hero), text("a")])),
        let_(&s2, make(&sprite, vec![img_decl(hero), text("a")])),
        let_(&s3, make(&sprite, vec![sheet_frame(walk, 0), text("a")])),
        puts(vec![to_s(bin(BinOp::Eq, rd(&s1), rd(&s2)))]),
        puts(vec![to_s(bin(BinOp::Ne, rd(&s1), rd(&s3)))]),
        puts(vec![to_s(rd(&s1))]),
        let_(
            &xs,
            list(
                &Type::Image,
                vec![img_decl(hero), sheet_frame(walk, 1), img_empty()],
            ),
        ),
        let_(
            &ys,
            list(
                &Type::Image,
                vec![img_decl(hero), sheet_index(walk, int(-1)), img_empty()],
            ),
        ),
        puts(vec![to_s(bin(BinOp::Eq, rd(&xs), rd(&ys)))]),
        puts(vec![to_s(bi(
            Builtin::ListInclude,
            vec![rd(&xs), sheet_frame(walk, 1)],
            Type::Bool,
        ))]),
        puts(vec![to_s(bi(
            Builtin::ListInclude,
            vec![rd(&xs), sheet_frame(walk, 0)],
            Type::Bool,
        ))]),
        puts(vec![to_s(rd(&xs))]),
    ]));

    let c = emit(&p);
    assert_has(&c, "mn_image_eq(");
    assert_has(&c, "!mn_image_eq(");
    assert_has(
        &c,
        "static const MnElem Elem_Image = {sizeof(MnImage), NULL, NULL};",
    );
    assert_has(&c, "mn_sb_image(sb, v->pic);");
    assert_has(&c, "mn_json_image(sb, v->pic);");
    assert_has(&c, "mn_image_eq(a->pic, b->pic)");
    assert_has(&c, "mn_image_eq(d[i], v)");

    expect_output(
        "images_eq_struct_list",
        &c,
        "true\ntrue\ntrue\ntrue\ntrue\ntrue\nSprite(pic: HERO, name: \"a\")\ntrue\ntrue\nfalse\n[HERO, WALK[1], Image()]\n",
    );
}

#[test]
fn image_constants_fold() {
    let mut p = empty_program();
    let hero = add_image(&mut p, "HERO", 8, 8, 0);
    let walk = add_sheet(&mut p, "WALK", 8, 8, 4, 1, 64);

    let c_hero = constant(&mut p, "HERO", img_decl(hero));
    let c_step = constant(&mut p, "STEP", sheet_frame(walk, 3));
    let c_fx = constant(
        &mut p,
        "FLIPPED",
        bi(Builtin::ImageFlipX, vec![rd(&c_hero)], Type::Image),
    );
    let c_both = constant(
        &mut p,
        "BOTH",
        bi(Builtin::ImageFlipY, vec![rd(&c_fx)], Type::Image),
    );
    let c_back = constant(
        &mut p,
        "BACK",
        bi(Builtin::ImageFlipX, vec![rd(&c_fx)], Type::Image),
    );
    let c_none = constant(
        &mut p,
        "NONE",
        bi(Builtin::ImageFlipX, vec![img_empty()], Type::Image),
    );

    p.main = Locals::default().body(blk(vec![
        puts(vec![to_s(rd(&c_hero))]),
        puts(vec![to_s(rd(&c_step))]),
        puts(vec![to_s(rd(&c_fx))]),
        puts(vec![to_s(rd(&c_both))]),
        puts(vec![to_s(rd(&c_back))]),
        puts(vec![to_s(rd(&c_none))]),
    ]));

    let c = emit(&p);
    assert_lacks(&c, "static MnImage C_HERO");
    assert_lacks(&c, "static MnImage C_FLIPPED");
    let run_main = function_text(&c, "static void run_main(void)");
    assert_has(run_main, "mn_out_image((MnImage){1u, 0u});");
    assert_has(run_main, "mn_out_image((MnImage){2u, 3u});");
    assert_has(run_main, "mn_out_image((MnImage){65537u, 0u});");
    assert_has(run_main, "mn_out_image((MnImage){196609u, 0u});");
    assert_has(run_main, "mn_out_image((MnImage){0u, 0u});");

    expect_output(
        "images_fold",
        &c,
        "HERO\nWALK[3]\nHERO.flip_x\nHERO.flip_x.flip_y\nHERO\nImage()\n",
    );
}

#[test]
fn sheet_index_out_of_range_panics() {
    let mut p = empty_program();
    let walk = add_sheet(&mut p, "WALK", 8, 8, 4, 2, 0);
    let line2_start = SOURCE.split_inclusive('\n').next().unwrap().len() as u32;
    let mut expr = sheet_index(walk, int(8));
    expr.span = Span::new(FileId(0), line2_start, line2_start + 1);
    p.main = Locals::default().body(blk(vec![es(expr)]));

    let c = emit(&p);
    assert_has(
        &c,
        "(void)mn_sheet_frame(1u, 8, \"WALK\", 8u, (MnLoc){src0, 2});",
    );
    check("images_sheet_oob", &c);

    let Ok(cc) = std::env::var("MIDNIGHT_CC") else {
        return;
    };
    if !runtime_is_complete() {
        return;
    }
    let dir = scratch("images_sheet_oob_run");
    std::fs::write(dir.join("program.c"), &c).expect("write program");
    let exe = dir.join("program");
    let build = Command::new(&cc)
        .args(["-std=c11", "-O2", "-fwrapv", "-Wall", "-Wextra", "-Werror"])
        .arg("-o")
        .arg(&exe)
        .arg(dir.join("program.c"))
        .arg(dir.join("midnight_rt.c"))
        .arg(dir.join("midnight_drive.c"))
        .arg("-lm")
        .output()
        .expect("build");
    assert!(
        build.status.success(),
        "build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let output = Command::new(&exe).output().expect("run");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "test.12am:2: runtime error: index 8 out of range for WALK, which has 8 frames\n"
    );
}

#[test]
fn draw_image_emits_mn_draw_image() {
    let mut p = empty_program();
    let walk = add_sheet(&mut p, "WALK", 16, 16, 4, 1, 0);
    let u8_ty = Type::Compact(Compact::UInt8);
    let color_ty = structure(
        &mut p,
        "Color",
        &[
            ("r", u8_ty.clone()),
            ("g", u8_ty.clone()),
            ("b", u8_ty.clone()),
            ("a", u8_ty),
        ],
    );

    let mut l = Locals::default();
    let frame = l.var("frame", &Type::Int);
    let white = make(&color_ty, vec![int(255), int(255), int(255), int(255)]);
    p.main = l.body(blk(vec![
        let_(&frame, int(2)),
        st(StmtKind::Draw {
            shape: Shape::Image,
            args: vec![
                flt(10.0),
                flt(20.0),
                sheet_index(walk, rd(&frame)),
                flt(2.0),
                white,
            ],
            angle: None,
            z: None,
            end_width: None,
            z_first: false,
            head: S,
        }),
    ]));

    let c = emit(&p);
    let run_main = function_text(&c, "static void run_main(void)");
    assert_seq(
        run_main,
        &[
            "MnImage t0 = mn_sheet_frame(1u, frame_0, \"WALK\", 4u, (MnLoc){src0, 1});",
            "T_Color t1 = (T_Color){.r = 255, .g = 255, .b = 255, .a = 255};",
            "MnColor t2;",
            "memcpy(&t2, &t1, sizeof t2);",
            "mn_draw_image((float)(10.0), (float)(20.0), t0, (float)(2.0), t2);",
        ],
    );
    check("images_draw", &c);
}
