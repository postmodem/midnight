//! Pure 32-bit integer (`u32` / `i32`) fixed-point trigonometry for GPU
//! systems (`docs/trig.md`). Zero floating-point arithmetic, zero 64-bit
//! types, zero lookup arrays and zero `mn_z` barriers; emitted identically
//! into both C and WGSL.

use super::ir::{
    BinOp, Expr, Func, MathFn, Param, Stmt, Ty, assign, binary, bits, call, cast, if_, let_, ret,
    select, var,
};

pub const SIN: &str = "g32_sin";
pub const COS: &str = "g32_cos";
pub const TAN: &str = "g32_tan";
pub const ATAN2: &str = "g32_atan2";
pub const TRIG_FNS: [&str; 4] = [SIN, COS, TAN, ATAN2];

const MUL32_HI: &str = "g32_mul32_hi";
const PACK_F32: &str = "g32_pack_f32";
const EVAL_S: &str = "g32_eval_s";
const EVAL_C: &str = "g32_eval_c";
const EVAL_ATAN_P: &str = "g32_eval_atan_p";
const PACK_TS: &str = "g32_pack_ts";
const PACK_C: &str = "g32_pack_c";

const SIGN_BIT: u32 = 0x8000_0000;
const ABS_MASK: u32 = 0x7fff_ffff;
const INF_BITS: u32 = 0x7f80_0000;
const NAN_BITS: u32 = 0x7fc0_0000;
const ONE_BITS: u32 = 0x3f80_0000;
const NORMAL_MIN: u32 = 0x0080_0000;
const TINY_THRESH: u32 = 0x3980_0000;

fn func(name: &str, params: &[(&str, Ty)], ret: Ty, body: Vec<Stmt>) -> Func {
    Func {
        name: name.to_string(),
        params: params
            .iter()
            .map(|(name, ty)| Param {
                name: name.to_string(),
                ty: *ty,
                unused: false,
            })
            .collect(),
        ret,
        body,
        strict: false,
    }
}

fn u(name: &str) -> Expr {
    var(name)
}

fn uint(v: u32) -> Expr {
    Expr::U32(v)
}

fn int(v: i32) -> Expr {
    Expr::I32(v)
}

fn hex(v: u32) -> Expr {
    Expr::Hex(v)
}

fn add(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Add, a, b)
}

fn sub(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Sub, a, b)
}

fn mul(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Mul, a, b)
}

fn div(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Div, a, b)
}

fn band(a: Expr, b: Expr) -> Expr {
    binary(BinOp::BitAnd, a, b)
}

fn bor(a: Expr, b: Expr) -> Expr {
    binary(BinOp::BitOr, a, b)
}

fn bxor(a: Expr, b: Expr) -> Expr {
    binary(BinOp::BitXor, a, b)
}

fn shl(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Shl, a, b)
}

fn shr(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Shr, a, b)
}

fn eq(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Eq, a, b)
}

fn ne(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Ne, a, b)
}

fn lt(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Lt, a, b)
}

fn le(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Le, a, b)
}

fn gt(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Gt, a, b)
}

fn ge(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Ge, a, b)
}

fn land(a: Expr, b: Expr) -> Expr {
    binary(BinOp::And, a, b)
}

fn lor(a: Expr, b: Expr) -> Expr {
    binary(BinOp::Or, a, b)
}

fn clz(x: Expr) -> Expr {
    Expr::Math(MathFn::Clz, vec![x])
}

fn as_i32(x: Expr) -> Expr {
    cast(Ty::I32, x)
}

fn as_u32(x: Expr) -> Expr {
    cast(Ty::U32, x)
}

fn flag(cond: Expr) -> Expr {
    select(cond, uint(1), uint(0))
}

fn if_else(cond: Expr, then: Vec<Stmt>, else_: Vec<Stmt>) -> Stmt {
    Stmt::If(cond, then, else_)
}

fn let_zero(name: &str, ty: Ty) -> Stmt {
    Stmt::Let {
        name: name.to_string(),
        ty,
        init: None,
        unused: false,
    }
}

/// Full 32x32 -> 64-bit unsigned product. Declares `{out}_lo` and `{out}_hi`.
fn mul32x32(out: &str, a: Expr, b: Expr) -> Vec<Stmt> {
    let n = |p: &str| format!("{out}_{p}");
    vec![
        let_(&n("a0"), Ty::U32, band(a.clone(), hex(0xffff))),
        let_(&n("a1"), Ty::U32, shr(a, uint(16))),
        let_(&n("b0"), Ty::U32, band(b.clone(), hex(0xffff))),
        let_(&n("b1"), Ty::U32, shr(b, uint(16))),
        let_(&n("p00"), Ty::U32, mul(u(&n("a0")), u(&n("b0")))),
        let_(&n("p01"), Ty::U32, mul(u(&n("a0")), u(&n("b1")))),
        let_(&n("p10"), Ty::U32, mul(u(&n("a1")), u(&n("b0")))),
        let_(&n("p11"), Ty::U32, mul(u(&n("a1")), u(&n("b1")))),
        let_(
            &n("mid"),
            Ty::U32,
            add(
                add(shr(u(&n("p00")), uint(16)), band(u(&n("p01")), hex(0xffff))),
                band(u(&n("p10")), hex(0xffff)),
            ),
        ),
        let_(
            &n("lo"),
            Ty::U32,
            bor(band(u(&n("p00")), hex(0xffff)), shl(u(&n("mid")), uint(16))),
        ),
        let_(
            &n("hi"),
            Ty::U32,
            add(
                add(
                    add(u(&n("p11")), shr(u(&n("p01")), uint(16))),
                    shr(u(&n("p10")), uint(16)),
                ),
                shr(u(&n("mid")), uint(16)),
            ),
        ),
    ]
}

