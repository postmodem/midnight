/* Runs the pure-u32 trig helpers of GPU shaders on the device and compares
 * every result with the CPU's pure-u32 reference and a 64-bit double reference.
 *
 *     strict_trig HELPERS MODE
 *
 * HELPERS is a file with the WGSL functions `g32_*` extracted from
 * `midnight emit-wgsl` in declaration order (providing `g32_sin`, `g32_cos`,
 * `g32_tan`, and `g32_atan2`).
 * MODE is `hardware` or `software`:
 *   - `hardware`: all 2^32 Float32 bit patterns for `sin`, `cos`, and `tan`,
 *     plus all 33 special/cancellation values, plus all 49 specials, 289
 *     extreme/subnormal pairs, and 2^24 random normal pairs for `atan2`.
 *   - `software`: stride-256 sweep (2^24 inputs) plus all 33
 *     special/cancellation values for `sin`, `cos`, and `tan`, plus all 49
 *     specials, 289 extreme/subnormal pairs, and 2^20 random normal pairs for
 *     `atan2`.
 *
 * Requires: 0 bit differences between device and CPU, max error <= 0.53 ULP
 * against 64-bit double reference, 0 errors >= 2 ULP, 0 non-monotonicities on
 * [0, pi/2), and 49/49 `atan2` specials exact.
 * Prints the device, the counts, max ULP errors, and the first mismatches;
 * status is 0 on pass, 1 on verification failure, 2 on setup/device error.
 * The device is the one Vulkan finds, so VK_DRIVER_FILES chooses it. */
#define _POSIX_C_SOURCE 200809L
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <webgpu/webgpu.h>
#include <webgpu/wgpu.h>

/* Rows per dispatch: the most one dimension of workgroups reaches. */
#define CHUNK (65535u * 64u)
#define MAX_ULP_BOUND 0.53
#define PI_2_BELOW_BITS 0x3fc90fdau

/* 33 special, subnormal, boundary, top-5 cancellation, and worst-ULP inputs. */
#define SPECIAL_OFFSET 0u
#define SPECIAL_COUNT 33u
/* 7 canonical atan2 special classes (7 * 7 = 49 pairs). */
#define ATAN2_SPEC_OFFSET 33u
#define ATAN2_SPEC_DIM 7u
/* 17 extreme/subnormal atan2 values (17 * 17 = 289 pairs). */
#define ATAN2_EXT_OFFSET 40u
#define ATAN2_EXT_DIM 17u
#define TABLE_LEN (SPECIAL_COUNT + ATAN2_SPEC_DIM + ATAN2_EXT_DIM)

static const uint32_t TABLE[TABLE_LEN] = {
    /* 0..32: 33 special & worst cancellation values for sin/cos/tan */
    0x00000000u, /* +0.0 */
    0x80000000u, /* -0.0 */
    0x00000001u, /* min +subnormal */
    0x80000001u, /* min -subnormal */
    0x007fffffu, /* max +subnormal */
    0x807fffffu, /* max -subnormal */
    0x00800000u, /* min +normal (2^-126) */
    0x80800000u, /* min -normal (-2^-126) */
    0x397fffffu, /* just below 2^-12 */
    0x39800000u, /* 2^-12 */
    0xb9800000u, /* -2^-12 */
    0x3f490fdbu, /* pi/4 */
    0x3f800000u, /* 1.0 */
    0x3fc90fdau, /* just below pi/2 */
    0x3fc90fdbu, /* just above pi/2 */
    0x40490fdbu, /* pi */
    0xc0490fdbu, /* -pi */
    0x4096cbe4u, /* 3*pi/2 */
    0x40c90fdbu, /* 2*pi */
    0x7f7fffffu, /* +FLT_MAX */
    0xff7fffffu, /* -FLT_MAX */
    0x7f800000u, /* +Infinity */
    0xff800000u, /* -Infinity */
    0x7fc00000u, /* qNaN */
    0xffc00001u, /* -qNaN payload */
    0x6f79be45u, /* top-5 cancellation #1 */
    0x50a3e87fu, /* top-5 cancellation #2 */
    0x6ff9be45u, /* top-5 cancellation #3 */
    0x5123e87fu, /* top-5 cancellation #4 */
    0x437ce5f1u, /* top-5 cancellation #5 */
    0x768a0a0fu, /* worst sin ULP */
    0x595109fcu, /* worst cos ULP */
    0x63674097u, /* worst tan ULP */

    /* 33..39: 7 atan2 special classes: {-Inf, -1, -0, +0, +1, +Inf, NaN} */
    0xff800000u, 0xbf800000u, 0x80000000u, 0x00000000u, 0x3f800000u, 0x7f800000u, 0x7fc00000u,

    /* 40..56: 17 atan2 extreme/subnormal/boundary values */
    0x00000000u, 0x80000000u, 0x00000001u, 0x80000001u, 0x007fffffu, 0x807fffffu, 0x00800000u,
    0x80800000u, 0x00800001u, 0x3e8930a3u, 0x3f800000u, 0xbf800000u, 0x7f7fffffu, 0xff7fffffu,
    0x7f800000u, 0xff800000u, 0x7fc00000u,
};

/* Exact 49-entry atan2(y, x) matrix for {-Inf, -1, -0, +0, +1, +Inf, NaN}^2. */
static const uint32_t ATAN2_SPECIAL_EXPECTED[ATAN2_SPEC_DIM][ATAN2_SPEC_DIM] = {
    /* y = -Inf */
    {0xc016cbe4u, 0xbfc90fdbu, 0xbfc90fdbu, 0xbfc90fdbu, 0xbfc90fdbu, 0xbf490fdbu, 0x7fc00000u},
    /* y = -1.0 */
    {0xc0490fdbu, 0xc016cbe4u, 0xbfc90fdbu, 0xbfc90fdbu, 0xbf490fdbu, 0x80000000u, 0x7fc00000u},
    /* y = -0.0 */
    {0xc0490fdbu, 0xc0490fdbu, 0xc0490fdbu, 0x80000000u, 0x80000000u, 0x80000000u, 0x7fc00000u},
    /* y = +0.0 */
    {0x40490fdbu, 0x40490fdbu, 0x40490fdbu, 0x00000000u, 0x00000000u, 0x00000000u, 0x7fc00000u},
    /* y = +1.0 */
    {0x40490fdbu, 0x4016cbe4u, 0x3fc90fdbu, 0x3fc90fdbu, 0x3f490fdbu, 0x00000000u, 0x7fc00000u},
    /* y = +Inf */
    {0x4016cbe4u, 0x3fc90fdbu, 0x3fc90fdbu, 0x3fc90fdbu, 0x3fc90fdbu, 0x3f490fdbu, 0x7fc00000u},
    /* y = NaN */
    {0x7fc00000u, 0x7fc00000u, 0x7fc00000u, 0x7fc00000u, 0x7fc00000u, 0x7fc00000u, 0x7fc00000u},
};

static const char *KERNEL =
    "struct Params {\n"
    "    base: u32,\n"
    "    kind: u32,\n"
    "    stride: u32,\n"
    "    count: u32,\n"
    "}\n"
    "@group(0) @binding(0) var<uniform> p: Params;\n"
    "@group(0) @binding(1) var<storage, read_write> results: array<u32>;\n"
    "@group(0) @binding(2) var<storage, read> table: array<u32>;\n"
    "fn hash(x: u32) -> u32 {\n"
    "    var h = x;\n"
    "    h = h ^ (h >> 16u);\n"
    "    h = h * 0x7feb352du;\n"
    "    h = h ^ (h >> 15u);\n"
    "    h = h * 0x846ca68bu;\n"
    "    h = h ^ (h >> 16u);\n"
    "    return h;\n"
    "}\n"
    "fn sweep_input(k: u32) -> u32 {\n"
    "    if (p.stride == 1u) {\n"
    "        return k;\n"
    "    }\n"
    "    return k * p.stride + (hash(k) % p.stride);\n"
    "}\n"
    "fn make_normal(h: u32, e: u32) -> u32 {\n"
    "    return (h & 0x807fffffu) | (e << 23u);\n"
    "}\n"
    "fn atan2_pair(k: u32) -> vec2<u32> {\n"
    "    if (p.kind == 6u) {\n"
    "        return vec2<u32>(table[33u + (k / 7u)], table[33u + (k % 7u)]);\n"
    "    }\n"
    "    if (p.kind == 7u) {\n"
    "        return vec2<u32>(table[40u + (k / 17u)], table[40u + (k % 17u)]);\n"
    "    }\n"
    "    let h0 = hash(2u * k);\n"
    "    let h1 = hash(2u * k + 1u);\n"
    "    let ey = (((h0 >> 23u) & 0xffu) % 254u) + 1u;\n"
    "    var ex: u32;\n"
    "    if ((k & 3u) == 0u) {\n"
    "        let t = ey + ((h1 >> 23u) % 5u);\n"
    "        if (t <= 2u) { ex = 1u; } else if (t >= 256u) { ex = 254u; } else { ex = t - 2u; }\n"
    "    } else if ((k & 3u) == 1u) {\n"
    "        let t = ey + ((h1 >> 23u) % 49u);\n"
    "        if (t <= 24u) { ex = 1u; } else if (t >= 278u) { ex = 254u; } else { ex = t - 24u; }\n"
    "    } else {\n"
    "        ex = (((h1 >> 23u) & 0xffu) % 254u) + 1u;\n"
    "    }\n"
    "    return vec2<u32>(make_normal(h0, ey), make_normal(h1, ex));\n"
    "}\n"
    "@compute @workgroup_size(64)\n"
    "fn main(@builtin(global_invocation_id) gid: vec3<u32>) {\n"
    "    let i = gid.x;\n"
    "    if (i >= p.count) {\n"
    "        return;\n"
    "    }\n"
    "    let k = p.base + i;\n"
    "    if (p.kind == 0u) {\n"
    "        results[i] = bitcast<u32>(g32_sin(bitcast<f32>(sweep_input(k))));\n"
    "        return;\n"
    "    }\n"
    "    if (p.kind == 1u) {\n"
    "        results[i] = bitcast<u32>(g32_cos(bitcast<f32>(sweep_input(k))));\n"
    "        return;\n"
    "    }\n"
    "    if (p.kind == 2u) {\n"
    "        results[i] = bitcast<u32>(g32_tan(bitcast<f32>(sweep_input(k))));\n"
    "        return;\n"
    "    }\n"
    "    if (p.kind == 3u) {\n"
    "        results[i] = bitcast<u32>(g32_sin(bitcast<f32>(table[k])));\n"
    "        return;\n"
    "    }\n"
    "    if (p.kind == 4u) {\n"
    "        results[i] = bitcast<u32>(g32_cos(bitcast<f32>(table[k])));\n"
    "        return;\n"
    "    }\n"
    "    if (p.kind == 5u) {\n"
    "        results[i] = bitcast<u32>(g32_tan(bitcast<f32>(table[k])));\n"
    "        return;\n"
    "    }\n"
    "    let yx = atan2_pair(k);\n"
    "    results[i] = bitcast<u32>(g32_atan2(bitcast<f32>(yx.x), bitcast<f32>(yx.y)));\n"
    "}\n";

/* ---- Pure-u32 CPU reference matching docs/trig.md ---- */

typedef struct {
    uint32_t hi;
    uint32_t lo;
} u32_pair;

typedef struct {
    uint32_t q;
    uint32_t t_neg;
    uint32_t t_hi;
    uint32_t t_sig;
    uint32_t t_lo;
    int32_t t_exp;
} u32_red;

typedef struct {
    uint32_t sig;
    uint32_t rem;
    int32_t exp_adj;
} u32_div_res;

static inline uint32_t u32_clz(uint32_t x) {
    return x == 0u ? 32u : (uint32_t)__builtin_clz(x);
}

static inline u32_pair mul32x32(uint32_t a, uint32_t b) {
    uint64_t p = (uint64_t)a * (uint64_t)b;
    return (u32_pair){(uint32_t)(p >> 32u), (uint32_t)p};
}

static inline uint32_t mulhi_u32(uint32_t a, uint32_t b) {
    u32_pair p = mul32x32(a, b);
    return p.hi + (p.lo >> 31u);
}

static inline u32_pair div64_32_norm(uint32_t n_hi, uint32_t n_lo, uint32_t b) {
    uint64_t n = ((uint64_t)n_hi << 32u) | (uint64_t)n_lo;
    uint32_t q = (uint32_t)(n / (uint64_t)b);
    uint32_t r = (uint32_t)(n - (uint64_t)q * (uint64_t)b);
    return (u32_pair){q, r};
}

static inline u32_div_res div_norm_q32(uint32_t a, uint32_t b) {
    u32_div_res res;
    if (a >= b) {
        u32_pair d = div64_32_norm(a >> 1u, a << 31u, b);
        res.sig = d.hi;
        res.rem = d.lo;
        res.exp_adj = 0;
    } else {
        u32_pair d = div64_32_norm(a, 0u, b);
        res.sig = d.hi;
        res.rem = d.lo;
        res.exp_adj = -1;
    }
    return res;
}