/// Exact 64-by-32 unsigned division `(n_hi:n_lo) / b`, given `b >= 0x7fffffff`
/// and `n_hi < b`. Declares `{out}_hi` (quotient) and, when `keep_rem`,
/// `{out}_lo` (remainder).
fn div64_32_norm(out: &str, n_hi: Expr, n_lo: Expr, b: Expr, keep_rem: bool) -> Vec<Stmt> {
    let n = |p: &str| format!("{out}_{p}");
    let mut s = vec![
        let_(&n("nh"), Ty::U32, n_hi),
        let_(&n("nl"), Ty::U32, n_lo),
        let_(&n("b"), Ty::U32, b),
        let_(&n("bh"), Ty::U32, shr(u(&n("b")), uint(16))),
        let_(
            &n("q1"),
            Ty::U32,
            select(
                eq(u(&n("bh")), hex(0xffff)),
                shr(u(&n("nh")), uint(16)),
                div(u(&n("nh")), add(u(&n("bh")), uint(1))),
            ),
        ),
    ];
    s.extend(mul32x32(&n("p1"), u(&n("q1")), u(&n("b"))));
    s.extend([
        let_(
            &n("s1h"),
            Ty::U32,
            bor(shl(u(&n("p1_hi")), uint(16)), shr(u(&n("p1_lo")), uint(16))),
        ),
        let_(&n("s1l"), Ty::U32, shl(u(&n("p1_lo")), uint(16))),
        let_(&n("bw1"), Ty::U32, flag(lt(u(&n("nl")), u(&n("s1l"))))),
        let_(&n("rl"), Ty::U32, sub(u(&n("nl")), u(&n("s1l")))),
        let_(
            &n("rh"),
            Ty::U32,
            sub(sub(u(&n("nh")), u(&n("s1h"))), u(&n("bw1"))),
        ),
        let_(&n("b16h"), Ty::U32, shr(u(&n("b")), uint(16))),
        let_(&n("b16l"), Ty::U32, shl(u(&n("b")), uint(16))),
        Stmt::For {
            var: n("k1"),
            ty: Ty::U32,
            from: uint(0),
            op: BinOp::Lt,
            to: uint(3),
            down: false,
            guard: None,
            body: vec![if_(
                lor(
                    gt(u(&n("rh")), u(&n("b16h"))),
                    land(
                        eq(u(&n("rh")), u(&n("b16h"))),
                        ge(u(&n("rl")), u(&n("b16l"))),
                    ),
                ),
                vec![
                    let_(&n("bw"), Ty::U32, flag(lt(u(&n("rl")), u(&n("b16l"))))),
                    assign(u(&n("rl")), sub(u(&n("rl")), u(&n("b16l")))),
                    assign(
                        u(&n("rh")),
                        sub(sub(u(&n("rh")), u(&n("b16h"))), u(&n("bw"))),
                    ),
                    assign(u(&n("q1")), add(u(&n("q1")), uint(1))),
                ],
            )],
        },
        let_(
            &n("rtop"),
            Ty::U32,
            bor(shl(u(&n("rh")), uint(16)), shr(u(&n("rl")), uint(16))),
        ),
        let_(
            &n("q0"),
            Ty::U32,
            select(
                eq(u(&n("bh")), hex(0xffff)),
                shr(u(&n("rtop")), uint(16)),
                div(u(&n("rtop")), add(u(&n("bh")), uint(1))),
            ),
        ),
    ]);
    s.extend(mul32x32(&n("p0"), u(&n("q0")), u(&n("b"))));
    s.extend([
        let_(&n("bw0"), Ty::U32, flag(lt(u(&n("rl")), u(&n("p0_lo"))))),
        assign(u(&n("rl")), sub(u(&n("rl")), u(&n("p0_lo")))),
        assign(
            u(&n("rh")),
            sub(sub(u(&n("rh")), u(&n("p0_hi"))), u(&n("bw0"))),
        ),
        Stmt::For {
            var: n("k0"),
            ty: Ty::U32,
            from: uint(0),
            op: BinOp::Lt,
            to: uint(3),
            down: false,
            guard: None,
            body: vec![if_(
                lor(gt(u(&n("rh")), uint(0)), ge(u(&n("rl")), u(&n("b")))),
                vec![
                    let_(&n("bw"), Ty::U32, flag(lt(u(&n("rl")), u(&n("b"))))),
                    assign(u(&n("rl")), sub(u(&n("rl")), u(&n("b")))),
                    assign(u(&n("rh")), sub(u(&n("rh")), u(&n("bw")))),
                    assign(u(&n("q0")), add(u(&n("q0")), uint(1))),
                ],
            )],
        },
        let_(
            &n("hi"),
            Ty::U32,
            add(shl(u(&n("q1")), uint(16)), u(&n("q0"))),
        ),
    ]);
    if keep_rem {
        s.push(let_(&n("lo"), Ty::U32, u(&n("rl"))));
    }
    s
}