static inline uint32_t pack_f32_u32(uint32_t sign, int32_t exp, uint32_t sig, uint32_t sticky) {
    uint32_t mant = sig >> 8u;
    uint32_t rem = sig & 0xffu;
    if (rem > 0x80u || (rem == 0x80u && (sticky != 0u || (mant & 1u) != 0u))) {
        mant += 1u;
        if (mant == 0x01000000u) {
            mant = 0x00800000u;
            exp += 1;
        }
    }
    int32_t bexp = exp + 127;
    if (bexp >= 255) return sign | 0x7f800000u;
    if (bexp <= 0) return sign;
    return sign | ((uint32_t)bexp << 23u) | (mant & 0x007fffffu);
}

static inline u32_red reduce_pio2_u32(uint32_t ax) {
    const uint32_t W0 = 0xa2f9836eu;
    const uint32_t W1 = 0x4e441529u;
    const uint32_t W2 = 0xfc2757d1u;
    const uint32_t W3 = 0xf534ddc0u;
    const uint32_t W4 = 0xdb629599u;
    const uint32_t W5 = 0x3c439041u;
    const uint32_t W6 = 0xfe5163abu;

    int32_t e = (int32_t)(ax >> 23u) - 127;
    uint32_t m = (ax & 0x007fffffu) | 0x00800000u;

    uint32_t B = (e > 25) ? (uint32_t)(e - 25) : 0u;
    uint32_t wi = B >> 5u;
    uint32_t bi = B & 31u;

    uint32_t w0 = (wi == 0u) ? W0 : ((wi == 1u) ? W1 : ((wi == 2u) ? W2 : W3));
    uint32_t w1 = (wi == 0u) ? W1 : ((wi == 1u) ? W2 : ((wi == 2u) ? W3 : W4));
    uint32_t w2 = (wi == 0u) ? W2 : ((wi == 1u) ? W3 : ((wi == 2u) ? W4 : W5));
    uint32_t w3 = (wi == 0u) ? W3 : ((wi == 1u) ? W4 : ((wi == 2u) ? W5 : W6));

    uint32_t c0, c1, c2;
    if (bi == 0u) {
        c0 = w0;
        c1 = w1;
        c2 = w2;
    } else {
        uint32_t rbi = 32u - bi;
        c0 = (w0 << bi) | (w1 >> rbi);
        c1 = (w1 << bi) | (w2 >> rbi);
        c2 = (w2 << bi) | (w3 >> rbi);
    }

    u32_pair pr2 = mul32x32(m, c2);
    u32_pair pr1 = mul32x32(m, c1);
    u32_pair pr0 = mul32x32(m, c0);

    uint32_t p0 = pr2.lo;
    uint32_t p1 = pr1.lo + pr2.hi;
    uint32_t cy1 = (p1 < pr1.lo) ? 1u : 0u;
    uint32_t t_sum = pr0.lo + pr1.hi;
    uint32_t cy2a = (t_sum < pr0.lo) ? 1u : 0u;
    uint32_t p2 = t_sum + cy1;
    uint32_t cy2b = (p2 < t_sum) ? 1u : 0u;
    uint32_t p3 = pr0.hi + cy2a + cy2b;

    uint32_t v2 = (p3 << 2u) | (p2 >> 30u);
    uint32_t v1 = (p2 << 2u) | (p1 >> 30u);
    uint32_t v0 = (p1 << 2u) | (p0 >> 30u);

    uint32_t q, f_hi, f_lo;
    if (e >= 25) {
        q = v2 & 3u;
        f_hi = v1;
        f_lo = v0;
    } else {
        uint32_t s = (uint32_t)(25 - e);
        if (s < 32u) {
            uint32_t rs = 32u - s;
            q = (v2 >> s) & 3u;
            f_hi = (v2 << rs) | (v1 >> s);
            f_lo = (v1 << rs) | (v0 >> s);
        } else {
            uint32_t s2 = s - 32u;
            q = 0u;
            if (s2 == 0u) {
                f_hi = v2;
                f_lo = v1;
            } else {
                uint32_t rs2 = 32u - s2;
                f_hi = v2 >> s2;
                f_lo = (v2 << rs2) | (v1 >> s2);
            }
        }
    }

    uint32_t t_neg = 0u;
    uint32_t hi = f_hi;
    uint32_t lo = f_lo;
    if (f_hi >= 0x80000000u) {
        q = (q + 1u) & 3u;
        t_neg = 1u;
        lo = 0u - f_lo;
        hi = (0u - f_hi) - (f_lo != 0u ? 1u : 0u);
    }

    u32_red r;
    r.q = q;
    r.t_neg = t_neg;
    r.t_hi = hi + (lo >> 31u);
    if (hi != 0u) {
        uint32_t lz = u32_clz(hi);
        if (lz == 0u) {
            r.t_sig = hi;
            r.t_lo = lo;
        } else {
            r.t_sig = (hi << lz) | (lo >> (32u - lz));
            r.t_lo = lo << lz;
        }
        r.t_exp = -(int32_t)lz - 1;
    } else if (lo != 0u) {
        uint32_t lz = u32_clz(lo);
        r.t_sig = lo << lz;
        r.t_lo = 0u;
        r.t_exp = -(int32_t)lz - 33;
    } else {
        r.t_sig = 0u;
        r.t_lo = 0u;
        r.t_exp = -127;
    }
    return r;
}

static inline uint32_t eval_S_minimax(uint32_t u) {
    uint32_t p = 0x00052f21u;
    p = 0x0099654fu - mulhi_u32(p, u);
    p = 0x0a335dd6u - mulhi_u32(p, u);
    p = 0x52aef396u - mulhi_u32(p, u);
    p = 0xc90fdaa2u - mulhi_u32(p, u);
    return p;
}

static inline uint32_t eval_C_minimax(uint32_t u) {
    uint32_t p = 0x0000d077u;
    p = 0x001e1e7du - mulhi_u32(p, u);
    p = 0x02aba774u - mulhi_u32(p, u);
    p = 0x20783e0fu - mulhi_u32(p, u);
    p = 0x9de9e64eu - mulhi_u32(p, u);
    p = 0x80000000u - mulhi_u32(p, u);
    return p;
}

static inline uint32_t eval_atan_P(uint32_t u) {
    uint32_t p = 0x09bdc0b8u;
    p = 0x0e1324f1u - mulhi_u32(p, u);
    p = 0x1247c321u - mulhi_u32(p, u);
    p = 0x199993b5u - mulhi_u32(p, u);
    p = 0x2aaaaaa1u - mulhi_u32(p, u);
    p = 0x80000000u - mulhi_u32(p, u);
    return p;
}

static inline uint32_t pack_ts(uint32_t sign, uint32_t t_sig, int32_t t_exp, uint32_t S_q31) {
    if (t_sig == 0u) return sign;
    u32_pair prod = mul32x32(t_sig, S_q31);
    uint32_t sig, sticky;
    int32_t exp;
    if (prod.hi >= 0x80000000u) {
        sig = prod.hi;
        sticky = prod.lo;
        exp = t_exp + 1;
    } else {
        sig = (prod.hi << 1u) | (prod.lo >> 31u);
        sticky = prod.lo << 1u;
        exp = t_exp;
    }
    return pack_f32_u32(sign, exp, sig, sticky);
}

static inline uint32_t pack_c(uint32_t sign, uint32_t C_q31) {
    if (C_q31 >= 0x80000000u) return sign | 0x3f800000u;
    return pack_f32_u32(sign, -1, C_q31 << 1u, 0u);
}

static uint32_t cpu_sin(uint32_t xb) {
    uint32_t sign = xb & 0x80000000u;
    uint32_t ax = xb & 0x7fffffffu;
    if (ax >= 0x7f800000u) return 0x7fc00000u;
    if (ax < 0x39800000u) return ax < 0x00800000u ? sign : xb;
    u32_red r = reduce_pio2_u32(ax);
    uint32_t u = mulhi_u32(r.t_hi, r.t_hi);
    if ((r.q & 1u) == 0u) {
        uint32_t s_sign = sign ^ (((r.q >> 1u) ^ r.t_neg) << 31u);
        return pack_ts(s_sign, r.t_sig, r.t_exp, eval_S_minimax(u));
    }
    uint32_t s_sign = sign ^ ((r.q >> 1u) << 31u);
    return pack_c(s_sign, eval_C_minimax(u));
}

static uint32_t cpu_cos(uint32_t xb) {
    uint32_t ax = xb & 0x7fffffffu;
    if (ax >= 0x7f800000u) return 0x7fc00000u;
    if (ax < 0x39800000u) return 0x3f800000u;
    u32_red r = reduce_pio2_u32(ax);
    uint32_t u = mulhi_u32(r.t_hi, r.t_hi);
    uint32_t qc = (r.q + 1u) & 3u;
    if ((qc & 1u) == 0u) {
        uint32_t c_sign = ((qc >> 1u) ^ r.t_neg) << 31u;
        return pack_ts(c_sign, r.t_sig, r.t_exp, eval_S_minimax(u));
    }
    uint32_t c_sign = (qc >> 1u) << 31u;
    return pack_c(c_sign, eval_C_minimax(u));
}

static uint32_t cpu_tan(uint32_t xb) {
    uint32_t sign = xb & 0x80000000u;
    uint32_t ax = xb & 0x7fffffffu;
    if (ax >= 0x7f800000u) return 0x7fc00000u;
    if (ax < 0x39800000u) return ax < 0x00800000u ? sign : xb;
    u32_red r = reduce_pio2_u32(ax);
    uint32_t u = mulhi_u32(r.t_hi, r.t_hi);
    uint32_t S_q31 = eval_S_minimax(u);
    uint32_t C_q31 = eval_C_minimax(u);

    u32_pair prod = mul32x32(r.t_sig, S_q31);
    uint32_t s_sig;
    int32_t s_exp;
    if (prod.hi >= 0x80000000u) {
        s_sig = prod.hi;
        s_exp = r.t_exp + 1;
    } else {
        s_sig = (prod.hi << 1u) | (prod.lo >> 31u);
        s_exp = r.t_exp;
    }

    uint32_t c_sig;
    int32_t c_exp;
    if (C_q31 >= 0x80000000u) {
        c_sig = 0x80000000u;
        c_exp = 0;
    } else {
        c_sig = C_q31 << 1u;
        c_exp = -1;
    }

    uint32_t t_sign = sign ^ ((r.t_neg ^ (r.q & 1u)) << 31u);
    if ((r.q & 1u) == 0u) {
        u32_div_res d = div_norm_q32(s_sig, c_sig);
        return pack_f32_u32(t_sign, s_exp - c_exp + d.exp_adj, d.sig, d.rem);
    }
    u32_div_res d = div_norm_q32(c_sig, s_sig);
    return pack_f32_u32(t_sign, c_exp - s_exp + d.exp_adj, d.sig, d.rem);
}