/// Normalized quotient of two `[2^31, 2^32-1]` significands.
/// Declares `{out}_sig`, `{out}_rem` (`U32`) and `{out}_adj` (`I32`).
fn div_norm_q32(out: &str, a: Expr, b: Expr) -> Vec<Stmt> {
    let n = |p: &str| format!("{out}_{p}");
    let mut then_branch = div64_32_norm(
        &n("da"),
        shr(u(&n("a")), uint(1)),
        shl(u(&n("a")), uint(31)),
        u(&n("b")),
        true,
    );
    then_branch.extend([
        assign(u(&n("sig")), u(&n("da_hi"))),
        assign(u(&n("rem")), u(&n("da_lo"))),
        assign(u(&n("adj")), int(0)),
    ]);
    let mut else_branch = div64_32_norm(&n("db"), u(&n("a")), uint(0), u(&n("b")), true);
    else_branch.extend([
        assign(u(&n("sig")), u(&n("db_hi"))),
        assign(u(&n("rem")), u(&n("db_lo"))),
        assign(u(&n("adj")), int(-1)),
    ]);
    vec![
        let_(&n("a"), Ty::U32, a),
        let_(&n("b"), Ty::U32, b),
        let_zero(&n("sig"), Ty::U32),
        let_zero(&n("rem"), Ty::U32),
        let_zero(&n("adj"), Ty::I32),
        if_else(ge(u(&n("a")), u(&n("b"))), then_branch, else_branch),
    ]
}

/// Payne-Hanek quarter-turn reduction for finite `ax >= 2^-12`.
/// Declares `q`, `t_neg`, `t_hi`, `t_sig` (`U32`) and `t_exp` (`I32`).
fn reduce_pio2(ax: Expr) -> Vec<Stmt> {
    let w0 = hex(0xa2f9_836e);
    let w1 = hex(0x4e44_1529);
    let w2 = hex(0xfc27_57d1);
    let w3 = hex(0xf534_ddc0);
    let w4 = hex(0xdb62_9599);
    let w5 = hex(0x3c43_9041);
    let w6 = hex(0xfe51_63ab);
    let pick4 = |a: Expr, b: Expr, c: Expr, d: Expr| {
        select(
            eq(u("wi"), uint(0)),
            a,
            select(eq(u("wi"), uint(1)), b, select(eq(u("wi"), uint(2)), c, d)),
        )
    };
    let mut s = vec![
        let_(
            "e",
            Ty::I32,
            sub(as_i32(shr(ax.clone(), uint(23))), int(127)),
        ),
        let_(
            "m",
            Ty::U32,
            bor(band(ax, hex(0x007f_ffff)), hex(NORMAL_MIN)),
        ),
        let_(
            "B",
            Ty::U32,
            select(gt(u("e"), int(25)), as_u32(sub(u("e"), int(25))), uint(0)),
        ),
        let_("wi", Ty::U32, shr(u("B"), uint(5))),
        let_("bi", Ty::U32, band(u("B"), uint(31))),
        let_(
            "rw0",
            Ty::U32,
            pick4(w0, w1.clone(), w2.clone(), w3.clone()),
        ),
        let_(
            "rw1",
            Ty::U32,
            pick4(w1, w2.clone(), w3.clone(), w4.clone()),
        ),
        let_(
            "rw2",
            Ty::U32,
            pick4(w2, w3.clone(), w4.clone(), w5.clone()),
        ),
        let_("rw3", Ty::U32, pick4(w3, w4, w5, w6)),
        let_zero("c0", Ty::U32),
        let_zero("c1", Ty::U32),
        let_zero("c2", Ty::U32),
        if_else(
            eq(u("bi"), uint(0)),
            vec![
                assign(u("c0"), u("rw0")),
                assign(u("c1"), u("rw1")),
                assign(u("c2"), u("rw2")),
            ],
            vec![
                let_("rbi", Ty::U32, sub(uint(32), u("bi"))),
                assign(
                    u("c0"),
                    bor(shl(u("rw0"), u("bi")), shr(u("rw1"), u("rbi"))),
                ),
                assign(
                    u("c1"),
                    bor(shl(u("rw1"), u("bi")), shr(u("rw2"), u("rbi"))),
                ),
                assign(
                    u("c2"),
                    bor(shl(u("rw2"), u("bi")), shr(u("rw3"), u("rbi"))),
                ),
            ],
        ),
    ];
    s.extend(mul32x32("pr2", u("m"), u("c2")));
    s.extend(mul32x32("pr1", u("m"), u("c1")));
    s.extend(mul32x32("pr0", u("m"), u("c0")));
    s.extend([
        let_("p0", Ty::U32, u("pr2_lo")),
        let_("p1", Ty::U32, add(u("pr1_lo"), u("pr2_hi"))),
        let_("cy1", Ty::U32, flag(lt(u("p1"), u("pr1_lo")))),
        let_("tsum", Ty::U32, add(u("pr0_lo"), u("pr1_hi"))),
        let_("cy2a", Ty::U32, flag(lt(u("tsum"), u("pr0_lo")))),
        let_("p2", Ty::U32, add(u("tsum"), u("cy1"))),
        let_("cy2b", Ty::U32, flag(lt(u("p2"), u("tsum")))),
        let_("p3", Ty::U32, add(add(u("pr0_hi"), u("cy2a")), u("cy2b"))),
        let_(
            "v2",
            Ty::U32,
            bor(shl(u("p3"), uint(2)), shr(u("p2"), uint(30))),
        ),
        let_(
            "v1",
            Ty::U32,
            bor(shl(u("p2"), uint(2)), shr(u("p1"), uint(30))),
        ),
        let_(
            "v0",
            Ty::U32,
            bor(shl(u("p1"), uint(2)), shr(u("p0"), uint(30))),
        ),
        let_zero("q", Ty::U32),
        let_zero("f_hi", Ty::U32),
        let_zero("f_lo", Ty::U32),
        if_else(
            ge(u("e"), int(25)),
            vec![
                assign(u("q"), band(u("v2"), uint(3))),
                assign(u("f_hi"), u("v1")),
                assign(u("f_lo"), u("v0")),
            ],
            vec![
                let_("s", Ty::U32, as_u32(sub(int(25), u("e")))),
                if_else(
                    lt(u("s"), uint(32)),
                    vec![
                        let_("rs", Ty::U32, sub(uint(32), u("s"))),
                        assign(u("q"), band(shr(u("v2"), u("s")), uint(3))),
                        assign(u("f_hi"), bor(shl(u("v2"), u("rs")), shr(u("v1"), u("s")))),
                        assign(u("f_lo"), bor(shl(u("v1"), u("rs")), shr(u("v0"), u("s")))),
                    ],
                    vec![
                        let_("s2", Ty::U32, sub(u("s"), uint(32))),
                        assign(u("q"), uint(0)),
                        if_else(
                            eq(u("s2"), uint(0)),
                            vec![assign(u("f_hi"), u("v2")), assign(u("f_lo"), u("v1"))],
                            vec![
                                let_("rs2", Ty::U32, sub(uint(32), u("s2"))),
                                assign(u("f_hi"), shr(u("v2"), u("s2"))),
                                assign(
                                    u("f_lo"),
                                    bor(shl(u("v2"), u("rs2")), shr(u("v1"), u("s2"))),
                                ),
                            ],
                        ),
                    ],
                ),
            ],
        ),
        let_("t_neg", Ty::U32, uint(0)),
        let_("hi", Ty::U32, u("f_hi")),
        let_("lo", Ty::U32, u("f_lo")),
        if_(
            ge(u("f_hi"), hex(SIGN_BIT)),
            vec![
                assign(u("q"), band(add(u("q"), uint(1)), uint(3))),
                assign(u("t_neg"), uint(1)),
                assign(u("lo"), sub(uint(0), u("f_lo"))),
                assign(
                    u("hi"),
                    sub(sub(uint(0), u("f_hi")), flag(ne(u("f_lo"), uint(0)))),
                ),
            ],
        ),
        let_("t_hi", Ty::U32, add(u("hi"), shr(u("lo"), uint(31)))),
        let_zero("t_sig", Ty::U32),
        let_zero("t_exp", Ty::I32),
        if_else(
            ne(u("hi"), uint(0)),
            vec![
                let_("lz", Ty::U32, clz(u("hi"))),
                if_else(
                    eq(u("lz"), uint(0)),
                    vec![assign(u("t_sig"), u("hi"))],
                    vec![assign(
                        u("t_sig"),
                        bor(shl(u("hi"), u("lz")), shr(u("lo"), sub(uint(32), u("lz")))),
                    )],
                ),
                assign(u("t_exp"), sub(sub(int(0), as_i32(u("lz"))), int(1))),
            ],
            vec![if_else(
                ne(u("lo"), uint(0)),
                vec![
                    let_("lz2", Ty::U32, clz(u("lo"))),
                    assign(u("t_sig"), shl(u("lo"), u("lz2"))),
                    assign(u("t_exp"), sub(sub(int(0), as_i32(u("lz2"))), int(33))),
                ],
                vec![assign(u("t_sig"), uint(0)), assign(u("t_exp"), int(-127))],
            )],
        ),
    ]);
    s
}