static uint32_t cpu_atan2(uint32_t yb, uint32_t xb) {
    const uint32_t PI_F32 = 0x40490fdbu;
    const uint32_t PI_2_F32 = 0x3fc90fdbu;
    const uint32_t PI_4_F32 = 0x3f490fdbu;
    const uint32_t TPI_4_F32 = 0x4016cbe4u;

    const uint32_t TAN_PI_12_Q32 = 0x4498517au;
    const uint32_t SQRT3_Q31 = 0xddb3d743u;
    const uint32_t SQRT3_Q30 = 0x6ed9eba1u;
    const uint32_t PI_6_Q31 = 0x430548e1u;
    const uint32_t PI_2_Q30 = 0x6487ed51u;
    const uint32_t PI_Q30 = 0xc90fdaa2u;

    uint32_t sy = yb & 0x80000000u;
    uint32_t ay = yb & 0x7fffffffu;
    uint32_t sx = xb & 0x80000000u;
    uint32_t ax = xb & 0x7fffffffu;

    if (ay > 0x7f800000u || ax > 0x7f800000u) return 0x7fc00000u;
    if (ay < 0x00800000u) ay = 0u;
    if (ax < 0x00800000u) ax = 0u;

    if (ay == 0u) return sx != 0u ? (sy | PI_F32) : sy;
    if (ax == 0u) return sy | PI_2_F32;
    if (ay == 0x7f800000u) {
        if (ax == 0x7f800000u) return sy | (sx != 0u ? TPI_4_F32 : PI_4_F32);
        return sy | PI_2_F32;
    }
    if (ax == 0x7f800000u) return sx != 0u ? (sy | PI_F32) : sy;
    if (ay == ax) return sy | (sx != 0u ? TPI_4_F32 : PI_4_F32);

    int32_t ey = (int32_t)(ay >> 23u) - 127;
    uint32_t y_sig = ((ay & 0x007fffffu) | 0x00800000u) << 8u;
    int32_t ex = (int32_t)(ax >> 23u) - 127;
    uint32_t x_sig = ((ax & 0x007fffffu) | 0x00800000u) << 8u;

    uint32_t swap = (ay > ax) ? 1u : 0u;
    uint32_t num_sig = (swap != 0u) ? x_sig : y_sig;
    uint32_t den_sig = (swap != 0u) ? y_sig : x_sig;
    int32_t num_e = (swap != 0u) ? ex : ey;
    int32_t den_e = (swap != 0u) ? ey : ex;

    u32_div_res zd = div_norm_q32(num_sig, den_sig);
    uint32_t z_sig = zd.sig;
    int32_t z_exp = num_e - den_e + zd.exp_adj;

    uint32_t z_q32 = 0u;
    if (z_exp >= -32) {
        uint32_t sh = (uint32_t)(-1 - z_exp);
        if (sh == 0u) {
            z_q32 = z_sig;
        } else {
            z_q32 = (z_sig >> sh) + ((z_sig >> (sh - 1u)) & 1u);
        }
    }

    uint32_t at_q30;
    uint32_t at_sig = 0u;
    uint32_t at_sticky = 0u;
    int32_t at_exp = 0;
    uint32_t direct_norm = 0u;

    if (z_q32 <= TAN_PI_12_Q32) {
        uint32_t u = mulhi_u32(z_q32, z_q32);
        uint32_t P_q31 = eval_atan_P(u);
        u32_pair prod = mul32x32(z_sig, P_q31);
        uint32_t lz = u32_clz(prod.hi);
        if (lz == 0u) {
            at_sig = prod.hi;
            at_sticky = prod.lo | zd.rem;
            at_exp = z_exp + 1;
        } else {
            at_sig = (prod.hi << lz) | (prod.lo >> (32u - lz));
            at_sticky = (prod.lo << lz) | zd.rem;
            at_exp = z_exp + 1 - (int32_t)lz;
        }
        direct_norm = 1u;
        if (at_exp >= -30) {
            uint32_t sh = (uint32_t)(1 - at_exp);
            at_q30 = (at_sig >> sh) + ((at_sig >> (sh - 1u)) & 1u);
        } else {
            at_q30 = 0u;
        }
    } else {
        u32_pair sz = mul32x32(SQRT3_Q31, z_q32);
        uint32_t w_neg = 0u;
        uint32_t num_hi, num_lo;
        if (sz.hi >= 0x80000000u) {
            num_hi = sz.hi - 0x80000000u;
            num_lo = sz.lo;
        } else {
            w_neg = 1u;
            uint32_t bw = (sz.lo != 0u) ? 1u : 0u;
            num_lo = 0u - sz.lo;
            num_hi = 0x80000000u - sz.hi - bw;
        }
        uint32_t n_hi = num_hi >> 1u;
        uint32_t n_lo = (num_hi << 31u) | (num_lo >> 1u);
        uint32_t den_q30 = SQRT3_Q30 + (z_q32 >> 2u);
        u32_pair wd = div64_32_norm(n_hi, n_lo, den_q30);
        uint32_t w_q32 = wd.hi;
        uint32_t u = mulhi_u32(w_q32, w_q32);
        uint32_t P_q31 = eval_atan_P(u);
        u32_pair aw = mul32x32(w_q32, P_q31);
        uint32_t aw_q31 = aw.hi + (aw.lo >> 31u);
        uint32_t at_q31 = (w_neg != 0u) ? (PI_6_Q31 - aw_q31) : (PI_6_Q31 + aw_q31);
        if (swap == 0u && sx == 0u) {
            uint32_t lz = u32_clz(at_q31);
            return pack_f32_u32(sy, -(int32_t)lz, at_q31 << lz, 0u);
        }
        at_q30 = (at_q31 >> 1u) + (at_q31 & 1u);
    }

    if (swap == 0u && sx == 0u && direct_norm != 0u) {
        return pack_f32_u32(sy, at_exp, at_sig, at_sticky);
    }

    uint32_t res_q30;
    if (swap != 0u) {
        res_q30 = (sx == 0u) ? (PI_2_Q30 - at_q30) : (PI_2_Q30 + at_q30);
    } else {
        res_q30 = PI_Q30 - at_q30;
    }
    uint32_t lz = u32_clz(res_q30);
    return pack_f32_u32(sy, 1 - (int32_t)lz, res_q30 << lz, 0u);
}

/* ---- Input generators matching the WGSL kernel ---- */

static uint32_t hash(uint32_t x) {
    uint32_t h = x;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return h;
}

static uint32_t sweep_input(uint32_t k, uint32_t stride) {
    if (stride == 1u) return k;
    return k * stride + (hash(k) % stride);
}

static uint32_t make_normal(uint32_t h, uint32_t e) {
    return (h & 0x807fffffu) | (e << 23u);
}

static void atan2_pair(uint32_t kind, uint32_t k, uint32_t *y, uint32_t *x) {
    if (kind == 6u) {
        *y = TABLE[ATAN2_SPEC_OFFSET + (k / ATAN2_SPEC_DIM)];
        *x = TABLE[ATAN2_SPEC_OFFSET + (k % ATAN2_SPEC_DIM)];
        return;
    }
    if (kind == 7u) {
        *y = TABLE[ATAN2_EXT_OFFSET + (k / ATAN2_EXT_DIM)];
        *x = TABLE[ATAN2_EXT_OFFSET + (k % ATAN2_EXT_DIM)];
        return;
    }
    uint32_t h0 = hash(2u * k);
    uint32_t h1 = hash(2u * k + 1u);
    uint32_t ey = (((h0 >> 23u) & 0xffu) % 254u) + 1u;
    uint32_t ex;
    if ((k & 3u) == 0u) {
        uint32_t t = ey + ((h1 >> 23u) % 5u);
        ex = (t <= 2u) ? 1u : ((t >= 256u) ? 254u : (t - 2u));
    } else if ((k & 3u) == 1u) {
        uint32_t t = ey + ((h1 >> 23u) % 49u);
        ex = (t <= 24u) ? 1u : ((t >= 278u) ? 254u : (t - 24u));
    } else {
        ex = (((h1 >> 23u) & 0xffu) % 254u) + 1u;
    }
    *y = make_normal(h0, ey);
    *x = make_normal(h1, ex);
}

static float as_float(uint32_t bits) {
    float value;
    memcpy(&value, &bits, sizeof value);
    return value;
}

static uint32_t as_bits(float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof bits);
    return bits;
}

static uint32_t flush_subnormal(uint32_t bits) {
    return (bits & 0x7f800000u) == 0u ? (bits & 0x80000000u) : bits;
}

static bool is_nan(uint32_t bits) { return (bits & 0x7fffffffu) > 0x7f800000u; }

/* ---- WebGPU setup (matching tests/device/strict_div_sqrt.c) ---- */

static WGPUInstance instance;
static WGPUDevice device;
static WGPUQueue queue;
static int device_errors;

static WGPUStringView view(const char *text) { return (WGPUStringView){text, WGPU_STRLEN}; }

static void on_adapter(WGPURequestAdapterStatus status, WGPUAdapter adapter,
                       WGPUStringView message, void *out, void *unused) {
    (void)message;
    (void)unused;
    if (status == WGPURequestAdapterStatus_Success) *(WGPUAdapter *)out = adapter;
}

static void on_device(WGPURequestDeviceStatus status, WGPUDevice got, WGPUStringView message,
                      void *out, void *unused) {
    (void)message;
    (void)unused;
    if (status == WGPURequestDeviceStatus_Success) *(WGPUDevice *)out = got;
}

static void on_error(WGPUDevice const *from, WGPUErrorType type, WGPUStringView message,
                     void *unused1, void *unused2) {
    (void)from;
    (void)unused1;
    (void)unused2;
    device_errors++;
    size_t length = message.length == WGPU_STRLEN ? strlen(message.data) : message.length;
    fprintf(stderr, "device error %d: %.*s\n", (int)type, (int)length, message.data);
}

static void on_map(WGPUMapAsyncStatus status, WGPUStringView message, void *done,
                   void *unused) {
    (void)message;
    (void)unused;
    *(int *)done = status == WGPUMapAsyncStatus_Success ? 1 : -1;
}

static void start(void) {
    instance = wgpuCreateInstance(NULL);
    WGPUAdapter adapter = NULL;
    WGPURequestAdapterOptions options = {0};
    options.featureLevel = WGPUFeatureLevel_Core;
    options.powerPreference = WGPUPowerPreference_HighPerformance;
    WGPURequestAdapterCallbackInfo adapter_callback = {0};
    adapter_callback.mode = WGPUCallbackMode_AllowSpontaneous;
    adapter_callback.callback = on_adapter;
    adapter_callback.userdata1 = &adapter;
    wgpuInstanceRequestAdapter(instance, &options, adapter_callback);
    wgpuInstanceProcessEvents(instance);
    if (!adapter) {
        printf("no device\n");
        exit(2);
    }
    WGPUAdapterInfo info = {0};
    wgpuAdapterGetInfo(adapter, &info);
    printf("device: %.*s\n", (int)info.device.length, info.device.data);
    wgpuAdapterInfoFreeMembers(info);
    WGPUDeviceDescriptor descriptor = {0};
    descriptor.uncapturedErrorCallbackInfo.callback = on_error;
    WGPURequestDeviceCallbackInfo device_callback = {0};
    device_callback.mode = WGPUCallbackMode_AllowSpontaneous;
    device_callback.callback = on_device;
    device_callback.userdata1 = &device;
    wgpuAdapterRequestDevice(adapter, &descriptor, device_callback);
    wgpuInstanceProcessEvents(instance);
    wgpuAdapterRelease(adapter);
    if (!device) {
        printf("no device\n");
        exit(2);
    }
    queue = wgpuDeviceGetQueue(device);
}

static WGPUBuffer buffer(uint64_t size, WGPUBufferUsage usage) {
    WGPUBufferDescriptor descriptor = {0};
    descriptor.usage = usage;
    descriptor.size = size;
    WGPUBuffer made = wgpuDeviceCreateBuffer(device, &descriptor);
    if (!made) {
        printf("can't create a buffer of %llu bytes\n", (unsigned long long)size);
        exit(2);
    }
    return made;
}

static char *read_file(const char *path) {
    FILE *file = fopen(path, "rb");
    if (!file) {
        perror(path);
        exit(2);
    }
    fseek(file, 0, SEEK_END);
    long size = ftell(file);
    fseek(file, 0, SEEK_SET);
    char *text = malloc((size_t)size + 1);
    if (!text || fread(text, 1, (size_t)size, file) != (size_t)size) exit(2);
    text[size] = 0;
    fclose(file);
    return text;
}

static WGPUComputePipeline pipeline;
static WGPUBindGroup group;
static WGPUBuffer params, results, readback;

static const uint32_t *run(uint32_t kind, uint32_t base, uint32_t stride, uint32_t count) {
    uint32_t words[4] = {base, kind, stride, count};
    wgpuQueueWriteBuffer(queue, params, 0, words, sizeof words);
    WGPUCommandEncoder encoder = wgpuDeviceCreateCommandEncoder(device, NULL);
    WGPUComputePassEncoder pass = wgpuCommandEncoderBeginComputePass(encoder, NULL);
    wgpuComputePassEncoderSetPipeline(pass, pipeline);
    wgpuComputePassEncoderSetBindGroup(pass, 0, group, 0, NULL);
    wgpuComputePassEncoderDispatchWorkgroups(pass, (count + 63u) / 64u, 1, 1);
    wgpuComputePassEncoderEnd(pass);
    wgpuComputePassEncoderRelease(pass);
    wgpuCommandEncoderCopyBufferToBuffer(encoder, results, 0, readback, 0, (uint64_t)count * 4u);
    WGPUCommandBuffer commands = wgpuCommandEncoderFinish(encoder, NULL);
    wgpuQueueSubmit(queue, 1, &commands);
    wgpuCommandBufferRelease(commands);
    wgpuCommandEncoderRelease(encoder);
    int done = 0;
    WGPUBufferMapCallbackInfo callback = {0};
    callback.mode = WGPUCallbackMode_AllowProcessEvents;
    callback.callback = on_map;
    callback.userdata1 = &done;
    wgpuBufferMapAsync(readback, WGPUMapMode_Read, 0, (size_t)count * 4u, callback);
    while (done == 0) wgpuDevicePoll(device, true, NULL);
    if (done < 0 || device_errors) {
        printf("the device failed\n");
        exit(2);
    }
    return wgpuBufferGetConstMappedRange(readback, 0, (size_t)count * 4u);
}

/* ---- Verification counters & helpers ---- */

static uint64_t bit_diffs;
static uint64_t ulp_over_bound;
static uint64_t ge2_ulp;
static uint64_t mono_errors;
static uint64_t special_errors;