/// Defines a pure-`u32` trig helper, or `None`.
pub fn define(name: &str) -> Option<Func> {
    Some(match name {
        MUL32_HI => {
            let mut body = mul32x32("p", u("a"), u("b"));
            body.push(ret(add(u("p_hi"), shr(u("p_lo"), uint(31)))));
            func(name, &[("a", Ty::U32), ("b", Ty::U32)], Ty::U32, body)
        }
        PACK_F32 => func(
            name,
            &[
                ("sign", Ty::U32),
                ("exp", Ty::I32),
                ("sig", Ty::U32),
                ("sticky", Ty::U32),
            ],
            Ty::U32,
            vec![
                let_("e", Ty::I32, u("exp")),
                let_("mant", Ty::U32, shr(u("sig"), uint(8))),
                let_("rem", Ty::U32, band(u("sig"), hex(0xff))),
                if_(
                    lor(
                        gt(u("rem"), hex(0x80)),
                        land(
                            eq(u("rem"), hex(0x80)),
                            lor(
                                ne(u("sticky"), uint(0)),
                                ne(band(u("mant"), uint(1)), uint(0)),
                            ),
                        ),
                    ),
                    vec![
                        assign(u("mant"), add(u("mant"), uint(1))),
                        if_(
                            eq(u("mant"), hex(0x0100_0000)),
                            vec![
                                assign(u("mant"), hex(NORMAL_MIN)),
                                assign(u("e"), add(u("e"), int(1))),
                            ],
                        ),
                    ],
                ),
                let_("bexp", Ty::I32, add(u("e"), int(127))),
                if_(
                    ge(u("bexp"), int(255)),
                    vec![ret(bor(u("sign"), hex(INF_BITS)))],
                ),
                if_(le(u("bexp"), int(0)), vec![ret(u("sign"))]),
                ret(bor(
                    bor(u("sign"), shl(as_u32(u("bexp")), uint(23))),
                    band(u("mant"), hex(0x007f_ffff)),
                )),
            ],
        ),
        EVAL_S => {
            let step = |c: u32| assign(u("p"), sub(hex(c), call(MUL32_HI, vec![u("p"), u("u")])));
            func(
                name,
                &[("u", Ty::U32)],
                Ty::U32,
                vec![
                    let_("p", Ty::U32, hex(0x0005_2f21)),
                    step(0x0099_654f),
                    step(0x0a33_5dd6),
                    step(0x52ae_f396),
                    step(0xc90f_daa2),
                    ret(u("p")),
                ],
            )
        }
        EVAL_C => {
            let step = |c: u32| assign(u("p"), sub(hex(c), call(MUL32_HI, vec![u("p"), u("u")])));
            func(
                name,
                &[("u", Ty::U32)],
                Ty::U32,
                vec![
                    let_("p", Ty::U32, hex(0x0000_d077)),
                    step(0x001e_1e7d),
                    step(0x02ab_a774),
                    step(0x2078_3e0f),
                    step(0x9de9_e64e),
                    step(0x8000_0000),
                    ret(u("p")),
                ],
            )
        }
        EVAL_ATAN_P => {
            let step = |c: u32| assign(u("p"), sub(hex(c), call(MUL32_HI, vec![u("p"), u("u")])));
            func(
                name,
                &[("u", Ty::U32)],
                Ty::U32,
                vec![
                    let_("p", Ty::U32, hex(0x09bd_c0b8)),
                    step(0x0e13_24f1),
                    step(0x1247_c321),
                    step(0x1999_93b5),
                    step(0x2aaa_aaa1),
                    step(0x8000_0000),
                    ret(u("p")),
                ],
            )
        }
        PACK_TS => {
            let mut body = vec![if_(eq(u("t_sig"), uint(0)), vec![ret(u("sign"))])];
            body.extend(mul32x32("prod", u("t_sig"), u("s_q31")));
            body.extend([
                let_zero("sig", Ty::U32),
                let_zero("sticky", Ty::U32),
                let_zero("exp", Ty::I32),
                if_else(
                    ge(u("prod_hi"), hex(SIGN_BIT)),
                    vec![
                        assign(u("sig"), u("prod_hi")),
                        assign(u("sticky"), u("prod_lo")),
                        assign(u("exp"), add(u("t_exp"), int(1))),
                    ],
                    vec![
                        assign(
                            u("sig"),
                            bor(shl(u("prod_hi"), uint(1)), shr(u("prod_lo"), uint(31))),
                        ),
                        assign(u("sticky"), shl(u("prod_lo"), uint(1))),
                        assign(u("exp"), u("t_exp")),
                    ],
                ),
                ret(call(
                    PACK_F32,
                    vec![u("sign"), u("exp"), u("sig"), u("sticky")],
                )),
            ]);
            func(
                name,
                &[
                    ("sign", Ty::U32),
                    ("t_sig", Ty::U32),
                    ("t_exp", Ty::I32),
                    ("s_q31", Ty::U32),
                ],
                Ty::U32,
                body,
            )
        }
        PACK_C => func(
            name,
            &[("sign", Ty::U32), ("c_q31", Ty::U32)],
            Ty::U32,
            vec![
                if_(
                    ge(u("c_q31"), hex(SIGN_BIT)),
                    vec![ret(bor(u("sign"), hex(ONE_BITS)))],
                ),
                ret(call(
                    PACK_F32,
                    vec![u("sign"), int(-1), shl(u("c_q31"), uint(1)), uint(0)],
                )),
            ],
        ),
        SIN => {
            let mut body = vec![
                let_("xb", Ty::U32, bits(Ty::U32, u("x"))),
                let_("sign", Ty::U32, band(u("xb"), hex(SIGN_BIT))),
                let_("ax", Ty::U32, band(u("xb"), hex(ABS_MASK))),
                if_(
                    ge(u("ax"), hex(INF_BITS)),
                    vec![ret(bits(Ty::F32, hex(NAN_BITS)))],
                ),
                if_(
                    lt(u("ax"), hex(TINY_THRESH)),
                    vec![
                        if_(
                            lt(u("ax"), hex(NORMAL_MIN)),
                            vec![ret(bits(Ty::F32, u("sign")))],
                        ),
                        ret(bits(Ty::F32, u("xb"))),
                    ],
                ),
            ];
            body.extend(reduce_pio2(u("ax")));
            body.extend([
                let_("u", Ty::U32, call(MUL32_HI, vec![u("t_hi"), u("t_hi")])),
                if_(
                    eq(band(u("q"), uint(1)), uint(0)),
                    vec![
                        let_(
                            "s_sign",
                            Ty::U32,
                            bxor(
                                u("sign"),
                                shl(bxor(shr(u("q"), uint(1)), u("t_neg")), uint(31)),
                            ),
                        ),
                        ret(bits(
                            Ty::F32,
                            call(
                                PACK_TS,
                                vec![
                                    u("s_sign"),
                                    u("t_sig"),
                                    u("t_exp"),
                                    call(EVAL_S, vec![u("u")]),
                                ],
                            ),
                        )),
                    ],
                ),
                let_(
                    "s_sign",
                    Ty::U32,
                    bxor(u("sign"), shl(shr(u("q"), uint(1)), uint(31))),
                ),
                ret(bits(
                    Ty::F32,
                    call(PACK_C, vec![u("s_sign"), call(EVAL_C, vec![u("u")])]),
                )),
            ]);
            func(name, &[("x", Ty::F32)], Ty::F32, body)
        }
        COS => {
            let mut body = vec![
                let_("xb", Ty::U32, bits(Ty::U32, u("x"))),
                let_("ax", Ty::U32, band(u("xb"), hex(ABS_MASK))),
                if_(
                    ge(u("ax"), hex(INF_BITS)),
                    vec![ret(bits(Ty::F32, hex(NAN_BITS)))],
                ),
                if_(
                    lt(u("ax"), hex(TINY_THRESH)),
                    vec![ret(bits(Ty::F32, hex(ONE_BITS)))],
                ),
            ];
            body.extend(reduce_pio2(u("ax")));
            body.extend([
                let_("u", Ty::U32, call(MUL32_HI, vec![u("t_hi"), u("t_hi")])),
                let_("qc", Ty::U32, band(add(u("q"), uint(1)), uint(3))),
                if_(
                    eq(band(u("qc"), uint(1)), uint(0)),
                    vec![
                        let_(
                            "c_sign",
                            Ty::U32,
                            shl(bxor(shr(u("qc"), uint(1)), u("t_neg")), uint(31)),
                        ),
                        ret(bits(
                            Ty::F32,
                            call(
                                PACK_TS,
                                vec![
                                    u("c_sign"),
                                    u("t_sig"),
                                    u("t_exp"),
                                    call(EVAL_S, vec![u("u")]),
                                ],
                            ),
                        )),
                    ],
                ),
                let_("c_sign", Ty::U32, shl(shr(u("qc"), uint(1)), uint(31))),
                ret(bits(
                    Ty::F32,
                    call(PACK_C, vec![u("c_sign"), call(EVAL_C, vec![u("u")])]),
                )),
            ]);
            func(name, &[("x", Ty::F32)], Ty::F32, body)
        }
        TAN => {
            let mut body = vec![
                let_("xb", Ty::U32, bits(Ty::U32, u("x"))),
                let_("sign", Ty::U32, band(u("xb"), hex(SIGN_BIT))),
                let_("ax", Ty::U32, band(u("xb"), hex(ABS_MASK))),
                if_(
                    ge(u("ax"), hex(INF_BITS)),
                    vec![ret(bits(Ty::F32, hex(NAN_BITS)))],
                ),
                if_(
                    lt(u("ax"), hex(TINY_THRESH)),
                    vec![
                        if_(
                            lt(u("ax"), hex(NORMAL_MIN)),
                            vec![ret(bits(Ty::F32, u("sign")))],
                        ),
                        ret(bits(Ty::F32, u("xb"))),
                    ],
                ),
            ];
            body.extend(reduce_pio2(u("ax")));
            body.extend([
                let_("u", Ty::U32, call(MUL32_HI, vec![u("t_hi"), u("t_hi")])),
                let_("s_q31", Ty::U32, call(EVAL_S, vec![u("u")])),
                let_("c_q31", Ty::U32, call(EVAL_C, vec![u("u")])),
            ]);
            body.extend(mul32x32("prod", u("t_sig"), u("s_q31")));
            body.extend([
                let_zero("s_sig", Ty::U32),
                let_zero("s_exp", Ty::I32),
                if_else(
                    ge(u("prod_hi"), hex(SIGN_BIT)),
                    vec![
                        assign(u("s_sig"), u("prod_hi")),
                        assign(u("s_exp"), add(u("t_exp"), int(1))),
                    ],
                    vec![
                        assign(
                            u("s_sig"),
                            bor(shl(u("prod_hi"), uint(1)), shr(u("prod_lo"), uint(31))),
                        ),
                        assign(u("s_exp"), u("t_exp")),
                    ],
                ),
                let_zero("c_sig", Ty::U32),
                let_zero("c_exp", Ty::I32),
                if_else(
                    ge(u("c_q31"), hex(SIGN_BIT)),
                    vec![
                        assign(u("c_sig"), hex(SIGN_BIT)),
                        assign(u("c_exp"), int(0)),
                    ],
                    vec![
                        assign(u("c_sig"), shl(u("c_q31"), uint(1))),
                        assign(u("c_exp"), int(-1)),
                    ],
                ),
                let_(
                    "t_sign",
                    Ty::U32,
                    bxor(
                        u("sign"),
                        shl(bxor(u("t_neg"), band(u("q"), uint(1))), uint(31)),
                    ),
                ),
            ]);
            let mut even_branch = div_norm_q32("de", u("s_sig"), u("c_sig"));
            even_branch.push(ret(bits(
                Ty::F32,
                call(
                    PACK_F32,
                    vec![
                        u("t_sign"),
                        add(sub(u("s_exp"), u("c_exp")), u("de_adj")),
                        u("de_sig"),
                        u("de_rem"),
                    ],
                ),
            )));
            body.push(if_(eq(band(u("q"), uint(1)), uint(0)), even_branch));
            body.extend(div_norm_q32("do", u("c_sig"), u("s_sig")));
            body.push(ret(bits(
                Ty::F32,
                call(
                    PACK_F32,
                    vec![
                        u("t_sign"),
                        add(sub(u("c_exp"), u("s_exp")), u("do_adj")),
                        u("do_sig"),
                        u("do_rem"),
                    ],
                ),
            )));
            func(name, &[("x", Ty::F32)], Ty::F32, body)
        }
        ATAN2 => {
            const PI_F32: u32 = 0x4049_0fdb;
            const PI_2_F32: u32 = 0x3fc9_0fdb;
            const PI_4_F32: u32 = 0x3f49_0fdb;
            const TPI_4_F32: u32 = 0x4016_cbe4;
            const TAN_PI_12_Q32: u32 = 0x4498_517a;
            const SQRT3_Q31: u32 = 0xddb3_d743;
            const SQRT3_Q30: u32 = 0x6ed9_eba1;
            const PI_6_Q31: u32 = 0x4305_48e1;
            const PI_2_Q30: u32 = 0x6487_ed51;
            const PI_Q30: u32 = 0xc90f_daa2;

            let mut body = vec![
                let_("yb", Ty::U32, bits(Ty::U32, u("y"))),
                let_("xb", Ty::U32, bits(Ty::U32, u("x"))),
                let_("sy", Ty::U32, band(u("yb"), hex(SIGN_BIT))),
                let_("ay", Ty::U32, band(u("yb"), hex(ABS_MASK))),
                let_("sx", Ty::U32, band(u("xb"), hex(SIGN_BIT))),
                let_("ax", Ty::U32, band(u("xb"), hex(ABS_MASK))),
                if_(
                    lor(gt(u("ay"), hex(INF_BITS)), gt(u("ax"), hex(INF_BITS))),
                    vec![ret(bits(Ty::F32, hex(NAN_BITS)))],
                ),
                if_(lt(u("ay"), hex(NORMAL_MIN)), vec![assign(u("ay"), uint(0))]),
                if_(lt(u("ax"), hex(NORMAL_MIN)), vec![assign(u("ax"), uint(0))]),
                if_(
                    eq(u("ay"), uint(0)),
                    vec![ret(bits(
                        Ty::F32,
                        select(ne(u("sx"), uint(0)), bor(u("sy"), hex(PI_F32)), u("sy")),
                    ))],
                ),
                if_(
                    eq(u("ax"), uint(0)),
                    vec![ret(bits(Ty::F32, bor(u("sy"), hex(PI_2_F32))))],
                ),
                if_(
                    eq(u("ay"), hex(INF_BITS)),
                    vec![
                        if_(
                            eq(u("ax"), hex(INF_BITS)),
                            vec![ret(bits(
                                Ty::F32,
                                bor(
                                    u("sy"),
                                    select(ne(u("sx"), uint(0)), hex(TPI_4_F32), hex(PI_4_F32)),
                                ),
                            ))],
                        ),
                        ret(bits(Ty::F32, bor(u("sy"), hex(PI_2_F32)))),
                    ],
                ),
                if_(
                    eq(u("ax"), hex(INF_BITS)),
                    vec![ret(bits(
                        Ty::F32,
                        select(ne(u("sx"), uint(0)), bor(u("sy"), hex(PI_F32)), u("sy")),
                    ))],
                ),
                if_(
                    eq(u("ay"), u("ax")),
                    vec![ret(bits(
                        Ty::F32,
                        bor(
                            u("sy"),
                            select(ne(u("sx"), uint(0)), hex(TPI_4_F32), hex(PI_4_F32)),
                        ),
                    ))],
                ),
                let_("ey", Ty::I32, sub(as_i32(shr(u("ay"), uint(23))), int(127))),
                let_(
                    "y_sig",
                    Ty::U32,
                    shl(
                        bor(band(u("ay"), hex(0x007f_ffff)), hex(NORMAL_MIN)),
                        uint(8),
                    ),
                ),
                let_("ex", Ty::I32, sub(as_i32(shr(u("ax"), uint(23))), int(127))),
                let_(
                    "x_sig",
                    Ty::U32,
                    shl(
                        bor(band(u("ax"), hex(0x007f_ffff)), hex(NORMAL_MIN)),
                        uint(8),
                    ),
                ),
                let_("swap", Ty::U32, flag(gt(u("ay"), u("ax")))),
                let_(
                    "num_sig",
                    Ty::U32,
                    select(ne(u("swap"), uint(0)), u("x_sig"), u("y_sig")),
                ),
                let_(
                    "den_sig",
                    Ty::U32,
                    select(ne(u("swap"), uint(0)), u("y_sig"), u("x_sig")),
                ),
                let_(
                    "num_e",
                    Ty::I32,
                    select(ne(u("swap"), uint(0)), u("ex"), u("ey")),
                ),
                let_(
                    "den_e",
                    Ty::I32,
                    select(ne(u("swap"), uint(0)), u("ey"), u("ex")),
                ),
            ];
            body.extend(div_norm_q32("zd", u("num_sig"), u("den_sig")));
            body.extend([
                let_("z_sig", Ty::U32, u("zd_sig")),
                let_(
                    "z_exp",
                    Ty::I32,
                    add(sub(u("num_e"), u("den_e")), u("zd_adj")),
                ),
                let_("z_q32", Ty::U32, uint(0)),
                if_(
                    ge(u("z_exp"), int(-32)),
                    vec![
                        let_("sh", Ty::U32, as_u32(sub(int(-1), u("z_exp")))),
                        if_else(
                            eq(u("sh"), uint(0)),
                            vec![assign(u("z_q32"), u("z_sig"))],
                            vec![assign(
                                u("z_q32"),
                                add(
                                    shr(u("z_sig"), u("sh")),
                                    band(shr(u("z_sig"), sub(u("sh"), uint(1))), uint(1)),
                                ),
                            )],
                        ),
                    ],
                ),
                let_zero("at_q30", Ty::U32),
                let_("at_sig", Ty::U32, uint(0)),
                let_("at_sticky", Ty::U32, uint(0)),
                let_("at_exp", Ty::I32, int(0)),
                let_("direct_norm", Ty::U32, uint(0)),
            ]);

            let mut small_branch = vec![
                let_("u1", Ty::U32, call(MUL32_HI, vec![u("z_q32"), u("z_q32")])),
                let_("pq1", Ty::U32, call(EVAL_ATAN_P, vec![u("u1")])),
            ];
            small_branch.extend(mul32x32("ap", u("z_sig"), u("pq1")));
            small_branch.extend([
                let_("lz1", Ty::U32, clz(u("ap_hi"))),
                if_else(
                    eq(u("lz1"), uint(0)),
                    vec![
                        assign(u("at_sig"), u("ap_hi")),
                        assign(u("at_sticky"), bor(u("ap_lo"), u("zd_rem"))),
                        assign(u("at_exp"), add(u("z_exp"), int(1))),
                    ],
                    vec![
                        assign(
                            u("at_sig"),
                            bor(
                                shl(u("ap_hi"), u("lz1")),
                                shr(u("ap_lo"), sub(uint(32), u("lz1"))),
                            ),
                        ),
                        assign(u("at_sticky"), bor(shl(u("ap_lo"), u("lz1")), u("zd_rem"))),
                        assign(u("at_exp"), sub(add(u("z_exp"), int(1)), as_i32(u("lz1")))),
                    ],
                ),
                assign(u("direct_norm"), uint(1)),
                if_else(
                    ge(u("at_exp"), int(-30)),
                    vec![
                        let_("sh1", Ty::U32, as_u32(sub(int(1), u("at_exp")))),
                        assign(
                            u("at_q30"),
                            add(
                                shr(u("at_sig"), u("sh1")),
                                band(shr(u("at_sig"), sub(u("sh1"), uint(1))), uint(1)),
                            ),
                        ),
                    ],
                    vec![assign(u("at_q30"), uint(0))],
                ),
            ]);

            let mut big_branch = mul32x32("sz", hex(SQRT3_Q31), u("z_q32"));
            big_branch.extend([
                let_("w_neg", Ty::U32, uint(0)),
                let_zero("num_hi", Ty::U32),
                let_zero("num_lo", Ty::U32),
                if_else(
                    ge(u("sz_hi"), hex(SIGN_BIT)),
                    vec![
                        assign(u("num_hi"), sub(u("sz_hi"), hex(SIGN_BIT))),
                        assign(u("num_lo"), u("sz_lo")),
                    ],
                    vec![
                        assign(u("w_neg"), uint(1)),
                        let_("bw", Ty::U32, flag(ne(u("sz_lo"), uint(0)))),
                        assign(u("num_lo"), sub(uint(0), u("sz_lo"))),
                        assign(u("num_hi"), sub(sub(hex(SIGN_BIT), u("sz_hi")), u("bw"))),
                    ],
                ),
                let_("n_hi", Ty::U32, shr(u("num_hi"), uint(1))),
                let_(
                    "n_lo",
                    Ty::U32,
                    bor(shl(u("num_hi"), uint(31)), shr(u("num_lo"), uint(1))),
                ),
                let_(
                    "den_q30",
                    Ty::U32,
                    add(hex(SQRT3_Q30), shr(u("z_q32"), uint(2))),
                ),
            ]);
            big_branch.extend(div64_32_norm(
                "wd",
                u("n_hi"),
                u("n_lo"),
                u("den_q30"),
                false,
            ));
            big_branch.extend([
                let_("w_q32", Ty::U32, u("wd_hi")),
                let_("u2", Ty::U32, call(MUL32_HI, vec![u("w_q32"), u("w_q32")])),
                let_("pq2", Ty::U32, call(EVAL_ATAN_P, vec![u("u2")])),
            ]);
            big_branch.extend(mul32x32("aw", u("w_q32"), u("pq2")));
            big_branch.extend([
                let_(
                    "aw_q31",
                    Ty::U32,
                    add(u("aw_hi"), shr(u("aw_lo"), uint(31))),
                ),
                let_(
                    "at_q31",
                    Ty::U32,
                    select(
                        ne(u("w_neg"), uint(0)),
                        sub(hex(PI_6_Q31), u("aw_q31")),
                        add(hex(PI_6_Q31), u("aw_q31")),
                    ),
                ),
                if_(
                    land(eq(u("swap"), uint(0)), eq(u("sx"), uint(0))),
                    vec![
                        let_("lz2", Ty::U32, clz(u("at_q31"))),
                        ret(bits(
                            Ty::F32,
                            call(
                                PACK_F32,
                                vec![
                                    u("sy"),
                                    sub(int(0), as_i32(u("lz2"))),
                                    shl(u("at_q31"), u("lz2")),
                                    uint(0),
                                ],
                            ),
                        )),
                    ],
                ),
                assign(
                    u("at_q30"),
                    add(shr(u("at_q31"), uint(1)), band(u("at_q31"), uint(1))),
                ),
            ]);

            body.push(if_else(
                le(u("z_q32"), hex(TAN_PI_12_Q32)),
                small_branch,
                big_branch,
            ));
            body.extend([
                if_(
                    land(
                        land(eq(u("swap"), uint(0)), eq(u("sx"), uint(0))),
                        ne(u("direct_norm"), uint(0)),
                    ),
                    vec![ret(bits(
                        Ty::F32,
                        call(
                            PACK_F32,
                            vec![u("sy"), u("at_exp"), u("at_sig"), u("at_sticky")],
                        ),
                    ))],
                ),
                let_zero("res_q30", Ty::U32),
                if_else(
                    ne(u("swap"), uint(0)),
                    vec![assign(
                        u("res_q30"),
                        select(
                            eq(u("sx"), uint(0)),
                            sub(hex(PI_2_Q30), u("at_q30")),
                            add(hex(PI_2_Q30), u("at_q30")),
                        ),
                    )],
                    vec![assign(u("res_q30"), sub(hex(PI_Q30), u("at_q30")))],
                ),
                let_("lzf", Ty::U32, clz(u("res_q30"))),
                ret(bits(
                    Ty::F32,
                    call(
                        PACK_F32,
                        vec![
                            u("sy"),
                            sub(int(1), as_i32(u("lzf"))),
                            shl(u("res_q30"), u("lzf")),
                            uint(0),
                        ],
                    ),
                )),
            ]);
            func(name, &[("y", Ty::F32), ("x", Ty::F32)], Ty::F32, body)
        }
        _ => return None,
    })
}