static void check_bits(const char *what, uint32_t a, uint32_t b, bool binary, uint32_t expected,
                       uint32_t got) {
    if (expected == got) return;
    if (bit_diffs < 10) {
        if (binary)
            printf("bit mismatch %s %08x %08x: cpu %08x device %08x\n", what, a, b, expected, got);
        else
            printf("bit mismatch %s %08x: cpu %08x device %08x\n", what, a, expected, got);
    }
    bit_diffs++;
}

static uint32_t f32_bit_dist(uint32_t a, uint32_t b) {
    if (a == b) return 0u;
    if ((a & 0x80000000u) == (b & 0x80000000u)) {
        return a > b ? a - b : b - a;
    }
    return (a & 0x7fffffffu) + (b & 0x7fffffffu);
}

static void check_ulp(const char *what, uint32_t a, uint32_t b, bool binary, uint32_t got,
                      double ref, double *max_ulp) {
    if (isnan(ref)) {
        if (!is_nan(got)) {
            if (ulp_over_bound < 10) {
                if (binary)
                    printf("nan mismatch %s %08x %08x: device %08x\n", what, a, b, got);
                else
                    printf("nan mismatch %s %08x: device %08x\n", what, a, got);
            }
            ulp_over_bound++;
            ge2_ulp++;
        }
        return;
    }

    uint32_t cr = flush_subnormal(as_bits((float)ref));
    if (got == cr) return;

    if ((got & 0x7f800000u) == 0x7f800000u) {
        if (ulp_over_bound < 10) {
            if (binary)
                printf("non-finite %s %08x %08x: ref %.17g device %08x\n", what, a, b, ref, got);
            else
                printf("non-finite %s %08x: ref %.17g device %08x\n", what, a, ref, got);
        }
        ulp_over_bound++;
        ge2_ulp++;
        return;
    }

    double ar = fabs(ref);
    double err;
    if (ar < 0x1p-126) {
        uint32_t sign = signbit(ref) ? 0x80000000u : 0u;
        if (got == sign) {
            err = 0.0;
        } else if (got == (sign | 0x00800000u)) {
            err = fabs((double)as_float(got) - ref) / 0x1p-149;
        } else {
            err = 2.0;
        }
    } else {
        int e = 0;
        frexp(ar, &e);
        double u = ldexp(1.0, e - 24);
        err = fabs((double)as_float(got) - ref) / u;
    }

    if (err > *max_ulp) *max_ulp = err;
    if (err > MAX_ULP_BOUND) {
        if (ulp_over_bound < 10) {
            if (binary)
                printf("ulp %.4f %s %08x %08x: ref %.17g device %08x (cr %08x)\n", err, what, a, b,
                       ref, got, cr);
            else
                printf("ulp %.4f %s %08x: ref %.17g device %08x (cr %08x)\n", err, what, a, ref,
                       got, cr);
        }
        ulp_over_bound++;
    }
    if (f32_bit_dist(got, cr) >= 2u || err >= 2.0) {
        if (ge2_ulp < 10) {
            if (binary)
                printf(">=2 ulp %s %08x %08x: device %08x cr %08x (%.4f ulp)\n", what, a, b, got,
                       cr, err);
            else
                printf(">=2 ulp %s %08x: device %08x cr %08x (%.4f ulp)\n", what, a, got, cr, err);
        }
        ge2_ulp++;
    }
}

static void run_unary(const char *name, uint32_t sweep_kind, uint32_t spec_kind, uint32_t stride,
                      bool hardware, uint32_t (*cpu_fn)(uint32_t), double (*ref_fn)(double),
                      bool non_increasing) {
    double max_ulp = 0.0;
    uint64_t total = (0x100000000ull + stride - 1u) / stride;
    bool has_prev = false;
    uint32_t prev_val = 0u;
    uint32_t prev_x = 0u;

    for (uint64_t base = 0; base < total; base += CHUNK) {
        uint32_t count = (uint32_t)(total - base < CHUNK ? total - base : CHUNK);
        const uint32_t *got = run(sweep_kind, (uint32_t)base, stride, count);
        for (uint32_t i = 0; i < count; i++) {
            uint32_t x = sweep_input((uint32_t)base + i, stride);
            uint32_t cpu = cpu_fn(x);
            uint32_t dev = got[i];
            check_bits(name, x, 0u, false, cpu, dev);

            /* Monotonicity on [0, pi/2): inputs arrive in ascending bit order. */
            if (x <= PI_2_BELOW_BITS) {
                if ((dev & 0x80000000u) != 0u || (dev & 0x7f800000u) == 0x7f800000u) {
                    if (mono_errors < 10)
                        printf("mono range %s %08x: device %08x\n", name, x, dev);
                    mono_errors++;
                } else if (has_prev) {
                    bool bad = non_increasing ? (dev > prev_val) : (dev < prev_val);
                    if (bad) {
                        if (mono_errors < 10)
                            printf("mono %s %08x (%08x) -> %08x (%08x)\n", name, prev_x, prev_val,
                                   x, dev);
                        mono_errors++;
                    }
                }
                prev_val = dev;
                prev_x = x;
                has_prev = true;
            }

            /* ULP check against 64-bit double reference. In hardware mode, negative
             * inputs share exact magnitudes with the already-checked non-negative half. */
            uint32_t ax = x & 0x7fffffffu;
            if (ax < 0x7f800000u && ax >= 0x39800000u && !(hardware && (x & 0x80000000u) != 0u)) {
                double ref = ref_fn((double)as_float(x));
                check_ulp(name, x, 0u, false, dev, ref, &max_ulp);
            }
        }
        wgpuBufferUnmap(readback);
    }

    /* 33 special, subnormal, boundary, and top-5 cancellation inputs. */
    const uint32_t *got_spec = run(spec_kind, 0u, 1u, SPECIAL_COUNT);
    for (uint32_t i = 0; i < SPECIAL_COUNT; i++) {
        uint32_t x = TABLE[SPECIAL_OFFSET + i];
        uint32_t cpu = cpu_fn(x);
        uint32_t dev = got_spec[i];
        check_bits(name, x, 0u, false, cpu, dev);
        double ref = ref_fn((double)as_float(flush_subnormal(x)));
        check_ulp(name, x, 0u, false, dev, ref, &max_ulp);
    }
    wgpuBufferUnmap(readback);

    printf("%s: %llu sweep + %u specials, max %.4f ulp\n", name, (unsigned long long)total,
           (unsigned)SPECIAL_COUNT, max_ulp);
}

int main(int argc, char **argv) {
    if (argc != 3) {
        fprintf(stderr, "usage: strict_trig HELPERS MODE\n");
        return 2;
    }
    bool hardware;
    if (strcmp(argv[2], "hardware") == 0) {
        hardware = true;
    } else if (strcmp(argv[2], "software") == 0) {
        hardware = false;
    } else {
        fprintf(stderr, "strict_trig: MODE must be `software` or `hardware`\n");
        return 2;
    }
    char *helpers = read_file(argv[1]);

    start();
    size_t length = strlen(helpers) + strlen(KERNEL) + 2;
    char *code = malloc(length);
    if (!code) return 2;
    snprintf(code, length, "%s\n%s", helpers, KERNEL);
    WGPUShaderSourceWGSL source = {0};
    source.chain.sType = WGPUSType_ShaderSourceWGSL;
    source.code = view(code);
    WGPUShaderModuleDescriptor module_descriptor = {0};
    module_descriptor.nextInChain = &source.chain;
    WGPUShaderModule module = wgpuDeviceCreateShaderModule(device, &module_descriptor);
    WGPUComputePipelineDescriptor pipeline_descriptor = {0};
    pipeline_descriptor.compute.module = module;
    pipeline_descriptor.compute.entryPoint = view("main");
    pipeline = wgpuDeviceCreateComputePipeline(device, &pipeline_descriptor);
    if (!module || !pipeline || device_errors) {
        printf("can't build the shader\n");
        return 2;
    }

    params = buffer(16, WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst);
    results = buffer((uint64_t)CHUNK * 4u, WGPUBufferUsage_Storage | WGPUBufferUsage_CopySrc);
    readback = buffer((uint64_t)CHUNK * 4u, WGPUBufferUsage_MapRead | WGPUBufferUsage_CopyDst);
    WGPUBuffer tbl = buffer(sizeof TABLE, WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst);
    wgpuQueueWriteBuffer(queue, tbl, 0, TABLE, sizeof TABLE);

    WGPUBindGroupEntry entries[3] = {0};
    entries[0] = (WGPUBindGroupEntry){.binding = 0, .buffer = params, .size = 16};
    entries[1] =
        (WGPUBindGroupEntry){.binding = 1, .buffer = results, .size = (uint64_t)CHUNK * 4u};
    entries[2] = (WGPUBindGroupEntry){.binding = 2, .buffer = tbl, .size = sizeof TABLE};
    WGPUBindGroupDescriptor group_descriptor = {0};
    group_descriptor.layout = wgpuComputePipelineGetBindGroupLayout(pipeline, 0);
    group_descriptor.entryCount = 3;
    group_descriptor.entries = entries;
    group = wgpuDeviceCreateBindGroup(device, &group_descriptor);

    uint32_t stride = hardware ? 1u : 256u;
    run_unary("sin", 0u, 3u, stride, hardware, cpu_sin, sin, false);
    run_unary("cos", 1u, 4u, stride, hardware, cpu_cos, cos, true);
    run_unary("tan", 2u, 5u, stride, hardware, cpu_tan, tan, false);

    /* atan2: 49 specials (7 * 7), 289 extremes/subnormals (17 * 17), random normal pairs. */
    double atan2_max_ulp = 0.0;
    uint32_t atan2_specials_ok = 0u;
    const uint32_t *got49 = run(6u, 0u, 1u, ATAN2_SPEC_DIM * ATAN2_SPEC_DIM);
    for (uint32_t k = 0; k < ATAN2_SPEC_DIM * ATAN2_SPEC_DIM; k++) {
        uint32_t r = k / ATAN2_SPEC_DIM;
        uint32_t c = k % ATAN2_SPEC_DIM;
        uint32_t y, x;
        atan2_pair(6u, k, &y, &x);
        uint32_t cpu = cpu_atan2(y, x);
        uint32_t exp_mat = ATAN2_SPECIAL_EXPECTED[r][c];
        uint32_t dev = got49[k];
        check_bits("atan2", y, x, true, cpu, dev);
        if (dev == exp_mat) {
            atan2_specials_ok++;
        } else {
            if (special_errors < 10)
                printf("atan2 special (%08x, %08x): expected %08x device %08x\n", y, x, exp_mat,
                       dev);
            special_errors++;
        }
    }
    wgpuBufferUnmap(readback);

    const uint32_t ext_total = ATAN2_EXT_DIM * ATAN2_EXT_DIM;
    const uint32_t *got289 = run(7u, 0u, 1u, ext_total);
    for (uint32_t k = 0; k < ext_total; k++) {
        uint32_t y, x;
        atan2_pair(7u, k, &y, &x);
        uint32_t cpu = cpu_atan2(y, x);
        uint32_t dev = got289[k];
        check_bits("atan2", y, x, true, cpu, dev);
        double ref = atan2((double)as_float(flush_subnormal(y)),
                           (double)as_float(flush_subnormal(x)));
        check_ulp("atan2", y, x, true, dev, ref, &atan2_max_ulp);
    }
    wgpuBufferUnmap(readback);

    uint64_t atan2_pairs = hardware ? (1ull << 24) : (1ull << 20);
    for (uint64_t base = 0; base < atan2_pairs; base += CHUNK) {
        uint32_t count = (uint32_t)(atan2_pairs - base < CHUNK ? atan2_pairs - base : CHUNK);
        const uint32_t *got = run(8u, (uint32_t)base, 1u, count);
        for (uint32_t i = 0; i < count; i++) {
            uint32_t y, x;
            atan2_pair(8u, (uint32_t)base + i, &y, &x);
            uint32_t cpu = cpu_atan2(y, x);
            uint32_t dev = got[i];
            check_bits("atan2", y, x, true, cpu, dev);
            double ref = atan2((double)as_float(y), (double)as_float(x));
            check_ulp("atan2", y, x, true, dev, ref, &atan2_max_ulp);
        }
        wgpuBufferUnmap(readback);
    }

    printf("atan2: %u/49 specials, %u extreme pairs, %llu random pairs, max %.4f ulp\n",
           atan2_specials_ok, ext_total, (unsigned long long)atan2_pairs, atan2_max_ulp);
    printf("%llu bit diffs, %llu >0.53 ulp, %llu >=2 ulp, %llu mono, %llu special\n",
           (unsigned long long)bit_diffs, (unsigned long long)ulp_over_bound,
           (unsigned long long)ge2_ulp, (unsigned long long)mono_errors,
           (unsigned long long)special_errors);

    uint64_t failed = bit_diffs + ulp_over_bound + ge2_ulp + mono_errors + special_errors;
    return failed != 0u ? 1 : 0;
}
