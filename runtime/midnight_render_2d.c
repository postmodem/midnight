/*
 * 2D shape, text, and image render pass. See midnight_render.h.
 * Uses wgpu-native only (no SDL 3, no WGPUSurface).
 */

#include "midnight_render.h"

#include <math.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>

#include <webgpu/webgpu.h>
#include <webgpu/wgpu.h>

#ifdef MN_TEXT
#include "midnight_font.h"

/* The kind of a glyph's record, which only this file makes: from a record
 * of text, one for each character that shows a glyph. Its numbers are the
 * text's x and y and u, the side of a pixel of the font in points; then,
 * as 32-bit whole numbers, the glyph, and the first column and the first
 * row of the character's cell counted in pixels of the font from the
 * text's top left corner. */
#define GLYPH_KIND 6u

/* The most glyph records made at once. */
#define GLYPHS_AT_ONCE 4096u

#define FONT_STRING(n) #n
#define FONT_COUNT(n) FONT_STRING(n)
#endif

#if defined(MN_GRADIENTS) || defined(MN_LIGHT)
/* MN_STRICT_WGSL: the WGSL of the strict `/` and `sqrt` of GPU code
 * (s32_div, s32_sqrt), which the driver writes for a program with
 * gradients or light. */
#include "midnight_strict.h"
#endif

#ifdef MN_GRADIENTS
#if defined(MN_RECORDS_CAP) && MN_RECORDS_CAP < 2
#error "a draw and its continuation take two records: MN_RECORDS_CAP is at least 2"
#endif
#endif

#ifdef MN_LIGHT
/* mn_srgb_bits: the decode table of light, D[k], as the bits of 32-bit
 * floats, which the driver writes from docs/srgb.md for a program with
 * light. */
#include "midnight_srgb.h"
#endif

typedef struct MnUniform2D {
    float inv_px[2];
    float fwd_px[2];
    float origin_px[2];
    float cam_pos[2];
    float cs[2];
    float vp_lo_px[2];
    float vp_hi_px[2];
    float pixels[2];
    uint32_t flags;
    uint32_t pad0;
    uint32_t pad1;
    uint32_t pad2;
} MnUniform2D;

_Static_assert(sizeof(MnUniform2D) == 80, "MnUniform2D must be 80 bytes");

typedef struct PassState {
    WGPURenderPipeline pipeline;
    WGPUBindGroup group;
    uint32_t dyn_offset;
    uint32_t scissor_x;
    uint32_t scissor_y;
    uint32_t scissor_w;
    uint32_t scissor_h;
} PassState;

static struct {
    /* What renders shapes: the Crisp pipeline, lazy Pixel/Smooth pipeline,
     * shader module and layouts, dynamic uniform buffer and CPU staging
     * buffer, bind group, and the vertex buffer for CPU draw records. */
    WGPURenderPipeline shapes;
    WGPURenderPipeline shapes_smooth;
    WGPUShaderModule shape_module;
    WGPUBindGroupLayout shape_bind_layout;
    WGPUPipelineLayout shape_pipeline_layout;
    WGPUBuffer shape_uniform;
    uint32_t uniform_stride;
    size_t uniform_capacity;
    uint8_t *uniform_staging;
    WGPUBuffer shape_zeros;
    WGPUBindGroup shape_group;
    WGPUBuffer records;
    uint64_t records_capacity;
#ifdef MN_TEXT
    /* The font's glyphs, bound beside the uniform, and where the records
     * of glyphs are made before they are sent. */
    WGPUBuffer font;
    MnDraw *glyphs;
#endif
#ifdef MN_IMAGES
    /* The image texels and declaration table, bound in the shape pipeline. */
    WGPUBuffer image_texels;
    WGPUBuffer image_table;
    uint64_t image_texels_size;
    uint64_t image_table_size;
#endif
#ifdef MN_LIGHT
    /* What adds light: the light module, its layouts and bind group (the
     * uniform, mn_z and the decode table), its Crisp and lazy Pixel/Smooth
     * pipelines, and the buffer of the decode table. */
    WGPUShaderModule light_module;
    WGPUBindGroupLayout light_bind_layout;
    WGPUPipelineLayout light_pipeline_layout;
    WGPUBindGroup light_group;
    WGPURenderPipeline light;
    WGPURenderPipeline light_smooth;
    WGPUBuffer srgb;
    /* What lays light onto the frame: the composite module, layouts,
     * pipeline, and bind group (the table, mn_z, the copy of the frame and
     * the light target), made for the targets of `composite_serial`. */
    WGPUShaderModule composite_module;
    WGPUBindGroupLayout composite_bind_layout;
    WGPUPipelineLayout composite_pipeline_layout;
    WGPURenderPipeline composite;
    WGPUBindGroup composite_group;
    uint64_t composite_serial;
#endif
} win;

/* ---- Failures ------------------------------------------------------------ */

static _Noreturn void window_fail(const char *format, ...)
    __attribute__((format(printf, 1, 2)));

static _Noreturn void window_fail(const char *format, ...) {
    va_list args;
    va_start(args, format);
    mn_device_fail(true, format, args);
}

#ifdef MN_IMAGES
static _Noreturn void gpu_fail(const char *format, ...)
    __attribute__((format(printf, 1, 2)));

static _Noreturn void gpu_fail(const char *format, ...) {
    va_list args;
    va_start(args, format);
    mn_device_fail(false, format, args);
}
#endif

static WGPUStringView view(const char *text) {
    return (WGPUStringView){text, WGPU_STRLEN};
}

/* ---- Exact pure-u32 32-bit sin/cos for Camera2D uniforms ----------------- */

static uint32_t f32_to_u32(float x) {
    uint32_t b;
    memcpy(&b, &x, sizeof b);
    return b;
}

static float u32_to_f32(uint32_t b) {
    float x;
    memcpy(&x, &b, sizeof x);
    return x;
}

static uint32_t clz32(uint32_t x) {
    uint32_t n = 0;
    if ((x & 0xffff0000u) == 0u) {
        n += 16u;
        x <<= 16u;
    }
    if ((x & 0xff000000u) == 0u) {
        n += 8u;
        x <<= 8u;
    }
    if ((x & 0xf0000000u) == 0u) {
        n += 4u;
        x <<= 4u;
    }
    if ((x & 0xc0000000u) == 0u) {
        n += 2u;
        x <<= 2u;
    }
    if ((x & 0x80000000u) == 0u) {
        n += 1u;
    }
    return n;
}

static void mul32x32(uint32_t a, uint32_t b, uint32_t *hi, uint32_t *lo) {
    uint32_t a0 = a & 0xffffu;
    uint32_t a1 = a >> 16u;
    uint32_t b0 = b & 0xffffu;
    uint32_t b1 = b >> 16u;
    uint32_t p00 = a0 * b0;
    uint32_t p01 = a0 * b1;
    uint32_t p10 = a1 * b0;
    uint32_t p11 = a1 * b1;
    uint32_t mid = (p00 >> 16u) + (p01 & 0xffffu) + (p10 & 0xffffu);
    *lo = (p00 & 0xffffu) | (mid << 16u);
    *hi = p11 + (p01 >> 16u) + (p10 >> 16u) + (mid >> 16u);
}

static uint32_t mulhi_u32(uint32_t a, uint32_t b) {
    uint32_t hi, lo;
    mul32x32(a, b, &hi, &lo);
    return hi + (lo >> 31u);
}

static uint32_t pack_f32_u32(uint32_t sign, int32_t exp, uint32_t sig,
                             uint32_t sticky) {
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

static uint32_t eval_s_minimax(uint32_t uu) {
    uint32_t p = 0x00052f21u;
    p = 0x0099654fu - mulhi_u32(p, uu);
    p = 0x0a335dd6u - mulhi_u32(p, uu);
    p = 0x52aef396u - mulhi_u32(p, uu);
    p = 0xc90fdaa2u - mulhi_u32(p, uu);
    return p;
}

static uint32_t eval_c_minimax(uint32_t uu) {
    uint32_t p = 0x0000d077u;
    p = 0x001e1e7du - mulhi_u32(p, uu);
    p = 0x02aba774u - mulhi_u32(p, uu);
    p = 0x20783e0fu - mulhi_u32(p, uu);
    p = 0x9de9e64eu - mulhi_u32(p, uu);
    p = 0x80000000u - mulhi_u32(p, uu);
    return p;
}

static uint32_t pack_ts(uint32_t sign, uint32_t t_sig, int32_t t_exp,
                        uint32_t s_q31) {
    if (t_sig == 0u) return sign;
    uint32_t hi, lo;
    mul32x32(t_sig, s_q31, &hi, &lo);
    if (hi >= 0x80000000u) {
        return pack_f32_u32(sign, t_exp + 1, hi, lo);
    }
    return pack_f32_u32(sign, t_exp, (hi << 1u) | (lo >> 31u), lo << 1u);
}

static uint32_t pack_c(uint32_t sign, uint32_t c_q31) {
    if (c_q31 >= 0x80000000u) return sign | 0x3f800000u;
    return pack_f32_u32(sign, -1, c_q31 << 1u, 0u);
}

static void mn_u32_sincosf(uint32_t xb, float *out_s, float *out_c) {
    uint32_t sign = xb & 0x80000000u;
    uint32_t ax = xb & 0x7fffffffu;
    if (ax >= 0x7f800000u) {
        *out_s = u32_to_f32(0x7fc00000u);
        *out_c = u32_to_f32(0x7fc00000u);
        return;
    }
    if (ax < 0x39800000u) {
        uint32_t s = ax < 0x00800000u ? sign : xb;
        *out_s = u32_to_f32(s);
        *out_c = u32_to_f32(0x3f800000u);
        return;
    }
    static const uint32_t W[7] = {
        0xa2f9836eu, 0x4e441529u, 0xfc2757d1u, 0xf534ddc0u,
        0xdb629599u, 0x3c439041u, 0xfe5163abu,
    };
    int32_t e = (int32_t)(ax >> 23u) - 127;
    uint32_t m = (ax & 0x007fffffu) | 0x00800000u;
    uint32_t B = e > 25 ? (uint32_t)(e - 25) : 0u;
    uint32_t wi = B >> 5u;
    uint32_t bi = B & 31u;
    if (wi > 3u) wi = 3u;
    uint32_t w0 = W[wi];
    uint32_t w1 = W[wi + 1u];
    uint32_t w2 = W[wi + 2u];
    uint32_t w3 = W[wi + 3u];
    uint32_t c0 = w0, c1 = w1, c2 = w2;
    if (bi != 0u) {
        uint32_t rbi = 32u - bi;
        c0 = (w0 << bi) | (w1 >> rbi);
        c1 = (w1 << bi) | (w2 >> rbi);
        c2 = (w2 << bi) | (w3 >> rbi);
    }
    uint32_t pr2_hi, pr2_lo, pr1_hi, pr1_lo, pr0_hi, pr0_lo;
    mul32x32(m, c2, &pr2_hi, &pr2_lo);
    mul32x32(m, c1, &pr1_hi, &pr1_lo);
    mul32x32(m, c0, &pr0_hi, &pr0_lo);
    uint32_t p0 = pr2_lo;
    uint32_t p1 = pr1_lo + pr2_hi;
    uint32_t cy1 = p1 < pr1_lo ? 1u : 0u;
    uint32_t t_sum = pr0_lo + pr1_hi;
    uint32_t cy2a = t_sum < pr0_lo ? 1u : 0u;
    uint32_t p2 = t_sum + cy1;
    uint32_t cy2b = p2 < t_sum ? 1u : 0u;
    uint32_t p3 = pr0_hi + cy2a + cy2b;
    uint32_t v2 = (p3 << 2u) | (p2 >> 30u);
    uint32_t v1 = (p2 << 2u) | (p1 >> 30u);
    uint32_t v0 = (p1 << 2u) | (p0 >> 30u);
    uint32_t q = 0u, f_hi = 0u, f_lo = 0u;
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
    uint32_t hi = f_hi, lo = f_lo;
    if (f_hi >= 0x80000000u) {
        q = (q + 1u) & 3u;
        t_neg = 1u;
        lo = 0u - f_lo;
        hi = (0u - f_hi) - (f_lo != 0u ? 1u : 0u);
    }
    uint32_t t_hi = hi + (lo >> 31u);
    uint32_t t_sig = 0u;
    int32_t t_exp = -127;
    if (hi != 0u) {
        uint32_t lz = clz32(hi);
        t_sig = lz == 0u ? hi : ((hi << lz) | (lo >> (32u - lz)));
        t_exp = -(int32_t)lz - 1;
    } else if (lo != 0u) {
        uint32_t lz = clz32(lo);
        t_sig = lo << lz;
        t_exp = -(int32_t)lz - 33;
    }
    uint32_t uu = mulhi_u32(t_hi, t_hi);
    uint32_t s_val = eval_s_minimax(uu);
    uint32_t c_val = eval_c_minimax(uu);
    uint32_t qc = (q + 1u) & 3u;
    uint32_t sb, cb;
    if ((q & 1u) == 0u) {
        sb = pack_ts(sign ^ (((q >> 1u) ^ t_neg) << 31u), t_sig, t_exp, s_val);
        cb = pack_c((qc >> 1u) << 31u, c_val);
    } else {
        sb = pack_c(sign ^ ((q >> 1u) << 31u), c_val);
        cb = pack_ts(((qc >> 1u) ^ t_neg) << 31u, t_sig, t_exp, s_val);
    }
    *out_s = u32_to_f32(sb);
    *out_c = u32_to_f32(cb);
}

/* ---- The frame ----------------------------------------------------------- */

/* The WGSL that renders the records of a frame, in pieces: the shape
 * module is every WGSL_ piece in the order of SHAPE_PIECES, and the light
 * module shares the pieces LIGHT_PIECES names. Each record is an instance
 * of four vertices in a strip: the smallest upright rectangle of physical
 * pixels that holds its projected shape, one pixel larger on every side and
 * clamped to the viewport, or the oriented quadrilateral around it.
 * `fs` implements Filter::Crisp with strict unfused arithmetic (`mn_z`
 * barrier). `fs_smooth` implements Filter::Pixel and Filter::Smooth with
 * pixel-space analytic coverage and premultiplied 2x2 storage-buffer
 * filtering. */
static const char *const WGSL_UNIFORM =
    "struct U {\n"
    "  inv_px: vec2<f32>,\n"
    "  fwd_px: vec2<f32>,\n"
    "  origin_px: vec2<f32>,\n"
    "  cam_pos: vec2<f32>,\n"
    "  cs: vec2<f32>,\n"
    "  vp_lo_px: vec2<f32>,\n"
    "  vp_hi_px: vec2<f32>,\n"
    "  pixels: vec2<f32>,\n"
    "  flags: u32,\n"
    "  _pad0: u32,\n"
    "  _pad1: u32,\n"
    "  _pad2: u32,\n"
    "};\n"
    "@group(0) @binding(0) var<uniform> u: U;\n";

/* The font and the pictures, which only shapes bind. */
static const char *const WGSL_SHAPE_BINDINGS =
#ifdef MN_TEXT
    "@group(0) @binding(1) var<uniform> font: array<vec4<u32>, " FONT_COUNT(MN_FONT_GLYPHS) ">;\n"
#endif
#ifdef MN_IMAGES
    "struct ImageInfo {\n"
    "  width: u32,\n"
    "  cell_w: u32,\n"
    "  cell_h: u32,\n"
    "  columns: u32,\n"
    "  frames: u32,\n"
    "  offset: u32,\n"
    "  pad0: u32,\n"
    "  pad1: u32,\n"
    "};\n"
    "@group(0) @binding(2) var<storage, read> texels: array<u32>;\n"
    "@group(0) @binding(3) var<storage, read> images: array<ImageInfo>;\n"
#endif
    "";

/* The barrier's zeros, the record a fragment sees, and the tests of a
 * number's bits. */
static const char *const WGSL_COMMON =
    "@group(0) @binding(4) var<storage, read> mn_z: array<u32, 2>;\n"
    "\n"
    "struct V {\n"
    "  @builtin(position) pos: vec4<f32>,\n"
    "  @location(0) @interpolate(flat) a: vec4<u32>,\n"
    "  @location(1) @interpolate(flat) b: vec4<u32>,\n"
    "  @location(2) @interpolate(flat) cs: vec2<f32>,\n"
#ifdef MN_GRADIENTS
    "  @location(3) @interpolate(flat) stop: u32,\n"
#endif
    "};\n"
    "\n"
    "fn is_nan(bits: u32) -> bool {\n"
    "  return (bits & 0x7f800000u) == 0x7f800000u && (bits & 0x007fffffu) != 0u;\n"
    "}\n"
    "\n"
    "fn is_nonfinite(bits: u32) -> bool {\n"
    "  return (bits & 0x7f800000u) == 0x7f800000u;\n"
    "}\n"
    "\n";

/* `*`, `+` and `-` behind the `mn_z` barrier: each rounded on its own,
 * never fused or rearranged. */
static const char *const WGSL_BARRIER =
    "fn mul(x: f32, y: f32) -> f32 {\n"
    "  let a = bitcast<f32>(bitcast<u32>(x) ^ mn_z[0]);\n"
    "  let b = bitcast<f32>(bitcast<u32>(y) ^ mn_z[1]);\n"
    "  return bitcast<f32>(bitcast<u32>(a * b) ^ (mn_z[0] ^ mn_z[1]));\n"
    "}\n"
    "\n"
    "fn add(x: f32, y: f32) -> f32 {\n"
    "  let a = bitcast<f32>(bitcast<u32>(x) ^ mn_z[0]);\n"
    "  let b = bitcast<f32>(bitcast<u32>(y) ^ mn_z[1]);\n"
    "  return bitcast<f32>(bitcast<u32>(a + b) ^ (mn_z[0] ^ mn_z[1]));\n"
    "}\n"
    "\n"
    "fn sub(x: f32, y: f32) -> f32 {\n"
    "  let a = bitcast<f32>(bitcast<u32>(x) ^ mn_z[0]);\n"
    "  let b = bitcast<f32>(bitcast<u32>(y) ^ mn_z[1]);\n"
    "  return bitcast<f32>(bitcast<u32>(a - b) ^ (mn_z[0] ^ mn_z[1]));\n"
    "}\n"
    "\n";

/* The helpers of `vs`. */
static const char *const WGSL_VS_HELPERS =
    "struct U32Pair {\n"
    "  hi: u32,\n"
    "  lo: u32,\n"
    "};\n"
    "struct U32SinCos {\n"
    "  s: u32,\n"
    "  c: u32,\n"
    "};\n"
    "struct U32Red {\n"
    "  q: u32,\n"
    "  t_neg: u32,\n"
    "  t_hi: u32,\n"
    "  t_sig: u32,\n"
    "  t_exp: i32,\n"
    "};\n"
    "\n"
    "fn mul32x32(a: u32, b: u32) -> U32Pair {\n"
    "  let a0 = a & 0xffffu;\n"
    "  let a1 = a >> 16u;\n"
    "  let b0 = b & 0xffffu;\n"
    "  let b1 = b >> 16u;\n"
    "  let p00 = a0 * b0;\n"
    "  let p01 = a0 * b1;\n"
    "  let p10 = a1 * b0;\n"
    "  let p11 = a1 * b1;\n"
    "  let mid = (p00 >> 16u) + (p01 & 0xffffu) + (p10 & 0xffffu);\n"
    "  let lo = (p00 & 0xffffu) | (mid << 16u);\n"
    "  let hi = p11 + (p01 >> 16u) + (p10 >> 16u) + (mid >> 16u);\n"
    "  return U32Pair(hi, lo);\n"
    "}\n"
    "\n"
    "fn mulhi_u32(a: u32, b: u32) -> u32 {\n"
    "  let p = mul32x32(a, b);\n"
    "  return p.hi + (p.lo >> 31u);\n"
    "}\n"
    "\n"
    "fn pack_f32_u32(sign: u32, exp_in: i32, sig: u32, sticky: u32) -> u32 {\n"
    "  var exp = exp_in;\n"
    "  var mant = sig >> 8u;\n"
    "  let rem = sig & 0xffu;\n"
    "  if (rem > 0x80u || (rem == 0x80u && (sticky != 0u || (mant & 1u) != 0u))) {\n"
    "    mant = mant + 1u;\n"
    "    if (mant == 0x01000000u) {\n"
    "      mant = 0x00800000u;\n"
    "      exp = exp + 1;\n"
    "    }\n"
    "  }\n"
    "  let bexp = exp + 127;\n"
    "  if (bexp >= 255) {\n"
    "    return sign | 0x7f800000u;\n"
    "  }\n"
    "  if (bexp <= 0) {\n"
    "    return sign;\n"
    "  }\n"
    "  return sign | (u32(bexp) << 23u) | (mant & 0x007fffffu);\n"
    "}\n"
    "\n"
    "fn reduce_pio2_u32(ax: u32) -> U32Red {\n"
    "  let W0 = 0xa2f9836eu;\n"
    "  let W1 = 0x4e441529u;\n"
    "  let W2 = 0xfc2757d1u;\n"
    "  let W3 = 0xf534ddc0u;\n"
    "  let W4 = 0xdb629599u;\n"
    "  let W5 = 0x3c439041u;\n"
    "  let W6 = 0xfe5163abu;\n"
    "  let e = i32(ax >> 23u) - 127;\n"
    "  let m = (ax & 0x007fffffu) | 0x00800000u;\n"
    "  let B = select(0u, u32(e - 25), e > 25);\n"
    "  let wi = B >> 5u;\n"
    "  let bi = B & 31u;\n"
    "  let w0 = select(select(select(W3, W2, wi == 2u), W1, wi == 1u), W0, wi == 0u);\n"
    "  let w1 = select(select(select(W4, W3, wi == 2u), W2, wi == 1u), W1, wi == 0u);\n"
    "  let w2 = select(select(select(W5, W4, wi == 2u), W3, wi == 1u), W2, wi == 0u);\n"
    "  let w3 = select(select(select(W6, W5, wi == 2u), W4, wi == 1u), W3, wi == 0u);\n"
    "  var c0 = w0;\n"
    "  var c1 = w1;\n"
    "  var c2 = w2;\n"
    "  if (bi != 0u) {\n"
    "    let rbi = 32u - bi;\n"
    "    c0 = (w0 << bi) | (w1 >> rbi);\n"
    "    c1 = (w1 << bi) | (w2 >> rbi);\n"
    "    c2 = (w2 << bi) | (w3 >> rbi);\n"
    "  }\n"
    "  let pr2 = mul32x32(m, c2);\n"
    "  let pr1 = mul32x32(m, c1);\n"
    "  let pr0 = mul32x32(m, c0);\n"
    "  let p0 = pr2.lo;\n"
    "  let p1 = pr1.lo + pr2.hi;\n"
    "  let cy1 = select(0u, 1u, p1 < pr1.lo);\n"
    "  let t_sum = pr0.lo + pr1.hi;\n"
    "  let cy2a = select(0u, 1u, t_sum < pr0.lo);\n"
    "  let p2 = t_sum + cy1;\n"
    "  let cy2b = select(0u, 1u, p2 < t_sum);\n"
    "  let p3 = pr0.hi + cy2a + cy2b;\n"
    "  let v2 = (p3 << 2u) | (p2 >> 30u);\n"
    "  let v1 = (p2 << 2u) | (p1 >> 30u);\n"
    "  let v0 = (p1 << 2u) | (p0 >> 30u);\n"
    "  var q = 0u;\n"
    "  var f_hi = 0u;\n"
    "  var f_lo = 0u;\n"
    "  if (e >= 25) {\n"
    "    q = v2 & 3u;\n"
    "    f_hi = v1;\n"
    "    f_lo = v0;\n"
    "  } else {\n"
    "    let s = u32(25 - e);\n"
    "    if (s < 32u) {\n"
    "      let rs = 32u - s;\n"
    "      q = (v2 >> s) & 3u;\n"
    "      f_hi = (v2 << rs) | (v1 >> s);\n"
    "      f_lo = (v1 << rs) | (v0 >> s);\n"
    "    } else {\n"
    "      let s2 = s - 32u;\n"
    "      q = 0u;\n"
    "      if (s2 == 0u) {\n"
    "        f_hi = v2;\n"
    "        f_lo = v1;\n"
    "      } else {\n"
    "        let rs2 = 32u - s2;\n"
    "        f_hi = v2 >> s2;\n"
    "        f_lo = (v2 << rs2) | (v1 >> s2);\n"
    "      }\n"
    "    }\n"
    "  }\n"
    "  var t_neg = 0u;\n"
    "  var hi = f_hi;\n"
    "  var lo = f_lo;\n"
    "  if (f_hi >= 0x80000000u) {\n"
    "    q = (q + 1u) & 3u;\n"
    "    t_neg = 1u;\n"
    "    lo = 0u - f_lo;\n"
    "    hi = (0u - f_hi) - select(0u, 1u, f_lo != 0u);\n"
    "  }\n"
    "  let t_hi = hi + (lo >> 31u);\n"
    "  var t_sig = 0u;\n"
    "  var t_exp = -127;\n"
    "  if (hi != 0u) {\n"
    "    let lz = countLeadingZeros(hi);\n"
    "    if (lz == 0u) {\n"
    "      t_sig = hi;\n"
    "    } else {\n"
    "      t_sig = (hi << lz) | (lo >> (32u - lz));\n"
    "    }\n"
    "    t_exp = -i32(lz) - 1;\n"
    "  } else if (lo != 0u) {\n"
    "    let lz = countLeadingZeros(lo);\n"
    "    t_sig = lo << lz;\n"
    "    t_exp = -i32(lz) - 33;\n"
    "  }\n"
    "  return U32Red(q, t_neg, t_hi, t_sig, t_exp);\n"
    "}\n"
    "\n"
    "fn eval_S_minimax(uu: u32) -> u32 {\n"
    "  var p = 0x00052f21u;\n"
    "  p = 0x0099654fu - mulhi_u32(p, uu);\n"
    "  p = 0x0a335dd6u - mulhi_u32(p, uu);\n"
    "  p = 0x52aef396u - mulhi_u32(p, uu);\n"
    "  p = 0xc90fdaa2u - mulhi_u32(p, uu);\n"
    "  return p;\n"
    "}\n"
    "\n"
    "fn eval_C_minimax(uu: u32) -> u32 {\n"
    "  var p = 0x0000d077u;\n"
    "  p = 0x001e1e7du - mulhi_u32(p, uu);\n"
    "  p = 0x02aba774u - mulhi_u32(p, uu);\n"
    "  p = 0x20783e0fu - mulhi_u32(p, uu);\n"
    "  p = 0x9de9e64eu - mulhi_u32(p, uu);\n"
    "  p = 0x80000000u - mulhi_u32(p, uu);\n"
    "  return p;\n"
    "}\n"
    "\n"
    "fn pack_ts(sign: u32, t_sig: u32, t_exp: i32, S_q31: u32) -> u32 {\n"
    "  if (t_sig == 0u) {\n"
    "    return sign;\n"
    "  }\n"
    "  let prod = mul32x32(t_sig, S_q31);\n"
    "  if (prod.hi >= 0x80000000u) {\n"
    "    return pack_f32_u32(sign, t_exp + 1, prod.hi, prod.lo);\n"
    "  }\n"
    "  return pack_f32_u32(sign, t_exp, (prod.hi << 1u) | (prod.lo >> 31u), prod.lo << 1u);\n"
    "}\n"
    "\n"
    "fn pack_c(sign: u32, C_q31: u32) -> u32 {\n"
    "  if (C_q31 >= 0x80000000u) {\n"
    "    return sign | 0x3f800000u;\n"
    "  }\n"
    "  return pack_f32_u32(sign, -1, C_q31 << 1u, 0u);\n"
    "}\n"
    "\n"
    "fn u32_sincosf(xb: u32) -> U32SinCos {\n"
    "  let sign = xb & 0x80000000u;\n"
    "  let ax = xb & 0x7fffffffu;\n"
    "  if (ax >= 0x7f800000u) {\n"
    "    return U32SinCos(0x7fc00000u, 0x7fc00000u);\n"
    "  }\n"
    "  if (ax < 0x39800000u) {\n"
    "    let s = select(xb, sign, ax < 0x00800000u);\n"
    "    return U32SinCos(s, 0x3f800000u);\n"
    "  }\n"
    "  let r = reduce_pio2_u32(ax);\n"
    "  let uu = mulhi_u32(r.t_hi, r.t_hi);\n"
    "  let S_val = eval_S_minimax(uu);\n"
    "  let C_val = eval_C_minimax(uu);\n"
    "  let q = r.q;\n"
    "  let qc = (q + 1u) & 3u;\n"
    "  if ((q & 1u) == 0u) {\n"
    "    let s = pack_ts(sign ^ (((q >> 1u) ^ r.t_neg) << 31u), r.t_sig, r.t_exp, S_val);\n"
    "    let c = pack_c((qc >> 1u) << 31u, C_val);\n"
    "    return U32SinCos(s, c);\n"
    "  }\n"
    "  let s = pack_c(sign ^ ((q >> 1u) << 31u), C_val);\n"
    "  let c = pack_ts(((qc >> 1u) ^ r.t_neg) << 31u, r.t_sig, r.t_exp, S_val);\n"
    "  return U32SinCos(s, c);\n"
    "}\n"
    "\n"
    "fn inv_rotate(p: vec2<f32>, pivot: vec2<f32>, cs: vec2<f32>) -> vec2<f32> {\n"
    "  let dx = sub(p.x, pivot.x);\n"
    "  let dy = sub(p.y, pivot.y);\n"
    "  let rx = add(mul(dx, cs.x), mul(dy, cs.y));\n"
    "  let ry = sub(mul(dy, cs.x), mul(dx, cs.y));\n"
    "  return vec2<f32>(add(pivot.x, rx), add(pivot.y, ry));\n"
    "}\n"
    "\n"
    "fn fwd_pt(pt: vec2<f32>) -> vec2<f32> {\n"
    "  if ((u.flags & 2u) == 0u) {\n"
    "    return u.origin_px + pt * u.fwd_px;\n"
    "  }\n"
    "  let d = pt - u.cam_pos;\n"
    "  var r = d;\n"
    "  if ((u.flags & 4u) != 0u) {\n"
    "    r = vec2<f32>(d.x * u.cs.x + d.y * u.cs.y, -d.x * u.cs.y + d.y * u.cs.x);\n"
    "  }\n"
    "  return u.origin_px + r * u.fwd_px;\n"
    "}\n"
    "\n"
    "fn inv_pt_smooth(p: vec2<f32>) -> vec2<f32> {\n"
    "  if ((u.flags & 1u) != 0u) {\n"
    "    return p * u.inv_px;\n"
    "  }\n"
    "  let uv = (p - u.origin_px) * u.inv_px;\n"
    "  if ((u.flags & 2u) == 0u) {\n"
    "    return uv;\n"
    "  }\n"
    "  if ((u.flags & 4u) != 0u) {\n"
    "    return vec2<f32>(\n"
    "      u.cam_pos.x + (uv.x * u.cs.x - uv.y * u.cs.y),\n"
    "      u.cam_pos.y + (uv.x * u.cs.y + uv.y * u.cs.x)\n"
    "    );\n"
    "  }\n"
    "  return u.cam_pos + uv;\n"
    "}\n"
    "\n"
    "fn quad_corner_ok(k: vec2<f32>) -> bool {\n"
    "  if (is_nonfinite(bitcast<u32>(k.x)) || is_nonfinite(bitcast<u32>(k.y))) {\n"
    "    return false;\n"
    "  }\n"
    "  let far_lo = u.vp_lo_px - vec2<f32>(65536.0, 65536.0);\n"
    "  let far_hi = u.vp_hi_px + vec2<f32>(65536.0, 65536.0);\n"
    "  return k.x >= far_lo.x && k.y >= far_lo.y && k.x <= far_hi.x && k.y <= far_hi.y;\n"
    "}\n"
    "\n";

/* `vs` up to its cases of glyphs and images. */
static const char *const WGSL_VS_HEAD =
    "@vertex\n"
    "fn vs(@builtin(vertex_index) vi: u32, @location(0) a: vec4<u32>,\n"
#ifdef MN_GRADIENTS
    "      @location(1) b: vec4<u32>, @location(2) c: vec4<u32>,\n"
    "      @location(3) d: vec4<u32>) -> V {\n"
#else
    "      @location(1) b: vec4<u32>) -> V {\n"
#endif
    "  let kind = a.x & 0xffu;\n"
    "  let paint = (a.x >> 8u) & 3u;\n"
    "  let stop_in_n5 = paint != 0u && kind != 4u && kind != 12u;\n"
    "  let p = array<f32, 6>(bitcast<f32>(a.y), bitcast<f32>(a.z), bitcast<f32>(a.w),\n"
    "                        bitcast<f32>(b.x), bitcast<f32>(b.y), bitcast<f32>(b.z));\n"
    "  let six_nan = is_nan(a.y) || is_nan(a.z) || is_nan(a.w) || is_nan(b.x) ||\n"
    "    is_nan(b.y) || (is_nan(b.z) && !stop_in_n5);\n"
    "  var shown = kind >= 1u && kind <= 4u && !six_nan;\n"
    "  var lo = vec2<f32>(0.0, 0.0);\n"
    "  var hi = vec2<f32>(0.0, 0.0);\n"
    "  var cs = vec2<f32>(1.0, 0.0);\n"
    "  var quad = false;\n"
    "  var qc = vec2<f32>(0.0, 0.0);\n"
    "  var qu = vec2<f32>(1.0, 0.0);\n"
    "  var qe = vec2<f32>(0.0, 0.0);\n"
    "  switch kind {\n"
    "    case 1u: {\n"
    "      shown = shown && p[2] > 0.0 && p[3] > 0.0;\n"
    "      lo = vec2<f32>(p[0], p[1]);\n"
    "      hi = vec2<f32>(p[0] + p[2], p[1] + p[3]);\n"
    "    }\n"
    "    case 2u: {\n"
    "      shown = shown && p[2] > 0.0;\n"
    "      lo = vec2<f32>(p[0] - p[2], p[1] - p[2]);\n"
    "      hi = vec2<f32>(p[0] + p[2], p[1] + p[2]);\n"
    "    }\n"
    "    case 3u, 12u: {\n"
    "      var h = p[4] * 0.5;\n"
    "      if (kind == 3u) {\n"
    "        shown = shown && p[4] > 0.0;\n"
    "      } else {\n"
    "        shown = !six_nan && p[4] >= 0.0 && p[5] >= 0.0 && (p[4] > 0.0 || p[5] > 0.0);\n"
    "        h = max(p[4], p[5]) * 0.5;\n"
    "      }\n"
    "      lo = vec2<f32>(min(p[0], p[2]) - h, min(p[1], p[3]) - h);\n"
    "      hi = vec2<f32>(max(p[0], p[2]) + h, max(p[1], p[3]) + h);\n"
    "      let d = vec2<f32>(p[2] - p[0], p[3] - p[1]);\n"
    "      let l = length(d);\n"
    "      if (l > 0.0) {\n"
    "        quad = true;\n"
    "        qc = vec2<f32>(p[0] + d.x * 0.5, p[1] + d.y * 0.5);\n"
    "        qu = d / l;\n"
    "        qe = vec2<f32>(l * 0.5 + h, h);\n"
    "      }\n"
    "    }\n"
    "    case 4u: {\n"
    "      lo = vec2<f32>(min(min(p[0], p[2]), p[4]), min(min(p[1], p[3]), p[5]));\n"
    "      hi = vec2<f32>(max(max(p[0], p[2]), p[4]), max(max(p[1], p[3]), p[5]));\n"
    "      let t0 = vec2<f32>(p[0], p[1]);\n"
    "      let t1 = vec2<f32>(p[2], p[3]);\n"
    "      let t2 = vec2<f32>(p[4], p[5]);\n"
    "      let l0 = dot(t1 - t0, t1 - t0);\n"
    "      let l1 = dot(t2 - t1, t2 - t1);\n"
    "      let l2 = dot(t0 - t2, t0 - t2);\n"
    "      var ea = t0;\n"
    "      var eb = t1;\n"
    "      var ec = t2;\n"
    "      if (l1 >= l0 && l1 >= l2) {\n"
    "        ea = t1;\n"
    "        eb = t2;\n"
    "        ec = t0;\n"
    "      } else if (l2 >= l0 && l2 >= l1) {\n"
    "        ea = t2;\n"
    "        eb = t0;\n"
    "        ec = t1;\n"
    "      }\n"
    "      let d = eb - ea;\n"
    "      let l = length(d);\n"
    "      if (l > 0.0) {\n"
    "        let tu = d / l;\n"
    "        let tn = vec2<f32>(-tu.y, tu.x);\n"
    "        let th = dot(ec - ea, tn);\n"
    "        if (th != 0.0) {\n"
    "          quad = true;\n"
    "          qu = tu;\n"
    "          qc = ea + tu * (l * 0.5) + tn * (th * 0.5);\n"
    "          qe = vec2<f32>(l * 0.5, abs(th) * 0.5);\n"
    "        }\n"
    "      }\n"
    "    }\n"
    "    case 10u, 11u: {\n"
    "      shown = !(is_nan(a.y) || is_nan(a.z) || is_nan(a.w) || is_nan(b.x) || is_nan(b.y)) &&\n"
    "        p[2] > 0.0 && p[3] > 0.0 &&\n"
    "        (kind == 10u || (b.y & 0x7f800000u) != 0x7f800000u);\n"
    "      var s = 0.0;\n"
    "      var cc = 1.0;\n"
    "      if (kind == 11u && (b.y & 0x7f800000u) != 0u) {\n"
    "        let sc = u32_sincosf(b.y);\n"
    "        s = bitcast<f32>(sc.s);\n"
    "        cc = bitcast<f32>(sc.c);\n"
    "        cs = vec2<f32>(cc, s);\n"
    "      }\n"
    "      let ex = abs(cc) * p[2] + abs(s) * p[3];\n"
    "      let ey = abs(s) * p[2] + abs(cc) * p[3];\n"
    "      lo = vec2<f32>(p[0] - ex, p[1] - ey);\n"
    "      hi = vec2<f32>(p[0] + ex, p[1] + ey);\n"
    "      quad = true;\n"
    "      qc = vec2<f32>(p[0], p[1]);\n"
    "      qu = vec2<f32>(cc, s);\n"
    "      qe = vec2<f32>(p[2], p[3]);\n"
    "    }\n";

/* The cases of `vs` for glyphs and images. */
static const char *const WGSL_VS_TEXT_IMAGE =
#ifdef MN_TEXT
    "    case 6u: {\n"
    "      shown = !(is_nan(a.y) || is_nan(a.z) || is_nan(a.w)) && p[2] > 0.0;\n"
    "      let c0 = i32(b.y);\n"
    "      let r0 = i32(b.z);\n"
    "      lo = vec2<f32>(text_edge(p[0], c0, p[2]), text_edge(p[1], r0, p[2]));\n"
    "      hi = vec2<f32>(text_edge(p[0], c0 + 6, p[2]), text_edge(p[1], r0 + 12, p[2]));\n"
    "    }\n"
#endif
#ifdef MN_IMAGES
    "    case 7u, 8u: {\n"
    "      let id = b.x & 0xffffu;\n"
    "      let angle_ok = kind == 7u || (b.z & 0x7f800000u) != 0x7f800000u;\n"
    "      if (angle_ok && !(is_nan(a.y) || is_nan(a.z) || is_nan(a.w)) && p[2] > 0.0 &&\n"
    "          id > 0u && id < arrayLength(&images)) {\n"
    "        let info = images[id];\n"
    "        if (b.y < info.frames && info.cell_w > 0u && info.cell_h > 0u) {\n"
    "          let sw = (b.x & 0x40000u) != 0u;\n"
    "          let gw = select(info.cell_w, info.cell_h, sw);\n"
    "          let gh = select(info.cell_h, info.cell_w, sw);\n"
    "          shown = true;\n"
    "          if (kind == 7u || (b.z & 0x7f800000u) == 0u) {\n"
    "            lo = vec2<f32>(image_edge(p[0], 0u, p[2]), image_edge(p[1], 0u, p[2]));\n"
    "            hi = vec2<f32>(image_edge(p[0], gw, p[2]),\n"
    "                           image_edge(p[1], gh, p[2]));\n"
    "          } else {\n"
    "            let sc = u32_sincosf(b.z);\n"
    "            let s = bitcast<f32>(sc.s);\n"
    "            let cc = bitcast<f32>(sc.c);\n"
    "            cs = vec2<f32>(cc, s);\n"
    "            let bw = mul(f32(gw), p[2]);\n"
    "            let bh = mul(f32(gh), p[2]);\n"
    "            let rx = mul(bw, 0.5);\n"
    "            let ry = mul(bh, 0.5);\n"
    "            let cx = add(p[0], rx);\n"
    "            let cy = add(p[1], ry);\n"
    "            let ex = abs(cc) * rx + abs(s) * ry;\n"
    "            let ey = abs(s) * rx + abs(cc) * ry;\n"
    "            lo = vec2<f32>(cx - ex, cy - ey);\n"
    "            hi = vec2<f32>(cx + ex, cy + ey);\n"
    "            quad = true;\n"
    "            qc = vec2<f32>(cx, cy);\n"
    "            qu = vec2<f32>(cc, s);\n"
    "            qe = vec2<f32>(rx, ry);\n"
    "          }\n"
    "        }\n"
    "      }\n"
    "    }\n"
#endif
    "";

/* The rest of `vs`, and the edge test of triangles. */
static const char *const WGSL_VS_TAIL =
    "    case 9u: {\n"
    "      shown = !(is_nan(a.y) || is_nan(a.z) || is_nan(a.w) || is_nan(b.x)) &&\n"
    "        (b.y & 0x7f800000u) != 0x7f800000u && p[2] > 0.0 && p[3] > 0.0;\n"
    "      if (shown) {\n"
    "        if ((b.y & 0x7f800000u) == 0u) {\n"
    "          lo = vec2<f32>(p[0], p[1]);\n"
    "          hi = vec2<f32>(p[0] + p[2], p[1] + p[3]);\n"
    "        } else {\n"
    "          let sc = u32_sincosf(b.y);\n"
    "          let s = bitcast<f32>(sc.s);\n"
    "          let cc = bitcast<f32>(sc.c);\n"
    "          cs = vec2<f32>(cc, s);\n"
    "          let rx = mul(p[2], 0.5);\n"
    "          let ry = mul(p[3], 0.5);\n"
    "          let cx = add(p[0], rx);\n"
    "          let cy = add(p[1], ry);\n"
    "          let ex = abs(cc) * rx + abs(s) * ry;\n"
    "          let ey = abs(s) * rx + abs(cc) * ry;\n"
    "          lo = vec2<f32>(cx - ex, cy - ey);\n"
    "          hi = vec2<f32>(cx + ex, cy + ey);\n"
    "          quad = true;\n"
    "          qc = vec2<f32>(cx, cy);\n"
    "          qu = vec2<f32>(cc, s);\n"
    "          qe = vec2<f32>(rx, ry);\n"
    "        }\n"
    "      }\n"
    "    }\n"
    "    default: {\n"
    "    }\n"
    "  }\n"
    "  if ((u.flags & 8u) != 0u) {\n"
    "    shown = false;\n"
    "  }\n"
    "  var plo = u.vp_lo_px;\n"
    "  var phi = u.vp_hi_px;\n"
    "  var corner = vec2<f32>(0.0, 0.0);\n"
    "  var placed = false;\n"
    "  if (shown && quad) {\n"
    "    let m = 1.5 * max(u.inv_px.x, u.inv_px.y);\n"
    "    let qn = vec2<f32>(-qu.y, qu.x);\n"
    "    let ax = qu * (qe.x + m);\n"
    "    let ay = qn * (qe.y + m);\n"
    "    let k0 = fwd_pt(qc - ax - ay);\n"
    "    let k1 = fwd_pt(qc + ax - ay);\n"
    "    let k2 = fwd_pt(qc - ax + ay);\n"
    "    let k3 = fwd_pt(qc + ax + ay);\n"
    "    placed = quad_corner_ok(k0) && quad_corner_ok(k1) && quad_corner_ok(k2) &&\n"
    "      quad_corner_ok(k3);\n"
    "    corner = select(select(k0, k1, vi == 1u), select(k2, k3, vi == 3u), vi >= 2u);\n"
    "  }\n"
    "  if (shown && !placed) {\n"
    "    if ((u.flags & 4u) == 0u) {\n"
    "      let p_lo = fwd_pt(lo);\n"
    "      let p_hi = fwd_pt(hi);\n"
    "      if (!is_nan(bitcast<u32>(p_lo.x))) {\n"
    "        plo.x = clamp(floor(p_lo.x) - 1.0, u.vp_lo_px.x, u.vp_hi_px.x);\n"
    "      }\n"
    "      if (!is_nan(bitcast<u32>(p_lo.y))) {\n"
    "        plo.y = clamp(floor(p_lo.y) - 1.0, u.vp_lo_px.y, u.vp_hi_px.y);\n"
    "      }\n"
    "      if (!is_nan(bitcast<u32>(p_hi.x))) {\n"
    "        phi.x = clamp(ceil(p_hi.x) + 1.0, u.vp_lo_px.x, u.vp_hi_px.x);\n"
    "      }\n"
    "      if (!is_nan(bitcast<u32>(p_hi.y))) {\n"
    "        phi.y = clamp(ceil(p_hi.y) + 1.0, u.vp_lo_px.y, u.vp_hi_px.y);\n"
    "      }\n"
    "    } else {\n"
    "      let bad = is_nonfinite(bitcast<u32>(lo.x)) || is_nonfinite(bitcast<u32>(lo.y)) ||\n"
    "                is_nonfinite(bitcast<u32>(hi.x)) || is_nonfinite(bitcast<u32>(hi.y));\n"
    "      if (!bad) {\n"
    "        let c00 = fwd_pt(vec2<f32>(lo.x, lo.y));\n"
    "        let c10 = fwd_pt(vec2<f32>(hi.x, lo.y));\n"
    "        let c01 = fwd_pt(vec2<f32>(lo.x, hi.y));\n"
    "        let c11 = fwd_pt(vec2<f32>(hi.x, hi.y));\n"
    "        let mn = min(min(c00, c10), min(c01, c11));\n"
    "        let mx = max(max(c00, c10), max(c01, c11));\n"
    "        if (!is_nan(bitcast<u32>(mn.x))) {\n"
    "          plo.x = clamp(floor(mn.x) - 1.0, u.vp_lo_px.x, u.vp_hi_px.x);\n"
    "        }\n"
    "        if (!is_nan(bitcast<u32>(mn.y))) {\n"
    "          plo.y = clamp(floor(mn.y) - 1.0, u.vp_lo_px.y, u.vp_hi_px.y);\n"
    "        }\n"
    "        if (!is_nan(bitcast<u32>(mx.x))) {\n"
    "          phi.x = clamp(ceil(mx.x) + 1.0, u.vp_lo_px.x, u.vp_hi_px.x);\n"
    "        }\n"
    "        if (!is_nan(bitcast<u32>(mx.y))) {\n"
    "          phi.y = clamp(ceil(mx.y) + 1.0, u.vp_lo_px.y, u.vp_hi_px.y);\n"
    "        }\n"
    "      }\n"
    "    }\n"
    "  }\n"
    "  let k = vec2<bool>(vi == 1u || vi == 3u, vi == 2u || vi == 3u);\n"
    "  var px = select(plo, phi, k);\n"
    "  if (placed) {\n"
    "    px = corner;\n"
    "  }\n"
    "  var o: V;\n"
    "  o.pos = vec4<f32>(px.x * 2.0 / u.pixels.x - 1.0, 1.0 - px.y * 2.0 / u.pixels.y, 0.0, 1.0);\n"
    "  if (!shown) {\n"
    "    o.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);\n"
    "  }\n"
    "  o.a = a;\n"
    "  o.b = b;\n"
    "  o.cs = cs;\n"
#ifdef MN_GRADIENTS
    "  o.stop = select(b.z, d.w, kind == 4u || kind == 12u);\n"
#endif
    "  return o;\n"
    "}\n"
    "\n"
    "fn on_edge_counts(d: vec2<f32>) -> bool {\n"
    "  return d.y < 0.0 || (d.y == 0.0 && d.x > 0.0);\n"
    "}\n"
    "\n"
    "fn edge(a: vec2<f32>, b: vec2<f32>, c: vec2<f32>) -> bool {\n"
    "  var e: f32;\n"
    "  if (b.x < a.x || (b.x == a.x && b.y < a.y)) {\n"
    "    let d = a - b;\n"
    "    let q = c - b;\n"
    "    e = -(mul(d.x, q.y) - mul(d.y, q.x));\n"
    "  } else {\n"
    "    let d = b - a;\n"
    "    let q = c - a;\n"
    "    e = mul(d.x, q.y) - mul(d.y, q.x);\n"
    "  }\n"
    "  return e > 0.0 || (e == 0.0 && on_edge_counts(b - a));\n"
    "}\n"
    "\n";

/* The helpers of glyphs, images and smoothed triangles laid over. */
static const char *const WGSL_SHAPE_HELPERS =
#ifdef MN_TEXT
    "fn text_edge(o: f32, i: i32, s: f32) -> f32 {\n"
    "  return o + mul(f32(i), s);\n"
    "}\n"
    "\n"
    "fn text_locate(o: f32, s: f32, p: f32, lo: i32, hi: i32) -> i32 {\n"
    "  let guess = clamp(floor((p - o) / s), f32(lo - 1), f32(hi));\n"
    "  var e = clamp(i32(guess), lo - 1, hi);\n"
    "  for (var step = lo; step <= hi; step = step + 1) {\n"
    "    if (e >= lo && text_edge(o, e, s) > p) {\n"
    "      e = e - 1;\n"
    "    } else if (e < hi && text_edge(o, e + 1, s) <= p) {\n"
    "      e = e + 1;\n"
    "    } else {\n"
    "      break;\n"
    "    }\n"
    "  }\n"
    "  return e;\n"
    "}\n"
    "\n"
    "fn font_sample(glyph: u32, col: i32, row: i32) -> f32 {\n"
    "  if (col < 0 || col >= 6 || row < 0 || row >= 12) {\n"
    "    return 0.0;\n"
    "  }\n"
    "  let j = u32(col);\n"
    "  let r = u32(row);\n"
    "  let word = font[glyph][r >> 2u];\n"
    "  return select(0.0, 1.0, ((word >> ((r & 3u) * 6u + j)) & 1u) != 0u);\n"
    "}\n"
    "\n"
#endif
#ifdef MN_IMAGES
    "fn image_edge(o: f32, i: u32, s: f32) -> f32 {\n"
    "  return add(o, mul(f32(i), s));\n"
    "}\n"
    "\n"
    "fn image_locate(o: f32, s: f32, p: f32, n: u32) -> i32 {\n"
    "  if (p < image_edge(o, 0u, s) || !(p < image_edge(o, n, s))) {\n"
    "    return -1;\n"
    "  }\n"
    "  let guess = clamp(floor((p - o) / s), 0.0, f32(n - 1u));\n"
    "  var e = clamp(i32(guess), 0, i32(n) - 1);\n"
    "  for (var k = 0; k < 4; k = k + 1) {\n"
    "    if (e > 0 && image_edge(o, u32(e), s) > p) {\n"
    "      e = e - 1;\n"
    "    } else if (e + 1 < i32(n) && image_edge(o, u32(e + 1), s) <= p) {\n"
    "      e = e + 1;\n"
    "    } else {\n"
    "      break;\n"
    "    }\n"
    "  }\n"
    "  if (image_edge(o, u32(e), s) <= p && p < image_edge(o, u32(e + 1), s)) {\n"
    "    return e;\n"
    "  }\n"
    "  var a = 0u;\n"
    "  var b = n;\n"
    "  for (var k = 0; k < 14; k = k + 1) {\n"
    "    if (b - a <= 1u) {\n"
    "      break;\n"
    "    }\n"
    "    let m = (a + b) >> 1u;\n"
    "    if (image_edge(o, m, s) <= p) {\n"
    "      a = m;\n"
    "    } else {\n"
    "      b = m;\n"
    "    }\n"
    "  }\n"
    "  if (image_edge(o, a, s) <= p && p < image_edge(o, a + 1u, s)) {\n"
    "    return i32(a);\n"
    "  }\n"
    "  return -1;\n"
    "}\n"
    "\n"
    "fn image_sample_pm(offset: u32, img_w: u32, ox: u32, oy: u32,\n"
    "                   gw: u32, gh: u32, fx: bool, fy: bool, sw: bool,\n"
    "                   gx_i: i32, gy_i: i32) -> vec4<f32> {\n"
    "  var gc = u32(clamp(gx_i, 0, i32(gw) - 1));\n"
    "  var gr = u32(clamp(gy_i, 0, i32(gh) - 1));\n"
    "  if (fx) {\n"
    "    gc = gw - 1u - gc;\n"
    "  }\n"
    "  if (fy) {\n"
    "    gr = gh - 1u - gr;\n"
    "  }\n"
    "  let tc = select(gc, gr, sw);\n"
    "  let tr = select(gr, gc, sw);\n"
    "  let idx = offset + (oy + tr) * img_w + (ox + tc);\n"
    "  if (idx >= arrayLength(&texels)) {\n"
    "    return vec4<f32>(0.0, 0.0, 0.0, 0.0);\n"
    "  }\n"
    "  let raw = unpack4x8unorm(texels[idx]);\n"
    "  return vec4<f32>(raw.rgb * raw.a, raw.a);\n"
    "}\n"
    "\n"
#endif
    "fn tri_box_cov(q0: vec2<f32>, q1: vec2<f32>, q2: vec2<f32>) -> f32 {\n"
    "  var poly_a: array<vec2<f32>, 8>;\n"
    "  var poly_b: array<vec2<f32>, 8>;\n"
    "  poly_a[0] = q0;\n"
    "  poly_a[1] = q1;\n"
    "  poly_a[2] = q2;\n"
    "  var n = 3u;\n"
    "  var m = 0u;\n"
    "  /* Plane 0: x >= -0.5 */\n"
    "  for (var i = 0u; i < n; i = i + 1u) {\n"
    "    let a = poly_a[i];\n"
    "    let b = poly_a[select(i + 1u, 0u, i + 1u == n)];\n"
    "    let ia = a.x >= -0.5;\n"
    "    let ib = b.x >= -0.5;\n"
    "    if (ia != ib) {\n"
    "      let t = (-0.5 - a.x) / (b.x - a.x);\n"
    "      poly_b[m] = vec2<f32>(-0.5, a.y + (b.y - a.y) * t);\n"
    "      m = m + 1u;\n"
    "    }\n"
    "    if (ib) {\n"
    "      poly_b[m] = b;\n"
    "      m = m + 1u;\n"
    "    }\n"
    "  }\n"
    "  if (m < 3u) { return 0.0; }\n"
    "  n = 0u;\n"
    "  /* Plane 1: x <= 0.5 */\n"
    "  for (var i = 0u; i < m; i = i + 1u) {\n"
    "    let a = poly_b[i];\n"
    "    let b = poly_b[select(i + 1u, 0u, i + 1u == m)];\n"
    "    let ia = a.x <= 0.5;\n"
    "    let ib = b.x <= 0.5;\n"
    "    if (ia != ib) {\n"
    "      let t = (0.5 - a.x) / (b.x - a.x);\n"
    "      poly_a[n] = vec2<f32>(0.5, a.y + (b.y - a.y) * t);\n"
    "      n = n + 1u;\n"
    "    }\n"
    "    if (ib) {\n"
    "      poly_a[n] = b;\n"
    "      n = n + 1u;\n"
    "    }\n"
    "  }\n"
    "  if (n < 3u) { return 0.0; }\n"
    "  m = 0u;\n"
    "  /* Plane 2: y >= -0.5 */\n"
    "  for (var i = 0u; i < n; i = i + 1u) {\n"
    "    let a = poly_a[i];\n"
    "    let b = poly_a[select(i + 1u, 0u, i + 1u == n)];\n"
    "    let ia = a.y >= -0.5;\n"
    "    let ib = b.y >= -0.5;\n"
    "    if (ia != ib) {\n"
    "      let t = (-0.5 - a.y) / (b.y - a.y);\n"
    "      poly_b[m] = vec2<f32>(a.x + (b.x - a.x) * t, -0.5);\n"
    "      m = m + 1u;\n"
    "    }\n"
    "    if (ib) {\n"
    "      poly_b[m] = b;\n"
    "      m = m + 1u;\n"
    "    }\n"
    "  }\n"
    "  if (m < 3u) { return 0.0; }\n"
    "  n = 0u;\n"
    "  /* Plane 3: y <= 0.5 */\n"
    "  for (var i = 0u; i < m; i = i + 1u) {\n"
    "    let a = poly_b[i];\n"
    "    let b = poly_b[select(i + 1u, 0u, i + 1u == m)];\n"
    "    let ia = a.y <= 0.5;\n"
    "    let ib = b.y <= 0.5;\n"
    "    if (ia != ib) {\n"
    "      let t = (0.5 - a.y) / (b.y - a.y);\n"
    "      poly_a[n] = vec2<f32>(a.x + (b.x - a.x) * t, 0.5);\n"
    "      n = n + 1u;\n"
    "    }\n"
    "    if (ib) {\n"
    "      poly_a[n] = b;\n"
    "      n = n + 1u;\n"
    "    }\n"
    "  }\n"
    "  if (n < 3u) { return 0.0; }\n"
    "  var area2 = 0.0;\n"
    "  for (var i = 0u; i < n; i = i + 1u) {\n"
    "    let a = poly_a[i];\n"
    "    let b = poly_a[select(i + 1u, 0u, i + 1u == n)];\n"
    "    area2 = area2 + (a.x * b.y - b.x * a.y);\n"
    "  }\n"
    "  let area = abs(0.5 * area2);\n"
    "  if (is_nan(bitcast<u32>(area))) { return 0.0; }\n"
    "  return clamp(area, 0.0, 1.0);\n"
    "}\n"
    "\n";

/* The pixel center in the draw's coordinates. */
static const char *const WGSL_CRISP_PT =
    "/* The pixel center `pos` in the draw's own coordinates, by the exact\n"
    "   steps of the Filter::Crisp tests. */\n"
    "fn crisp_pt(pos: vec2<f32>) -> vec2<f32> {\n"
    "  var c: vec2<f32>;\n"
    "  if ((u.flags & 1u) != 0u) {\n"
    "    c = vec2<f32>(mul(pos.x, u.inv_px.x), mul(pos.y, u.inv_px.y));\n"
    "  } else if ((u.flags & 2u) == 0u) {\n"
    "    c = vec2<f32>(mul(sub(pos.x, u.origin_px.x), u.inv_px.x),\n"
    "                  mul(sub(pos.y, u.origin_px.y), u.inv_px.y));\n"
    "  } else {\n"
    "    let uc = mul(sub(pos.x, u.origin_px.x), u.inv_px.x);\n"
    "    let vc = mul(sub(pos.y, u.origin_px.y), u.inv_px.y);\n"
    "    if ((u.flags & 4u) != 0u) {\n"
    "      c = vec2<f32>(\n"
    "        add(u.cam_pos.x, sub(mul(uc, u.cs.x), mul(vc, u.cs.y))),\n"
    "        add(u.cam_pos.y, add(mul(uc, u.cs.y), mul(vc, u.cs.x)))\n"
    "      );\n"
    "    } else {\n"
    "      c = vec2<f32>(add(u.cam_pos.x, uc), add(u.cam_pos.y, vc));\n"
    "    }\n"
    "  }\n"
    "  return c;\n"
    "}\n"
    "\n";

/* The strict `/` and `sqrt` of a program with gradients. */
static const char *const WGSL_SHAPE_STRICT =
#ifdef MN_GRADIENTS
    MN_STRICT_WGSL
    "\n"
#endif
    "";

/* The paint step: a draw's color, or its gradient's bytes. */
static const char *const WGSL_PAINT =
#ifdef MN_GRADIENTS
    "/* A gradient's paint: `t` from the pixel center `c` in the shape's own\n"
    "   box, every step one 32-bit operation under the strict rules, then the\n"
    "   bytes by the integer formula, stored with the pixel's threshold. */\n"
    "fn g_lim(v: f32) -> f32 {\n"
    "  let bits = bitcast<u32>(v);\n"
    "  if (bits > 0x7f800000u) {\n"
    "    return 0.0;\n"
    "  }\n"
    "  if (bits >= 0x3f800000u) {\n"
    "    return 1.0;\n"
    "  }\n"
    "  return v;\n"
    "}\n"
    "\n"
    "fn g_lt(x: f32, y: f32) -> bool {\n"
    "  return x < y;\n"
    "}\n"
    "\n"
    "fn g_box_t(way: u32, lx: f32, ly: f32, hx: f32, hy: f32) -> f32 {\n"
    "  let uu = mul(lx, s32_div(1.0, hx));\n"
    "  let vv = mul(ly, s32_div(1.0, hy));\n"
    "  if (way == 1u) {\n"
    "    return mul(add(vv, 1.0), 0.5);\n"
    "  }\n"
    "  if (way == 2u) {\n"
    "    return mul(add(uu, 1.0), 0.5);\n"
    "  }\n"
    "  return s32_sqrt(add(mul(uu, uu), mul(vv, vv)));\n"
    "}\n"
    "\n"
    "fn g_line_t(way: u32, c: vec2<f32>, x1: f32, y1: f32, x2: f32, y2: f32,\n"
    "            h1: f32, h2: f32) -> f32 {\n"
    "  let dx = sub(x2, x1);\n"
    "  let dy = sub(y2, y1);\n"
    "  let qx = sub(c.x, x1);\n"
    "  let qy = sub(c.y, y1);\n"
    "  let l = add(mul(dx, dx), mul(dy, dy));\n"
    "  if ((bitcast<u32>(l) & 0x7fffffffu) < 0x00800000u) {\n"
    "    let h = select(h1, h2, g_lt(h1, h2));\n"
    "    return g_box_t(way, qx, qy, h, h);\n"
    "  }\n"
    "  let il = s32_div(1.0, l);\n"
    "  let a = g_lim(mul(add(mul(qx, dx), mul(qy, dy)), il));\n"
    "  if (way == 2u) {\n"
    "    return a;\n"
    "  }\n"
    "  let r = add(h1, mul(a, sub(h2, h1)));\n"
    "  if (way == 1u) {\n"
    "    let e = mul(sub(mul(qy, dx), mul(qx, dy)), s32_div(1.0, s32_sqrt(l)));\n"
    "    return mul(add(s32_div(e, r), 1.0), 0.5);\n"
    "  }\n"
    "  let fx = sub(qx, mul(a, dx));\n"
    "  let fy = sub(qy, mul(a, dy));\n"
    "  return s32_div(s32_sqrt(add(mul(fx, fx), mul(fy, fy))), r);\n"
    "}\n"
    "\n"
    "fn g_t(kind: u32, way: u32, c: vec2<f32>, a: vec4<u32>, b: vec4<u32>,\n"
    "       cs: vec2<f32>) -> f32 {\n"
    "  let n0 = bitcast<f32>(a.y);\n"
    "  let n1 = bitcast<f32>(a.z);\n"
    "  let n2 = bitcast<f32>(a.w);\n"
    "  let n3 = bitcast<f32>(b.x);\n"
    "  let n4 = bitcast<f32>(b.y);\n"
    "  let n5 = bitcast<f32>(b.z);\n"
    "  var t = 0.0;\n"
    "  switch kind {\n"
    "    case 1u, 9u: {\n"
    "      let hx = mul(n2, 0.5);\n"
    "      let hy = mul(n3, 0.5);\n"
    "      if (kind == 9u && (b.y & 0x7f800000u) != 0u) {\n"
    "        let dx = sub(c.x, add(n0, hx));\n"
    "        let dy = sub(c.y, add(n1, hy));\n"
    "        let lx = add(mul(dx, cs.x), mul(dy, cs.y));\n"
    "        let ly = sub(mul(dy, cs.x), mul(dx, cs.y));\n"
    "        t = g_box_t(way, lx, ly, hx, hy);\n"
    "      } else {\n"
    "        t = g_box_t(way, sub(c.x, add(n0, hx)), sub(c.y, add(n1, hy)), hx, hy);\n"
    "      }\n"
    "    }\n"
    "    case 2u: {\n"
    "      t = g_box_t(way, sub(c.x, n0), sub(c.y, n1), n2, n2);\n"
    "    }\n"
    "    case 3u: {\n"
    "      let h = mul(n4, 0.5);\n"
    "      t = g_line_t(way, c, n0, n1, n2, n3, h, h);\n"
    "    }\n"
    "    case 4u: {\n"
    "      let xmin = select(select(n0, n2, g_lt(n2, n0)), n4, g_lt(n4, select(n0, n2, g_lt(n2, n0))));\n"
    "      let xmax = select(select(n0, n2, g_lt(n0, n2)), n4, g_lt(select(n0, n2, g_lt(n0, n2)), n4));\n"
    "      let ymin = select(select(n1, n3, g_lt(n3, n1)), n5, g_lt(n5, select(n1, n3, g_lt(n3, n1))));\n"
    "      let ymax = select(select(n1, n3, g_lt(n1, n3)), n5, g_lt(select(n1, n3, g_lt(n1, n3)), n5));\n"
    "      let hx = mul(sub(xmax, xmin), 0.5);\n"
    "      let hy = mul(sub(ymax, ymin), 0.5);\n"
    "      t = g_box_t(way, sub(c.x, add(xmin, hx)), sub(c.y, add(ymin, hy)), hx, hy);\n"
    "    }\n"
    "    case 10u, 11u: {\n"
    "      let dx = sub(c.x, n0);\n"
    "      let dy = sub(c.y, n1);\n"
    "      if (kind == 11u && (b.y & 0x7f800000u) != 0u) {\n"
    "        let ex = add(mul(dx, cs.x), mul(dy, cs.y));\n"
    "        let ey = sub(mul(dy, cs.x), mul(dx, cs.y));\n"
    "        t = g_box_t(way, ex, ey, n2, n3);\n"
    "      } else {\n"
    "        t = g_box_t(way, dx, dy, n2, n3);\n"
    "      }\n"
    "    }\n"
    "    case 12u: {\n"
    "      t = g_line_t(way, c, n0, n1, n2, n3, mul(n4, 0.5), mul(n5, 0.5));\n"
    "    }\n"
    "    default: {\n"
    "    }\n"
    "  }\n"
    "  return t;\n"
    "}\n"
    "\n"
    "fn g_unpremul(p: u32, a: u32) -> u32 {\n"
    "  let s0 = p % a;\n"
    "  let s1 = (s0 * 256u) % a;\n"
    "  return (p / a) * 65536u + ((s0 * 256u) / a) * 256u + (s1 * 256u) / a;\n"
    "}\n"
    "\n"
    "/* The four bytes a gradient from `c0` to `c1` paints at `t` at the pixel\n"
    "   whose center is `pos`. */\n"
    "fn g_paint(t: f32, c0: u32, c1: u32, pos: vec2<f32>) -> u32 {\n"
    "  let tq = u32(g_lim(t) * 65536.0);\n"
    "  let w0 = 65536u - tq;\n"
    "  let a0 = c0 >> 24u;\n"
    "  let a1 = c1 >> 24u;\n"
    "  let aa = a0 * w0 + a1 * tq;\n"
    "  if (aa == 0u) {\n"
    "    return 0u;\n"
    "  }\n"
    "  let x = u32(pos.x) & 7u;\n"
    "  let y = u32(pos.y) & 7u;\n"
    "  let uu = x ^ y;\n"
    "  let m = ((uu & 1u) << 5u) | ((y & 1u) << 4u) | ((uu & 2u) << 2u) |\n"
    "    ((y & 2u) << 1u) | ((uu & 4u) >> 1u) | ((y & 4u) >> 2u);\n"
    "  let th = m * 1024u + 512u;\n"
    "  var out = ((aa + th) >> 16u) << 24u;\n"
    "  for (var s = 0u; s < 24u; s = s + 8u) {\n"
    "    let pp = (((c0 >> s) & 0xffu) * a0) * w0 + (((c1 >> s) & 0xffu) * a1) * tq;\n"
    "    out = out | (((g_unpremul(pp, aa) + th) >> 16u) << s);\n"
    "  }\n"
    "  return out;\n"
    "}\n"
    "\n"
    "/* The bytes a draw paints at the fragment `v`: its color, or its\n"
    "   gradient's bytes there. */\n"
    "fn paint_of(v: vec4<f32>, a: vec4<u32>, b: vec4<u32>, stop: u32, cs: vec2<f32>) -> u32 {\n"
    "  let way = (a.x >> 8u) & 3u;\n"
    "  if (way == 0u) {\n"
    "    return b.w;\n"
    "  }\n"
    "  let t = g_t(a.x & 0xffu, way, crisp_pt(v.xy), a, b, cs);\n"
    "  return g_paint(t, b.w, stop, v.xy);\n"
    "}\n"
    "\n"
#endif
    "";

static const char *const WGSL_FS_HEAD =
    "@fragment\n"
    "fn fs(v: V) -> @location(0) vec4<f32> {\n";

/* The Filter::Crisp tests up to the cases of glyphs and images. */
static const char *const WGSL_CRISP_A =
    "  let c = crisp_pt(v.pos.xy);\n"
    "  let kind = v.a.x & 0xffu;\n"
    "  let n0 = bitcast<f32>(v.a.y);\n"
    "  let n1 = bitcast<f32>(v.a.z);\n"
    "  let n2 = bitcast<f32>(v.a.w);\n"
    "  let n3 = bitcast<f32>(v.b.x);\n"
    "  let n4 = bitcast<f32>(v.b.y);\n"
    "  let n5 = bitcast<f32>(v.b.z);\n"
    "  var inside = false;\n"
    "  var color = v.b.w;\n"
    "  switch kind {\n"
    "    case 1u: {\n"
    "      inside = n0 <= c.x && c.x < n0 + n2 && n1 <= c.y && c.y < n1 + n3;\n"
    "    }\n"
    "    case 2u: {\n"
    "      let dx = c.x - n0;\n"
    "      let dy = c.y - n1;\n"
    "      inside = mul(dx, dx) + mul(dy, dy) < mul(n2, n2);\n"
    "    }\n"
    "    case 3u: {\n"
    "      let a = vec2<f32>(n0, n1);\n"
    "      let b = vec2<f32>(n2, n3);\n"
    "      let d = b - a;\n"
    "      let q = c - a;\n"
    "      let t = mul(q.x, d.x) + mul(q.y, d.y);\n"
    "      let s = mul(q.x, d.y) - mul(q.y, d.x);\n"
    "      let l = mul(d.x, d.x) + mul(d.y, d.y);\n"
    "      let lhs = mul(4.0 * s, s);\n"
    "      let rhs = mul(mul(n4, n4), l);\n"
    "      var body = false;\n"
    "      if (l > 0.0 && 0.0 <= t && t <= l) {\n"
    "        if (lhs < rhs) {\n"
    "          body = true;\n"
    "        } else if (lhs == rhs) {\n"
    "          if (s > 0.0) {\n"
    "            body = on_edge_counts(d);\n"
    "          } else if (s < 0.0) {\n"
    "            body = on_edge_counts(-d);\n"
    "          }\n"
    "        }\n"
    "      }\n"
    "      let h = n4 * 0.5;\n"
    "      let r2 = mul(h, h);\n"
    "      let e = c - b;\n"
    "      inside = body || mul(q.x, q.x) + mul(q.y, q.y) < r2 || mul(e.x, e.x) + mul(e.y, e.y) < r2;\n"
    "    }\n"
    "    case 4u: {\n"
    "      let p1 = vec2<f32>(n0, n1);\n"
    "      var p2 = vec2<f32>(n2, n3);\n"
    "      var p3 = vec2<f32>(n4, n5);\n"
    "      let w = mul(p2.x - p1.x, p3.y - p1.y) - mul(p2.y - p1.y, p3.x - p1.x);\n"
    "      if (w < 0.0) {\n"
    "        let swap = p2;\n"
    "        p2 = p3;\n"
    "        p3 = swap;\n"
    "      }\n"
    "      inside = w != 0.0 && edge(p1, p2, c) && edge(p2, p3, c) && edge(p3, p1, c);\n"
    "    }\n";

/* The Filter::Crisp tests of glyphs and images. */
static const char *const WGSL_FS_TEXT_IMAGE =
#ifdef MN_TEXT
    "    case 6u: {\n"
    "      let c0 = i32(v.b.y);\n"
    "      let r0 = i32(v.b.z);\n"
    "      let col = text_locate(n0, n2, c.x, c0, c0 + 6);\n"
    "      let row = text_locate(n1, n2, c.y, r0, r0 + 12);\n"
    "      if (col >= c0 && col < c0 + 6 && row >= r0 && row < r0 + 12) {\n"
    "        let j = u32(col - c0);\n"
    "        let r = u32(row - r0);\n"
    "        let word = font[min(v.b.x, " FONT_COUNT(MN_FONT_REPLACEMENT) "u)][r >> 2u];\n"
    "        inside = ((word >> ((r & 3u) * 6u + j)) & 1u) != 0u;\n"
    "      }\n"
    "    }\n"
#endif
#ifdef MN_IMAGES
    "    case 7u, 8u: {\n"
    "      let id = v.b.x & 0xffffu;\n"
    "      if (id > 0u && id < arrayLength(&images)) {\n"
    "        let info = images[id];\n"
    "        let frame = v.b.y;\n"
    "        if (frame < info.frames && info.cell_w > 0u && info.cell_h > 0u && info.columns > 0u) {\n"
    "          let sw = (v.b.x & 0x40000u) != 0u;\n"
    "          let gw = select(info.cell_w, info.cell_h, sw);\n"
    "          let gh = select(info.cell_h, info.cell_w, sw);\n"
    "          var q = c;\n"
    "          if (kind == 8u && (v.b.z & 0x7f800000u) != 0u) {\n"
    "            let bw = mul(f32(gw), n2);\n"
    "            let bh = mul(f32(gh), n2);\n"
    "            let cx = add(n0, mul(bw, 0.5));\n"
    "            let cy = add(n1, mul(bh, 0.5));\n"
    "            q = inv_rotate(c, vec2<f32>(cx, cy), v.cs);\n"
    "          }\n"
    "          let col = image_locate(n0, n2, q.x, gw);\n"
    "          let row = image_locate(n1, n2, q.y, gh);\n"
    "          if (col >= 0 && row >= 0) {\n"
    "            var gc = u32(col);\n"
    "            var gr = u32(row);\n"
    "            if ((v.b.x & 0x10000u) != 0u) {\n"
    "              gc = gw - 1u - gc;\n"
    "            }\n"
    "            if ((v.b.x & 0x20000u) != 0u) {\n"
    "              gr = gh - 1u - gr;\n"
    "            }\n"
    "            let tc = select(gc, gr, sw);\n"
    "            let tr = select(gr, gc, sw);\n"
    "            let ox = (frame % info.columns) * info.cell_w;\n"
    "            let oy = (frame / info.columns) * info.cell_h;\n"
    "            let idx = info.offset + (oy + tr) * info.width + (ox + tc);\n"
    "            if (idx < arrayLength(&texels)) {\n"
    "              let t = texels[idx];\n"
    "              let k = v.b.w;\n"
    "              let r = (((t & 0xffu) * (k & 0xffu) + 127u) / 255u);\n"
    "              let g = ((((t >> 8u) & 0xffu) * ((k >> 8u) & 0xffu) + 127u) / 255u);\n"
    "              let bl = ((((t >> 16u) & 0xffu) * ((k >> 16u) & 0xffu) + 127u) / 255u);\n"
    "              let a = ((((t >> 24u) & 0xffu) * ((k >> 24u) & 0xffu) + 127u) / 255u);\n"
    "              if (a != 0u) {\n"
    "                color = r | (g << 8u) | (bl << 16u) | (a << 24u);\n"
    "                inside = true;\n"
    "              }\n"
    "            }\n"
    "          }\n"
    "        }\n"
    "      }\n"
    "    }\n"
#endif
    "";

/* The rest of the Filter::Crisp tests, and the paint of what they cover. */
static const char *const WGSL_CRISP_B =
    "    case 9u: {\n"
    "      var q = c;\n"
    "      if ((v.b.y & 0x7f800000u) != 0u) {\n"
    "        let cx = add(n0, mul(n2, 0.5));\n"
    "        let cy = add(n1, mul(n3, 0.5));\n"
    "        q = inv_rotate(c, vec2<f32>(cx, cy), v.cs);\n"
    "      }\n"
    "      inside = n0 <= q.x && q.x < add(n0, n2) && n1 <= q.y && q.y < add(n1, n3);\n"
    "    }\n"
    "    case 10u, 11u: {\n"
    "      let dx = c.x - n0;\n"
    "      let dy = c.y - n1;\n"
    "      var ex = dx;\n"
    "      var ey = dy;\n"
    "      if (kind == 11u && (v.b.y & 0x7f800000u) != 0u) {\n"
    "        ex = mul(dx, v.cs.x) + mul(dy, v.cs.y);\n"
    "        ey = mul(dy, v.cs.x) - mul(dx, v.cs.y);\n"
    "      }\n"
    "      let ea = mul(ex, n3);\n"
    "      let eb = mul(ey, n2);\n"
    "      let ek = mul(n2, n3);\n"
    "      inside = mul(ea, ea) + mul(eb, eb) < mul(ek, ek);\n"
    "    }\n"
    "    case 12u: {\n"
    "      let r1 = n4 * 0.5;\n"
    "      let r2 = n5 * 0.5;\n"
    "      let dx = n2 - n0;\n"
    "      let dy = n3 - n1;\n"
    "      let qx = c.x - n0;\n"
    "      let qy = c.y - n1;\n"
    "      let ex = c.x - n2;\n"
    "      let ey = c.y - n3;\n"
    "      let w = r2 - r1;\n"
    "      let ta = sub(add(mul(dx, dx), mul(dy, dy)), mul(w, w));\n"
    "      let tb = add(add(mul(qx, dx), mul(qy, dy)), mul(r1, w));\n"
    "      let q2 = add(mul(qx, qx), mul(qy, qy));\n"
    "      let tc = sub(q2, mul(r1, r1));\n"
    "      let between = ta > 0.0 && tb > 0.0 && tb < ta && mul(ta, tc) < mul(tb, tb);\n"
    "      inside = q2 < mul(r1, r1) || mul(ex, ex) + mul(ey, ey) < mul(r2, r2) || between;\n"
    "    }\n"
    "    default: {\n"
    "    }\n"
    "  }\n"
    "  if (!inside) {\n"
    "    discard;\n"
    "  }\n"
#ifdef MN_GRADIENTS
    "  if (((v.a.x >> 8u) & 3u) != 0u) {\n"
    "    color = paint_of(v.pos, v.a, v.b, v.stop, v.cs);\n"
    "  }\n"
#endif
    "";

/* The end of `fs`, and `fs_smooth`. */
static const char *const WGSL_FS_TAIL =
    "  return unpack4x8unorm(color);\n"
    "}\n"
    "\n"
    "@fragment\n"
    "fn fs_smooth(v: V) -> @location(0) vec4<f32> {\n"
    "  let p = v.pos.xy;\n"
    "  let c = inv_pt_smooth(p);\n"
    "  let kind = v.a.x & 0xffu;\n"
    "  let n0 = bitcast<f32>(v.a.y);\n"
    "  let n1 = bitcast<f32>(v.a.z);\n"
    "  let n2 = bitcast<f32>(v.a.w);\n"
    "  let n3 = bitcast<f32>(v.b.x);\n"
    "  let n4 = bitcast<f32>(v.b.y);\n"
    "  let n5 = bitcast<f32>(v.b.z);\n"
    "  let s_px = 0.5 * (u.fwd_px.x + u.fwd_px.y);\n"
    "  let net_cs = vec2<f32>(\n"
    "    v.cs.x * u.cs.x + v.cs.y * u.cs.y,\n"
    "    v.cs.y * u.cs.x - v.cs.x * u.cs.y\n"
    "  );\n"
    "  var cov = 0.0;\n"
    "  switch kind {\n"
    "    case 1u, 9u: {\n"
    "      let is_rect_rot = kind == 9u && (v.b.y & 0x7f800000u) != 0u;\n"
    "      if (!is_rect_rot && (u.flags & 4u) == 0u) {\n"
    "        let x1 = n0 + n2;\n"
    "        let y1 = n1 + n3;\n"
    "        if (!is_nan(bitcast<u32>(x1)) && !is_nan(bitcast<u32>(y1))) {\n"
    "          let lo_px = fwd_pt(vec2<f32>(n0, n1));\n"
    "          let hi_px = fwd_pt(vec2<f32>(x1, y1));\n"
    "          let cx = clamp(min(0.5, hi_px.x - p.x) + min(0.5, p.x - lo_px.x), 0.0, 1.0);\n"
    "          let cy = clamp(min(0.5, hi_px.y - p.y) + min(0.5, p.y - lo_px.y), 0.0, 1.0);\n"
    "          cov = cx * cy;\n"
    "        }\n"
    "      } else {\n"
    "        let center = vec2<f32>(n0 + n2 * 0.5, n1 + n3 * 0.5);\n"
    "        let off = c - center;\n"
    "        var dx = off.x;\n"
    "        var dy = off.y;\n"
    "        if (is_rect_rot) {\n"
    "          dx = off.x * v.cs.x + off.y * v.cs.y;\n"
    "          dy = off.y * v.cs.x - off.x * v.cs.y;\n"
    "        }\n"
    "        let sx = length(vec2<f32>(net_cs.x * u.fwd_px.x, net_cs.y * u.fwd_px.y));\n"
    "        let sy = length(vec2<f32>(-net_cs.y * u.fwd_px.x, net_cs.x * u.fwd_px.y));\n"
    "        let lx = dx * sx;\n"
    "        let ly = dy * sy;\n"
    "        let hx = (n2 * 0.5) * sx;\n"
    "        let hy = (n3 * 0.5) * sy;\n"
    "        let cx = clamp(min(0.5, hx - lx) + min(0.5, hx + lx), 0.0, 1.0);\n"
    "        let cy = clamp(min(0.5, hy - ly) + min(0.5, hy + ly), 0.0, 1.0);\n"
    "        cov = cx * cy;\n"
    "      }\n"
    "    }\n"
    "    case 2u: {\n"
    "      let center_px = fwd_pt(vec2<f32>(n0, n1));\n"
    "      let r_px = n2 * s_px;\n"
    "      let dist = length(p - center_px);\n"
    "      let radial = clamp(min(0.5, r_px - dist) + min(0.5, r_px + dist), 0.0, 1.0);\n"
    "      cov = radial * min(1.0, 2.0 * r_px);\n"
    "    }\n"
    "    case 3u: {\n"
    "      let a_px = fwd_pt(vec2<f32>(n0, n1));\n"
    "      let b_px = fwd_pt(vec2<f32>(n2, n3));\n"
    "      let r_px = n4 * 0.5 * s_px;\n"
    "      let ba = b_px - a_px;\n"
    "      let pa = p - a_px;\n"
    "      let l2 = dot(ba, ba);\n"
    "      let h = select(clamp(dot(pa, ba) / l2, 0.0, 1.0), 0.0, l2 == 0.0);\n"
    "      let sd = length(pa - ba * h);\n"
    "      cov = clamp(min(0.5, r_px - sd) + min(0.5, r_px + sd), 0.0, 1.0);\n"
    "    }\n"
    "    case 4u: {\n"
    "      let q0 = fwd_pt(vec2<f32>(n0, n1)) - p;\n"
    "      let q1 = fwd_pt(vec2<f32>(n2, n3)) - p;\n"
    "      let q2 = fwd_pt(vec2<f32>(n4, n5)) - p;\n"
    "      if (abs((q1.x - q0.x) * (q2.y - q0.y) - (q1.y - q0.y) * (q2.x - q0.x)) != 0.0) {\n"
    "        cov = tri_box_cov(q0, q1, q2);\n"
    "      }\n"
    "    }\n"
    "    case 10u, 11u: {\n"
    "      let off = c - vec2<f32>(n0, n1);\n"
    "      var dx = off.x;\n"
    "      var dy = off.y;\n"
    "      if (kind == 11u && (v.b.y & 0x7f800000u) != 0u) {\n"
    "        dx = off.x * v.cs.x + off.y * v.cs.y;\n"
    "        dy = off.y * v.cs.x - off.x * v.cs.y;\n"
    "      }\n"
    "      let sx = length(vec2<f32>(net_cs.x * u.fwd_px.x, net_cs.y * u.fwd_px.y));\n"
    "      let sy = length(vec2<f32>(-net_cs.y * u.fwd_px.x, net_cs.x * u.fwd_px.y));\n"
    "      let lx = dx * sx;\n"
    "      let ly = dy * sy;\n"
    "      let ax = n2 * sx;\n"
    "      let ay = n3 * sy;\n"
    "      let eu = lx / ax;\n"
    "      let ev = ly / ay;\n"
    "      let f = eu * eu + ev * ev - 1.0;\n"
    "      let gu = eu / ax;\n"
    "      let gv = ev / ay;\n"
    "      let grad = 2.0 * sqrt(gu * gu + gv * gv);\n"
    "      let g = max(f / max(grad, 1.1754944e-38), max(abs(lx) - ax, abs(ly) - ay));\n"
    "      cov = clamp(0.5 - g, 0.0, 1.0) * min(1.0, 2.0 * min(ax, ay));\n"
    "    }\n"
    "    case 12u: {\n"
    "      let a_px = fwd_pt(vec2<f32>(n0, n1));\n"
    "      let b_px = fwd_pt(vec2<f32>(n2, n3));\n"
    "      let r1 = (n4 * 0.5) * s_px;\n"
    "      let r2 = (n5 * 0.5) * s_px;\n"
    "      let span = b_px - a_px;\n"
    "      let h = length(span);\n"
    "      var g = 0.0;\n"
    "      var r = 0.0;\n"
    "      if (h <= abs(r1 - r2)) {\n"
    "        g = min(length(p - a_px) - r1, length(p - b_px) - r2);\n"
    "        r = max(r1, r2);\n"
    "      } else {\n"
    "        let tu = span / h;\n"
    "        let tn = vec2<f32>(-tu.y, tu.x);\n"
    "        let pa = p - a_px;\n"
    "        let lx = abs(dot(pa, tn));\n"
    "        let ly = dot(pa, tu);\n"
    "        let m = (r1 - r2) / h;\n"
    "        let k = sqrt(1.0 - m * m);\n"
    "        let e = ly * k - lx * m;\n"
    "        if (e < 0.0) {\n"
    "          g = length(vec2<f32>(lx, ly)) - r1;\n"
    "        } else if (e > k * h) {\n"
    "          g = length(vec2<f32>(lx, ly - h)) - r2;\n"
    "        } else {\n"
    "          g = (lx * k + ly * m) - r1;\n"
    "        }\n"
    "        r = r1 + clamp(ly / h, 0.0, 1.0) * (r2 - r1);\n"
    "      }\n"
    "      cov = clamp(min(0.5, -g) + min(0.5, g + 2.0 * r), 0.0, 1.0);\n"
    "    }\n"
#ifdef MN_TEXT
    "    case 6u: {\n"
    "      let c0 = i32(v.b.y);\n"
    "      let r0 = i32(v.b.z);\n"
    "      let t = vec2<f32>((c.x - n0) / n2 - f32(c0), (c.y - n1) / n2 - f32(r0));\n"
    "      if (t.x < -1.0 || t.x > 7.0 || t.y < -1.0 || t.y > 13.0) {\n"
    "        discard;\n"
    "      }\n"
    "      let d = vec2<f32>(\n"
    "        length(vec2<f32>(u.cs.x * u.inv_px.x, -u.cs.y * u.inv_px.y)) / n2,\n"
    "        length(vec2<f32>(u.cs.y * u.inv_px.x, u.cs.x * u.inv_px.y)) / n2\n"
    "      );\n"
    "      let tc = t - vec2<f32>(0.5, 0.5);\n"
    "      let base = vec2<i32>(floor(tc));\n"
    "      let f = tc - vec2<f32>(base);\n"
    "      let d_c = clamp(d, vec2<f32>(1e-6, 1e-6), vec2<f32>(1.0, 1.0));\n"
    "      let u_lin = clamp((f - vec2<f32>(0.5, 0.5)) / d_c + vec2<f32>(0.5, 0.5),\n"
    "                        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));\n"
    "      let w = u_lin * u_lin * (vec2<f32>(3.0, 3.0) - 2.0 * u_lin);\n"
    "      let glyph = min(v.b.x, " FONT_COUNT(MN_FONT_REPLACEMENT) "u);\n"
    "      let g00 = font_sample(glyph, base.x, base.y);\n"
    "      let g10 = font_sample(glyph, base.x + 1, base.y);\n"
    "      let g01 = font_sample(glyph, base.x, base.y + 1);\n"
    "      let g11 = font_sample(glyph, base.x + 1, base.y + 1);\n"
    "      cov = mix(mix(g00, g10, w.x), mix(g01, g11, w.x), w.y);\n"
    "    }\n"
#endif
#ifdef MN_IMAGES
    "    case 7u, 8u: {\n"
    "      let id = v.b.x & 0xffffu;\n"
    "      if (id == 0u || id >= arrayLength(&images)) {\n"
    "        discard;\n"
    "      }\n"
    "      let info = images[id];\n"
    "      let frame = v.b.y;\n"
    "      if (frame >= info.frames || info.cell_w == 0u || info.cell_h == 0u || info.columns == 0u) {\n"
    "        discard;\n"
    "      }\n"
    "      let sw = (v.b.x & 0x40000u) != 0u;\n"
    "      let gw = select(info.cell_w, info.cell_h, sw);\n"
    "      let gh = select(info.cell_h, info.cell_w, sw);\n"
    "      let bw = f32(gw) * n2;\n"
    "      let bh = f32(gh) * n2;\n"
    "      let is_rot = kind == 8u && (v.b.z & 0x7f800000u) != 0u;\n"
    "      var qx = c.x;\n"
    "      var qy = c.y;\n"
    "      var edge_cov = 0.0;\n"
    "      if (!is_rot && (u.flags & 4u) == 0u) {\n"
    "        let x1 = n0 + bw;\n"
    "        let y1 = n1 + bh;\n"
    "        if (!is_nan(bitcast<u32>(x1)) && !is_nan(bitcast<u32>(y1))) {\n"
    "          let lo_px = fwd_pt(vec2<f32>(n0, n1));\n"
    "          let hi_px = fwd_pt(vec2<f32>(x1, y1));\n"
    "          let cx = clamp(min(0.5, hi_px.x - p.x) + min(0.5, p.x - lo_px.x), 0.0, 1.0);\n"
    "          let cy = clamp(min(0.5, hi_px.y - p.y) + min(0.5, p.y - lo_px.y), 0.0, 1.0);\n"
    "          edge_cov = cx * cy;\n"
    "        }\n"
    "      } else {\n"
    "        let center = vec2<f32>(n0 + bw * 0.5, n1 + bh * 0.5);\n"
    "        let off = c - center;\n"
    "        var dx = off.x;\n"
    "        var dy = off.y;\n"
    "        if (is_rot) {\n"
    "          dx = off.x * v.cs.x + off.y * v.cs.y;\n"
    "          dy = off.y * v.cs.x - off.x * v.cs.y;\n"
    "          qx = center.x + dx;\n"
    "          qy = center.y + dy;\n"
    "        }\n"
    "        let sx = length(vec2<f32>(net_cs.x * u.fwd_px.x, net_cs.y * u.fwd_px.y));\n"
    "        let sy = length(vec2<f32>(-net_cs.y * u.fwd_px.x, net_cs.x * u.fwd_px.y));\n"
    "        let lx = dx * sx;\n"
    "        let ly = dy * sy;\n"
    "        let hx = (bw * 0.5) * sx;\n"
    "        let hy = (bh * 0.5) * sy;\n"
    "        let cx = clamp(min(0.5, hx - lx) + min(0.5, hx + lx), 0.0, 1.0);\n"
    "        let cy = clamp(min(0.5, hy - ly) + min(0.5, hy + ly), 0.0, 1.0);\n"
    "        edge_cov = cx * cy;\n"
    "      }\n"
    "      if (edge_cov <= 0.0 || is_nan(bitcast<u32>(edge_cov))) {\n"
    "        discard;\n"
    "      }\n"
    "      let t = vec2<f32>((qx - n0) / n2, (qy - n1) / n2);\n"
    "      let tc = t - vec2<f32>(0.5, 0.5);\n"
    "      let base = vec2<i32>(floor(tc));\n"
    "      let f = tc - vec2<f32>(base);\n"
    "      var w = f;\n"
    "      if (((u.flags >> 4u) & 3u) == 1u) {\n"
    "        let d = vec2<f32>(\n"
    "          length(vec2<f32>(net_cs.x * u.inv_px.x, net_cs.y * u.inv_px.y)) / n2,\n"
    "          length(vec2<f32>(-net_cs.y * u.inv_px.x, net_cs.x * u.inv_px.y)) / n2\n"
    "        );\n"
    "        let d_c = clamp(d, vec2<f32>(1e-6, 1e-6), vec2<f32>(1.0, 1.0));\n"
    "        let u_lin = clamp((f - vec2<f32>(0.5, 0.5)) / d_c + vec2<f32>(0.5, 0.5),\n"
    "                          vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));\n"
    "        w = u_lin * u_lin * (vec2<f32>(3.0, 3.0) - 2.0 * u_lin);\n"
    "      }\n"
    "      let ox = (frame % info.columns) * info.cell_w;\n"
    "      let oy = (frame / info.columns) * info.cell_h;\n"
    "      let fx = (v.b.x & 0x10000u) != 0u;\n"
    "      let fy = (v.b.x & 0x20000u) != 0u;\n"
    "      let t00 = image_sample_pm(info.offset, info.width, ox, oy, gw, gh, fx, fy, sw, base.x, base.y);\n"
    "      let t10 = image_sample_pm(info.offset, info.width, ox, oy, gw, gh, fx, fy, sw, base.x + 1, base.y);\n"
    "      let t01 = image_sample_pm(info.offset, info.width, ox, oy, gw, gh, fx, fy, sw, base.x, base.y + 1);\n"
    "      let t11 = image_sample_pm(info.offset, info.width, ox, oy, gw, gh, fx, fy, sw, base.x + 1, base.y + 1);\n"
    "      let pm = mix(mix(t00, t10, w.x), mix(t01, t11, w.x), w.y);\n"
    "      let k = unpack4x8unorm(v.b.w);\n"
    "      let out = vec4<f32>(pm.rgb * k.rgb * k.a, pm.a * k.a) * edge_cov;\n"
    "      if (out.a <= 0.0) {\n"
    "        discard;\n"
    "      }\n"
    "      if (out.a >= 0.99999) {\n"
    "        return vec4<f32>(floor(clamp(out.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * 255.0 + 0.5) / 255.0, 1.0);\n"
    "      }\n"
    "      return out;\n"
    "    }\n"
#endif
    "    default: {\n"
    "    }\n"
    "  }\n"
    "  if (cov <= 0.0 || is_nan(bitcast<u32>(cov))) {\n"
    "    discard;\n"
    "  }\n"
#ifdef MN_GRADIENTS
    "  let col = unpack4x8unorm(paint_of(v.pos, v.a, v.b, v.stop, v.cs));\n"
#else
    "  let col = unpack4x8unorm(v.b.w);\n"
#endif
    "  let a_eff = col.a * cov;\n"
    "  if (a_eff <= 0.0) {\n"
    "    discard;\n"
    "  }\n"
    "  return vec4<f32>(col.rgb * a_eff, a_eff);\n"
    "}\n";

/* The pieces of the shape module, in order. */
static const char *const *const SHAPE_PIECES[] = {
    &WGSL_UNIFORM,   &WGSL_SHAPE_BINDINGS, &WGSL_COMMON,        &WGSL_BARRIER,
    &WGSL_VS_HELPERS, &WGSL_VS_HEAD,       &WGSL_VS_TEXT_IMAGE, &WGSL_VS_TAIL,
    &WGSL_SHAPE_HELPERS, &WGSL_CRISP_PT,   &WGSL_SHAPE_STRICT,  &WGSL_PAINT,
    &WGSL_FS_HEAD,   &WGSL_CRISP_A,        &WGSL_FS_TEXT_IMAGE, &WGSL_CRISP_B,
    &WGSL_FS_TAIL,
};

/* The text of `count` pieces, one after another, in memory of its own. */
static char *wgsl_join(const char *const *const *pieces, size_t count) {
    size_t length = 1;
    for (size_t i = 0; i < count; i++) length += strlen(*pieces[i]);
    char *text = mn_malloc(length);
    size_t at = 0;
    for (size_t i = 0; i < count; i++) {
        size_t n = strlen(*pieces[i]);
        memcpy(text + at, *pieces[i], n);
        at += n;
    }
    text[at] = '\0';
    return text;
}

#ifdef MN_LIGHT
/* The light module: `vs`, the Filter::Crisp tests and the paint step of
 * the shape module, as text, and the light a draw adds. `fs_light` covers
 * as `fs` does; `fs_light_smooth` computes the coverage of `fs_smooth`
 * with every step one 32-bit operation under the strict rules: `*`, `+`
 * and `-` behind the barrier, `/` and `sqrt` correctly rounded, `min`,
 * `max`, `abs` and the limit to 0..1 on comparisons and bits. */
static const char *const LIGHT_BINDINGS =
    "@group(0) @binding(5) var<uniform> srgb: array<vec4<f32>, 64>;\n";

/* D[k] of docs/srgb.md. */
static const char *const LIGHT_DEC =
    "fn dec(k: u32) -> f32 {\n"
    "  return srgb[k >> 2u][k & 3u];\n"
    "}\n"
    "\n";

static const char *const LIGHT_STRICT =
    MN_STRICT_WGSL
    "\n";

static const char *const LIGHT_HELPERS =
    "fn s_min(x: f32, y: f32) -> f32 {\n"
    "  return select(x, y, y < x);\n"
    "}\n"
    "\n"
    "fn s_max(x: f32, y: f32) -> f32 {\n"
    "  return select(x, y, x < y);\n"
    "}\n"
    "\n"
    "fn s_abs(x: f32) -> f32 {\n"
    "  return bitcast<f32>(bitcast<u32>(x) & 0x7fffffffu);\n"
    "}\n"
    "\n"
    "fn s_unit(x: f32) -> f32 {\n"
    "  return s_min(s_max(x, 0.0), 1.0);\n"
    "}\n"
    "\n"
    "fn s_len(x: f32, y: f32) -> f32 {\n"
    "  return s32_sqrt(add(mul(x, x), mul(y, y)));\n"
    "}\n"
    "\n"
    "/* `fwd_pt` by the same steps. */\n"
    "fn s_fwd_pt(pt: vec2<f32>) -> vec2<f32> {\n"
    "  var r = pt;\n"
    "  if ((u.flags & 2u) != 0u) {\n"
    "    r = vec2<f32>(sub(pt.x, u.cam_pos.x), sub(pt.y, u.cam_pos.y));\n"
    "    if ((u.flags & 4u) != 0u) {\n"
    "      r = vec2<f32>(add(mul(r.x, u.cs.x), mul(r.y, u.cs.y)),\n"
    "                    add(mul(-r.x, u.cs.y), mul(r.y, u.cs.x)));\n"
    "    }\n"
    "  }\n"
    "  return vec2<f32>(add(u.origin_px.x, mul(r.x, u.fwd_px.x)),\n"
    "                   add(u.origin_px.y, mul(r.y, u.fwd_px.y)));\n"
    "}\n"
    "\n"
    "/* The area of the triangle `q0 q1 q2` inside the pixel's square, by the\n"
    "   steps of `tri_box_cov`. */\n"
    "fn s_tri_box_cov(q0: vec2<f32>, q1: vec2<f32>, q2: vec2<f32>) -> f32 {\n"
    "  var poly_a: array<vec2<f32>, 8>;\n"
    "  var poly_b: array<vec2<f32>, 8>;\n"
    "  poly_a[0] = q0;\n"
    "  poly_a[1] = q1;\n"
    "  poly_a[2] = q2;\n"
    "  var n = 3u;\n"
    "  var m = 0u;\n"
    "  for (var i = 0u; i < n; i = i + 1u) {\n"
    "    let a = poly_a[i];\n"
    "    let b = poly_a[select(i + 1u, 0u, i + 1u == n)];\n"
    "    let ia = a.x >= -0.5;\n"
    "    let ib = b.x >= -0.5;\n"
    "    if (ia != ib) {\n"
    "      let t = s32_div(sub(-0.5, a.x), sub(b.x, a.x));\n"
    "      poly_b[m] = vec2<f32>(-0.5, add(a.y, mul(sub(b.y, a.y), t)));\n"
    "      m = m + 1u;\n"
    "    }\n"
    "    if (ib) {\n"
    "      poly_b[m] = b;\n"
    "      m = m + 1u;\n"
    "    }\n"
    "  }\n"
    "  if (m < 3u) { return 0.0; }\n"
    "  n = 0u;\n"
    "  for (var i = 0u; i < m; i = i + 1u) {\n"
    "    let a = poly_b[i];\n"
    "    let b = poly_b[select(i + 1u, 0u, i + 1u == m)];\n"
    "    let ia = a.x <= 0.5;\n"
    "    let ib = b.x <= 0.5;\n"
    "    if (ia != ib) {\n"
    "      let t = s32_div(sub(0.5, a.x), sub(b.x, a.x));\n"
    "      poly_a[n] = vec2<f32>(0.5, add(a.y, mul(sub(b.y, a.y), t)));\n"
    "      n = n + 1u;\n"
    "    }\n"
    "    if (ib) {\n"
    "      poly_a[n] = b;\n"
    "      n = n + 1u;\n"
    "    }\n"
    "  }\n"
    "  if (n < 3u) { return 0.0; }\n"
    "  m = 0u;\n"
    "  for (var i = 0u; i < n; i = i + 1u) {\n"
    "    let a = poly_a[i];\n"
    "    let b = poly_a[select(i + 1u, 0u, i + 1u == n)];\n"
    "    let ia = a.y >= -0.5;\n"
    "    let ib = b.y >= -0.5;\n"
    "    if (ia != ib) {\n"
    "      let t = s32_div(sub(-0.5, a.y), sub(b.y, a.y));\n"
    "      poly_b[m] = vec2<f32>(add(a.x, mul(sub(b.x, a.x), t)), -0.5);\n"
    "      m = m + 1u;\n"
    "    }\n"
    "    if (ib) {\n"
    "      poly_b[m] = b;\n"
    "      m = m + 1u;\n"
    "    }\n"
    "  }\n"
    "  if (m < 3u) { return 0.0; }\n"
    "  n = 0u;\n"
    "  for (var i = 0u; i < m; i = i + 1u) {\n"
    "    let a = poly_b[i];\n"
    "    let b = poly_b[select(i + 1u, 0u, i + 1u == m)];\n"
    "    let ia = a.y <= 0.5;\n"
    "    let ib = b.y <= 0.5;\n"
    "    if (ia != ib) {\n"
    "      let t = s32_div(sub(0.5, a.y), sub(b.y, a.y));\n"
    "      poly_a[n] = vec2<f32>(add(a.x, mul(sub(b.x, a.x), t)), 0.5);\n"
    "      n = n + 1u;\n"
    "    }\n"
    "    if (ib) {\n"
    "      poly_a[n] = b;\n"
    "      n = n + 1u;\n"
    "    }\n"
    "  }\n"
    "  if (n < 3u) { return 0.0; }\n"
    "  var area2 = 0.0;\n"
    "  for (var i = 0u; i < n; i = i + 1u) {\n"
    "    let a = poly_a[i];\n"
    "    let b = poly_a[select(i + 1u, 0u, i + 1u == n)];\n"
    "    area2 = add(area2, sub(mul(a.x, b.y), mul(b.x, a.y)));\n"
    "  }\n"
    "  let area = s_abs(mul(0.5, area2));\n"
    "  if (is_nan(bitcast<u32>(area))) { return 0.0; }\n"
    "  return s_unit(area);\n"
    "}\n"
    "\n"
    "/* The light a draw of paint bytes `color` and coverage `cov` adds:\n"
    "   D[r] * ((a * cov) * (1 / 255)) on each of red, green and blue. */\n"
    "fn light_out(color: u32, cov: f32) -> vec4<f32> {\n"
    "  let w = mul(mul(f32(color >> 24u), cov), bitcast<f32>(0x3b808081u));\n"
    "  return vec4<f32>(mul(dec(color & 0xffu), w), mul(dec((color >> 8u) & 0xffu), w),\n"
    "                   mul(dec((color >> 16u) & 0xffu), w), 0.0);\n"
    "}\n"
    "\n";

static const char *const LIGHT_FS_HEAD =
    "@fragment\n"
    "fn fs_light(v: V) -> @location(0) vec4<f32> {\n";

static const char *const LIGHT_FS_TAIL =
    "  return light_out(color, 1.0);\n"
    "}\n"
    "\n"
    "@fragment\n"
    "fn fs_light_smooth(v: V) -> @location(0) vec4<f32> {\n"
    "  let p = v.pos.xy;\n"
    "  let c = crisp_pt(p);\n"
    "  let kind = v.a.x & 0xffu;\n"
    "  let n0 = bitcast<f32>(v.a.y);\n"
    "  let n1 = bitcast<f32>(v.a.z);\n"
    "  let n2 = bitcast<f32>(v.a.w);\n"
    "  let n3 = bitcast<f32>(v.b.x);\n"
    "  let n4 = bitcast<f32>(v.b.y);\n"
    "  let n5 = bitcast<f32>(v.b.z);\n"
    "  let s_px = mul(0.5, add(u.fwd_px.x, u.fwd_px.y));\n"
    "  let net_cs = vec2<f32>(add(mul(v.cs.x, u.cs.x), mul(v.cs.y, u.cs.y)),\n"
    "                         sub(mul(v.cs.y, u.cs.x), mul(v.cs.x, u.cs.y)));\n"
    "  let sx = s_len(mul(net_cs.x, u.fwd_px.x), mul(net_cs.y, u.fwd_px.y));\n"
    "  let sy = s_len(mul(-net_cs.y, u.fwd_px.x), mul(net_cs.x, u.fwd_px.y));\n"
    "  var cov = 0.0;\n"
    "  switch kind {\n"
    "    case 1u, 9u: {\n"
    "      let is_rect_rot = kind == 9u && (v.b.y & 0x7f800000u) != 0u;\n"
    "      if (!is_rect_rot && (u.flags & 4u) == 0u) {\n"
    "        let x1 = add(n0, n2);\n"
    "        let y1 = add(n1, n3);\n"
    "        if (!is_nan(bitcast<u32>(x1)) && !is_nan(bitcast<u32>(y1))) {\n"
    "          let lo_px = s_fwd_pt(vec2<f32>(n0, n1));\n"
    "          let hi_px = s_fwd_pt(vec2<f32>(x1, y1));\n"
    "          let cx = s_unit(add(s_min(0.5, sub(hi_px.x, p.x)), s_min(0.5, sub(p.x, lo_px.x))));\n"
    "          let cy = s_unit(add(s_min(0.5, sub(hi_px.y, p.y)), s_min(0.5, sub(p.y, lo_px.y))));\n"
    "          cov = mul(cx, cy);\n"
    "        }\n"
    "      } else {\n"
    "        let off = vec2<f32>(sub(c.x, add(n0, mul(n2, 0.5))), sub(c.y, add(n1, mul(n3, 0.5))));\n"
    "        var dx = off.x;\n"
    "        var dy = off.y;\n"
    "        if (is_rect_rot) {\n"
    "          dx = add(mul(off.x, v.cs.x), mul(off.y, v.cs.y));\n"
    "          dy = sub(mul(off.y, v.cs.x), mul(off.x, v.cs.y));\n"
    "        }\n"
    "        let lx = mul(dx, sx);\n"
    "        let ly = mul(dy, sy);\n"
    "        let hx = mul(mul(n2, 0.5), sx);\n"
    "        let hy = mul(mul(n3, 0.5), sy);\n"
    "        let cx = s_unit(add(s_min(0.5, sub(hx, lx)), s_min(0.5, add(hx, lx))));\n"
    "        let cy = s_unit(add(s_min(0.5, sub(hy, ly)), s_min(0.5, add(hy, ly))));\n"
    "        cov = mul(cx, cy);\n"
    "      }\n"
    "    }\n"
    "    case 2u: {\n"
    "      let center_px = s_fwd_pt(vec2<f32>(n0, n1));\n"
    "      let r_px = mul(n2, s_px);\n"
    "      let dist = s_len(sub(p.x, center_px.x), sub(p.y, center_px.y));\n"
    "      let radial = s_unit(add(s_min(0.5, sub(r_px, dist)), s_min(0.5, add(r_px, dist))));\n"
    "      cov = mul(radial, s_min(1.0, mul(2.0, r_px)));\n"
    "    }\n"
    "    case 3u: {\n"
    "      let a_px = s_fwd_pt(vec2<f32>(n0, n1));\n"
    "      let b_px = s_fwd_pt(vec2<f32>(n2, n3));\n"
    "      let r_px = mul(mul(n4, 0.5), s_px);\n"
    "      let ba = vec2<f32>(sub(b_px.x, a_px.x), sub(b_px.y, a_px.y));\n"
    "      let pa = vec2<f32>(sub(p.x, a_px.x), sub(p.y, a_px.y));\n"
    "      let l2 = add(mul(ba.x, ba.x), mul(ba.y, ba.y));\n"
    "      var h = 0.0;\n"
    "      if (l2 != 0.0) {\n"
    "        h = s_unit(s32_div(add(mul(pa.x, ba.x), mul(pa.y, ba.y)), l2));\n"
    "      }\n"
    "      let sd = s_len(sub(pa.x, mul(ba.x, h)), sub(pa.y, mul(ba.y, h)));\n"
    "      cov = s_unit(add(s_min(0.5, sub(r_px, sd)), s_min(0.5, add(r_px, sd))));\n"
    "    }\n"
    "    case 4u: {\n"
    "      let v0 = s_fwd_pt(vec2<f32>(n0, n1));\n"
    "      let v1 = s_fwd_pt(vec2<f32>(n2, n3));\n"
    "      let v2 = s_fwd_pt(vec2<f32>(n4, n5));\n"
    "      let q0 = vec2<f32>(sub(v0.x, p.x), sub(v0.y, p.y));\n"
    "      let q1 = vec2<f32>(sub(v1.x, p.x), sub(v1.y, p.y));\n"
    "      let q2 = vec2<f32>(sub(v2.x, p.x), sub(v2.y, p.y));\n"
    "      let w = sub(mul(sub(q1.x, q0.x), sub(q2.y, q0.y)), mul(sub(q1.y, q0.y), sub(q2.x, q0.x)));\n"
    "      if (s_abs(w) != 0.0) {\n"
    "        cov = s_tri_box_cov(q0, q1, q2);\n"
    "      }\n"
    "    }\n"
    "    case 10u, 11u: {\n"
    "      let off = vec2<f32>(sub(c.x, n0), sub(c.y, n1));\n"
    "      var dx = off.x;\n"
    "      var dy = off.y;\n"
    "      if (kind == 11u && (v.b.y & 0x7f800000u) != 0u) {\n"
    "        dx = add(mul(off.x, v.cs.x), mul(off.y, v.cs.y));\n"
    "        dy = sub(mul(off.y, v.cs.x), mul(off.x, v.cs.y));\n"
    "      }\n"
    "      let lx = mul(dx, sx);\n"
    "      let ly = mul(dy, sy);\n"
    "      let ax = mul(n2, sx);\n"
    "      let ay = mul(n3, sy);\n"
    "      let eu = s32_div(lx, ax);\n"
    "      let ev = s32_div(ly, ay);\n"
    "      let f = sub(add(mul(eu, eu), mul(ev, ev)), 1.0);\n"
    "      let gu = s32_div(eu, ax);\n"
    "      let gv = s32_div(ev, ay);\n"
    "      let grad = mul(2.0, s32_sqrt(add(mul(gu, gu), mul(gv, gv))));\n"
    "      let g = s_max(s32_div(f, s_max(grad, 1.1754944e-38)),\n"
    "                    s_max(sub(s_abs(lx), ax), sub(s_abs(ly), ay)));\n"
    "      cov = mul(s_unit(sub(0.5, g)), s_min(1.0, mul(2.0, s_min(ax, ay))));\n"
    "    }\n"
    "    case 12u: {\n"
    "      let a_px = s_fwd_pt(vec2<f32>(n0, n1));\n"
    "      let b_px = s_fwd_pt(vec2<f32>(n2, n3));\n"
    "      let r1 = mul(mul(n4, 0.5), s_px);\n"
    "      let r2 = mul(mul(n5, 0.5), s_px);\n"
    "      let span = vec2<f32>(sub(b_px.x, a_px.x), sub(b_px.y, a_px.y));\n"
    "      let h = s_len(span.x, span.y);\n"
    "      let pa = vec2<f32>(sub(p.x, a_px.x), sub(p.y, a_px.y));\n"
    "      var g = 0.0;\n"
    "      var r = 0.0;\n"
    "      if (h <= s_abs(sub(r1, r2))) {\n"
    "        g = s_min(sub(s_len(pa.x, pa.y), r1),\n"
    "                  sub(s_len(sub(p.x, b_px.x), sub(p.y, b_px.y)), r2));\n"
    "        r = s_max(r1, r2);\n"
    "      } else {\n"
    "        let tu = vec2<f32>(s32_div(span.x, h), s32_div(span.y, h));\n"
    "        let lx = s_abs(add(mul(pa.x, -tu.y), mul(pa.y, tu.x)));\n"
    "        let ly = add(mul(pa.x, tu.x), mul(pa.y, tu.y));\n"
    "        let m = s32_div(sub(r1, r2), h);\n"
    "        let k = s32_sqrt(sub(1.0, mul(m, m)));\n"
    "        let e = sub(mul(ly, k), mul(lx, m));\n"
    "        if (e < 0.0) {\n"
    "          g = sub(s_len(lx, ly), r1);\n"
    "        } else if (e > mul(k, h)) {\n"
    "          g = sub(s_len(lx, sub(ly, h)), r2);\n"
    "        } else {\n"
    "          g = sub(add(mul(lx, k), mul(ly, m)), r1);\n"
    "        }\n"
    "        r = add(r1, mul(s_unit(s32_div(ly, h)), sub(r2, r1)));\n"
    "      }\n"
    "      cov = s_unit(add(s_min(0.5, -g), s_min(0.5, add(g, mul(2.0, r)))));\n"
    "    }\n"
    "    default: {\n"
    "    }\n"
    "  }\n"
    "  if (cov <= 0.0 || is_nan(bitcast<u32>(cov))) {\n"
    "    discard;\n"
    "  }\n"
#ifdef MN_GRADIENTS
    "  return light_out(paint_of(v.pos, v.a, v.b, v.stop, v.cs), cov);\n"
#else
    "  return light_out(v.b.w, cov);\n"
#endif
    "}\n";

/* The pieces of the light module, in order. */
static const char *const *const LIGHT_PIECES[] = {
    &WGSL_UNIFORM,  &LIGHT_BINDINGS, &WGSL_COMMON,   &WGSL_BARRIER,  &WGSL_VS_HELPERS,
    &WGSL_VS_HEAD,  &WGSL_VS_TAIL,   &WGSL_CRISP_PT, &LIGHT_STRICT,  &WGSL_PAINT,
    &LIGHT_DEC,     &LIGHT_HELPERS,  &LIGHT_FS_HEAD, &WGSL_CRISP_A,  &WGSL_CRISP_B,
    &LIGHT_FS_TAIL,
};

/* The composite: one triangle over the viewport that lays each pixel's
 * light onto the frame by the encode rule of docs/srgb.md, reading the
 * frame's byte from its copy. Pixels without light are not written. */
static const char *const COMPOSITE_BINDINGS =
    "@group(0) @binding(0) var<uniform> srgb: array<vec4<f32>, 64>;\n"
    "@group(0) @binding(2) var frame_copy: texture_2d<f32>;\n"
    "@group(0) @binding(3) var light: texture_2d<f32>;\n"
    "@group(0) @binding(4) var<storage, read> mn_z: array<u32, 2>;\n"
    "\n";

static const char *const COMPOSITE_BODY =
    "/* The byte `d` under the light `l` at a pixel of Bayer index `m`. */\n"
    "fn enc(d: u32, l: f32, m: u32) -> u32 {\n"
    "  let v = add(dec(d), l);\n"
    "  var lo = 0u;\n"
    "  for (var step = 128u; step > 0u; step = step >> 1u) {\n"
    "    if (dec(lo + step) <= v) {\n"
    "      lo = lo + step;\n"
    "    }\n"
    "  }\n"
    "  if (lo == 255u) {\n"
    "    return 255u;\n"
    "  }\n"
    "  let t = mul(sub(dec(lo + 1u), dec(lo)), f32(127u - 2u * m) * 0.0078125);\n"
    "  return select(lo, lo + 1u, sub(v, dec(lo)) >= t);\n"
    "}\n"
    "\n"
    "@vertex\n"
    "fn vs_composite(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {\n"
    "  let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;\n"
    "  let y = f32(vi & 2u) * 2.0 - 1.0;\n"
    "  return vec4<f32>(x, y, 0.0, 1.0);\n"
    "}\n"
    "\n"
    "@fragment\n"
    "fn fs_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {\n"
    "  let at = vec2<i32>(pos.xy);\n"
    "  let l = textureLoad(light, at, 0);\n"
    "  if (l.r == 0.0 && l.g == 0.0 && l.b == 0.0) {\n"
    "    discard;\n"
    "  }\n"
    "  let d = textureLoad(frame_copy, at, 0);\n"
    "  let x = u32(at.x) & 7u;\n"
    "  let y = u32(at.y) & 7u;\n"
    "  let uu = x ^ y;\n"
    "  let m = ((uu & 1u) << 5u) | ((y & 1u) << 4u) | ((uu & 2u) << 2u) |\n"
    "    ((y & 2u) << 1u) | ((uu & 4u) >> 1u) | ((y & 4u) >> 2u);\n"
    "  let r = enc(u32(round(d.r * 255.0)), l.r, m);\n"
    "  let g = enc(u32(round(d.g * 255.0)), l.g, m);\n"
    "  let b = enc(u32(round(d.b * 255.0)), l.b, m);\n"
    "  return vec4<f32>(f32(r) / 255.0, f32(g) / 255.0, f32(b) / 255.0, 1.0);\n"
    "}\n";

/* The pieces of the composite module, in order. */
static const char *const *const COMPOSITE_PIECES[] = {
    &COMPOSITE_BINDINGS, &WGSL_BARRIER, &LIGHT_DEC, &COMPOSITE_BODY,
};
#endif

static WGPUShaderModule shader_module(const char *code) {
    WGPUShaderSourceWGSL source = {0};
    source.chain.sType = WGPUSType_ShaderSourceWGSL;
    source.code = view(code);
    WGPUShaderModuleDescriptor descriptor = {0};
    descriptor.nextInChain = &source.chain;
    return wgpuDeviceCreateShaderModule(mn_gpu_device(), &descriptor);
}

#ifdef MN_LIGHT
/* Makes the light pipelines' bind group again: the uniform, mn_z and the
 * decode table. */
static void light_group_rebuild(void) {
    if (win.light_group) {
        wgpuBindGroupRelease(win.light_group);
        win.light_group = NULL;
    }
    WGPUBindGroupEntry binds[3] = {{0}};
    binds[0].binding = 0;
    binds[0].buffer = win.shape_uniform;
    binds[0].size = sizeof(MnUniform2D);
    binds[1].binding = 4;
    binds[1].buffer = win.shape_zeros;
    binds[1].size = 8;
    binds[2].binding = 5;
    binds[2].buffer = win.srgb;
    binds[2].size = sizeof mn_srgb_bits;
    WGPUBindGroupDescriptor group_descriptor = {0};
    group_descriptor.layout = win.light_bind_layout;
    group_descriptor.entryCount = 3;
    group_descriptor.entries = binds;
    win.light_group = wgpuDeviceCreateBindGroup(mn_gpu_device(), &group_descriptor);
    if (!win.light_group) window_fail("can't build the pipeline that adds light");
}
#endif

static void shape_group_rebuild(void) {
#if defined(MN_TEXT) && defined(MN_IMAGES)
    enum { BINDINGS = 5 };
#elif defined(MN_IMAGES)
    enum { BINDINGS = 4 };
#elif defined(MN_TEXT)
    enum { BINDINGS = 3 };
#else
    enum { BINDINGS = 2 };
#endif
    if (win.shape_group) {
        wgpuBindGroupRelease(win.shape_group);
        win.shape_group = NULL;
    }
    WGPUBindGroupEntry binds[BINDINGS] = {0};
    uint32_t bind_count = 0;
    binds[bind_count].binding = 0;
    binds[bind_count].buffer = win.shape_uniform;
    binds[bind_count].offset = 0;
    binds[bind_count].size = sizeof(MnUniform2D);
    bind_count++;
#ifdef MN_TEXT
    binds[bind_count].binding = 1;
    binds[bind_count].buffer = win.font;
    binds[bind_count].size = sizeof mn_font_bits;
    bind_count++;
#endif
#ifdef MN_IMAGES
    binds[bind_count].binding = 2;
    binds[bind_count].buffer = win.image_texels;
    binds[bind_count].size = win.image_texels_size;
    bind_count++;
    binds[bind_count].binding = 3;
    binds[bind_count].buffer = win.image_table;
    binds[bind_count].size = win.image_table_size;
    bind_count++;
#endif
    binds[bind_count].binding = 4;
    binds[bind_count].buffer = win.shape_zeros;
    binds[bind_count].size = 8;
    bind_count++;
    WGPUBindGroupDescriptor group_descriptor = {0};
    group_descriptor.layout = win.shape_bind_layout;
    group_descriptor.entryCount = bind_count;
    group_descriptor.entries = binds;
    win.shape_group = wgpuDeviceCreateBindGroup(mn_gpu_device(), &group_descriptor);
    if (!win.shape_group) window_fail("can't build the pipeline that draws shapes");
#ifdef MN_LIGHT
    if (win.light_bind_layout) light_group_rebuild();
#endif
}

static void shape_uniform_ensure(size_t slots) {
    if (slots <= win.uniform_capacity && win.shape_uniform && win.shape_group) {
        return;
    }
    size_t cap = win.uniform_capacity ? win.uniform_capacity : 16;
    while (cap < slots) {
        if (cap > SIZE_MAX / 2) mn_out_of_memory();
        cap *= 2;
    }
    uint64_t bytes = (uint64_t)cap * (uint64_t)win.uniform_stride;
    if (bytes > mn_gpu_largest_buffer()) {
        window_fail("can't make a buffer of %llu bytes", (unsigned long long)bytes);
    }
    if (win.shape_uniform) {
        wgpuBufferDestroy(win.shape_uniform);
        wgpuBufferRelease(win.shape_uniform);
        win.shape_uniform = NULL;
    }
    WGPUBufferDescriptor uniform_descriptor = {0};
    uniform_descriptor.usage = WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst;
    uniform_descriptor.size = bytes;
    win.shape_uniform = wgpuDeviceCreateBuffer(mn_gpu_device(), &uniform_descriptor);
    if (!win.shape_uniform) {
        window_fail("can't make a buffer of %llu bytes", (unsigned long long)bytes);
    }
    win.uniform_staging = mn_realloc(win.uniform_staging, (size_t)bytes);
    memset(win.uniform_staging, 0, (size_t)bytes);
    win.uniform_capacity = cap;
    shape_group_rebuild();
}

/* A pipeline that draws records, four vertices an instance, with `vs` of
 * `module` and its fragment stage `frag_entry`, into a target of `format`
 * blended by `blend`. */
static WGPURenderPipeline records_pipeline_build(WGPUShaderModule module,
                                                 WGPUPipelineLayout layout,
                                                 const char *frag_entry,
                                                 WGPUTextureFormat format,
                                                 const WGPUBlendState *blend,
                                                 const char *what) {
    WGPUVertexAttribute attributes[2] = {0};
    attributes[0].format = WGPUVertexFormat_Uint32x4;
    attributes[0].offset = 0;
    attributes[0].shaderLocation = 0;
    attributes[1].format = WGPUVertexFormat_Uint32x4;
    attributes[1].offset = 16;
    attributes[1].shaderLocation = 1;
    WGPUVertexBufferLayout records[2] = {{0}};
    records[0].stepMode = WGPUVertexStepMode_Instance;
    records[0].arrayStride = sizeof(MnDraw);
    records[0].attributeCount = 2;
    records[0].attributes = attributes;
#ifdef MN_GRADIENTS
    /* The record after each instance's own: its continuation, if any. */
    WGPUVertexAttribute next_attributes[2] = {0};
    next_attributes[0].format = WGPUVertexFormat_Uint32x4;
    next_attributes[0].offset = 0;
    next_attributes[0].shaderLocation = 2;
    next_attributes[1].format = WGPUVertexFormat_Uint32x4;
    next_attributes[1].offset = 16;
    next_attributes[1].shaderLocation = 3;
    records[1] = records[0];
    records[1].attributes = next_attributes;
    const size_t buffer_count = 2;
#else
    const size_t buffer_count = 1;
#endif

    WGPUColorTargetState target = {0};
    target.format = format;
    target.blend = blend;
    target.writeMask = WGPUColorWriteMask_All;

    WGPUFragmentState fragment = {0};
    fragment.module = module;
    fragment.entryPoint = view(frag_entry);
    fragment.targetCount = 1;
    fragment.targets = &target;

    WGPURenderPipelineDescriptor descriptor = {0};
    descriptor.layout = layout;
    descriptor.vertex.module = module;
    descriptor.vertex.entryPoint = view("vs");
    descriptor.vertex.bufferCount = buffer_count;
    descriptor.vertex.buffers = records;
    descriptor.primitive.topology = WGPUPrimitiveTopology_TriangleStrip;
    descriptor.primitive.cullMode = WGPUCullMode_None;
    descriptor.multisample.count = 1;
    descriptor.multisample.mask = ~0u;
    descriptor.fragment = &fragment;

    WGPURenderPipeline pipeline =
        wgpuDeviceCreateRenderPipeline(mn_gpu_device(), &descriptor);
    if (!pipeline) window_fail("can't build the pipeline that %s", what);
    return pipeline;
}

static WGPURenderPipeline shape_pipeline_build(const char *frag_entry,
                                               bool premultiplied) {
    WGPUBlendState blend = {0};
    blend.color.operation = WGPUBlendOperation_Add;
    blend.color.srcFactor =
        premultiplied ? WGPUBlendFactor_One : WGPUBlendFactor_SrcAlpha;
    blend.color.dstFactor = WGPUBlendFactor_OneMinusSrcAlpha;
    blend.alpha.operation = WGPUBlendOperation_Add;
    blend.alpha.srcFactor = WGPUBlendFactor_Zero;
    blend.alpha.dstFactor = WGPUBlendFactor_One;
    return records_pipeline_build(win.shape_module, win.shape_pipeline_layout,
                                  frag_entry, WGPUTextureFormat_RGBA8Unorm, &blend,
                                  "draws shapes");
}

/* Makes the Crisp shape pipeline, layouts, and fixed buffers unless made. */
static void shapes_make(void) {
    if (win.shapes) return;
    WGPUDevice device = mn_gpu_device();
    WGPULimits limits = {0};
    uint32_t align = 256u;
    if (wgpuDeviceGetLimits(device, &limits) == WGPUStatus_Success &&
        limits.minUniformBufferOffsetAlignment > align) {
        align = limits.minUniformBufferOffsetAlignment;
    }
    win.uniform_stride =
        (((uint32_t)sizeof(MnUniform2D) + align - 1u) / align) * align;

    char *shape_wgsl =
        wgsl_join(SHAPE_PIECES, sizeof SHAPE_PIECES / sizeof SHAPE_PIECES[0]);
    win.shape_module = shader_module(shape_wgsl);
    free(shape_wgsl);
    if (!win.shape_module) window_fail("can't build the pipeline that draws shapes");

    WGPUBufferDescriptor zeros_descriptor = {0};
    zeros_descriptor.usage = WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst;
    zeros_descriptor.size = 8;
    win.shape_zeros = wgpuDeviceCreateBuffer(device, &zeros_descriptor);
    if (!win.shape_zeros) window_fail("can't make a buffer of 8 bytes");
    static const uint32_t shape_zeros_data[2] = {0u, 0u};
    wgpuQueueWriteBuffer(mn_gpu_queue(), win.shape_zeros, 0, shape_zeros_data,
                         sizeof shape_zeros_data);

#if defined(MN_TEXT) && defined(MN_IMAGES)
    enum { BINDINGS = 5 };
#elif defined(MN_IMAGES)
    enum { BINDINGS = 4 };
#elif defined(MN_TEXT)
    enum { BINDINGS = 3 };
#else
    enum { BINDINGS = 2 };
#endif
#ifdef MN_TEXT
    WGPUBufferDescriptor font_descriptor = {0};
    font_descriptor.usage = WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst;
    font_descriptor.size = sizeof mn_font_bits;
    win.font = wgpuDeviceCreateBuffer(device, &font_descriptor);
    if (!win.font) {
        window_fail("can't make a buffer of %llu bytes",
                    (unsigned long long)font_descriptor.size);
    }
    wgpuQueueWriteBuffer(mn_gpu_queue(), win.font, 0, mn_font_bits, sizeof mn_font_bits);
#endif
#ifdef MN_IMAGES
    uint64_t texels_size = mn_image_bytes_size;
    uint64_t table_entries = (uint64_t)mn_image_count + 1;
    uint64_t table_size = table_entries * 8 * sizeof(uint32_t);
    uint64_t limit = mn_gpu_largest_binding();
    if (texels_size > limit || table_size > limit) {
        gpu_fail("the device can't hold the program's pictures");
    }
    WGPUBufferDescriptor texels_descriptor = {0};
    texels_descriptor.usage = WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst;
    texels_descriptor.size = texels_size;
    win.image_texels = wgpuDeviceCreateBuffer(device, &texels_descriptor);
    if (!win.image_texels) {
        gpu_fail("the device can't hold the program's pictures");
    }
    wgpuQueueWriteBuffer(mn_gpu_queue(), win.image_texels, 0, mn_image_bytes,
                         (size_t)texels_size);
    uint32_t *table_data = mn_calloc((size_t)table_entries * 8, sizeof(uint32_t));
    for (uint32_t i = 0; i < mn_image_count; i++) {
        uint32_t *row = table_data + (size_t)(i + 1) * 8;
        row[0] = mn_images[i].width;
        row[1] = mn_images[i].cell_width;
        row[2] = mn_images[i].cell_height;
        row[3] = mn_images[i].columns;
        row[4] = mn_images[i].frames;
        row[5] = mn_images[i].offset;
    }
    WGPUBufferDescriptor table_descriptor = {0};
    table_descriptor.usage = WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst;
    table_descriptor.size = table_size;
    win.image_table = wgpuDeviceCreateBuffer(device, &table_descriptor);
    if (!win.image_table) {
        free(table_data);
        gpu_fail("the device can't hold the program's pictures");
    }
    wgpuQueueWriteBuffer(mn_gpu_queue(), win.image_table, 0, table_data,
                         (size_t)table_size);
    free(table_data);
    win.image_texels_size = texels_size;
    win.image_table_size = table_size;
#endif
    WGPUBindGroupLayoutEntry entries[BINDINGS] = {0};
    uint32_t entry_count = 0;
    entries[entry_count].binding = 0;
    entries[entry_count].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment;
    entries[entry_count].buffer.type = WGPUBufferBindingType_Uniform;
    entries[entry_count].buffer.hasDynamicOffset = true;
    entries[entry_count].buffer.minBindingSize = sizeof(MnUniform2D);
    entry_count++;
#ifdef MN_TEXT
    entries[entry_count].binding = 1;
    entries[entry_count].visibility = WGPUShaderStage_Fragment;
    entries[entry_count].buffer.type = WGPUBufferBindingType_Uniform;
    entries[entry_count].buffer.minBindingSize = sizeof mn_font_bits;
    entry_count++;
#endif
#ifdef MN_IMAGES
    entries[entry_count].binding = 2;
    entries[entry_count].visibility = WGPUShaderStage_Fragment;
    entries[entry_count].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;
    entries[entry_count].buffer.minBindingSize = 4;
    entry_count++;
    entries[entry_count].binding = 3;
    entries[entry_count].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment;
    entries[entry_count].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;
    entries[entry_count].buffer.minBindingSize = 32;
    entry_count++;
#endif
    entries[entry_count].binding = 4;
    entries[entry_count].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment;
    entries[entry_count].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;
    entries[entry_count].buffer.minBindingSize = 8;
    entry_count++;

    WGPUBindGroupLayoutDescriptor layout_descriptor = {0};
    layout_descriptor.entryCount = entry_count;
    layout_descriptor.entries = entries;
    win.shape_bind_layout =
        wgpuDeviceCreateBindGroupLayout(device, &layout_descriptor);
    if (!win.shape_bind_layout) {
        window_fail("can't build the pipeline that draws shapes");
    }
    WGPUPipelineLayoutDescriptor pipeline_layout_descriptor = {0};
    pipeline_layout_descriptor.bindGroupLayoutCount = 1;
    pipeline_layout_descriptor.bindGroupLayouts = &win.shape_bind_layout;
    win.shape_pipeline_layout =
        wgpuDeviceCreatePipelineLayout(device, &pipeline_layout_descriptor);
    if (!win.shape_pipeline_layout) {
        window_fail("can't build the pipeline that draws shapes");
    }

    shape_uniform_ensure(16);
    win.shapes = shape_pipeline_build("fs", false);
}

/* Lazily builds the Filter::Pixel / Filter::Smooth premultiplied pipeline. */
static void shapes_smooth_make(void) {
    if (win.shapes_smooth) return;
    win.shapes_smooth = shape_pipeline_build("fs_smooth", true);
}

#ifdef MN_LIGHT
/* A light pipeline: adds its fragments' red, green and blue into the light
 * target, which keeps its alpha. */
static WGPURenderPipeline light_pipeline_build(const char *frag_entry) {
    WGPUBlendState blend = {0};
    blend.color.operation = WGPUBlendOperation_Add;
    blend.color.srcFactor = WGPUBlendFactor_One;
    blend.color.dstFactor = WGPUBlendFactor_One;
    blend.alpha.operation = WGPUBlendOperation_Add;
    blend.alpha.srcFactor = WGPUBlendFactor_Zero;
    blend.alpha.dstFactor = WGPUBlendFactor_One;
    return records_pipeline_build(win.light_module, win.light_pipeline_layout, frag_entry,
                                  WGPUTextureFormat_RGBA16Float, &blend, "adds light");
}

/* Makes the light module, its layouts, the decode table, the Crisp light
 * pipeline and the composite unless made. */
static void light_make(void) {
    if (win.light) return;
    WGPUDevice device = mn_gpu_device();
    char *light_wgsl =
        wgsl_join(LIGHT_PIECES, sizeof LIGHT_PIECES / sizeof LIGHT_PIECES[0]);
    win.light_module = shader_module(light_wgsl);
    free(light_wgsl);
    if (!win.light_module) window_fail("can't build the pipeline that adds light");

    WGPUBufferDescriptor srgb_descriptor = {0};
    srgb_descriptor.usage = WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst;
    srgb_descriptor.size = sizeof mn_srgb_bits;
    win.srgb = wgpuDeviceCreateBuffer(device, &srgb_descriptor);
    if (!win.srgb) {
        window_fail("can't make a buffer of %llu bytes",
                    (unsigned long long)srgb_descriptor.size);
    }
    wgpuQueueWriteBuffer(mn_gpu_queue(), win.srgb, 0, mn_srgb_bits, sizeof mn_srgb_bits);

    WGPUBindGroupLayoutEntry entries[3] = {{0}};
    entries[0].binding = 0;
    entries[0].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment;
    entries[0].buffer.type = WGPUBufferBindingType_Uniform;
    entries[0].buffer.hasDynamicOffset = true;
    entries[0].buffer.minBindingSize = sizeof(MnUniform2D);
    entries[1].binding = 4;
    entries[1].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment;
    entries[1].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;
    entries[1].buffer.minBindingSize = 8;
    entries[2].binding = 5;
    entries[2].visibility = WGPUShaderStage_Fragment;
    entries[2].buffer.type = WGPUBufferBindingType_Uniform;
    entries[2].buffer.minBindingSize = sizeof mn_srgb_bits;
    WGPUBindGroupLayoutDescriptor layout_descriptor = {0};
    layout_descriptor.entryCount = 3;
    layout_descriptor.entries = entries;
    win.light_bind_layout = wgpuDeviceCreateBindGroupLayout(device, &layout_descriptor);
    if (!win.light_bind_layout) window_fail("can't build the pipeline that adds light");
    WGPUPipelineLayoutDescriptor pipeline_layout_descriptor = {0};
    pipeline_layout_descriptor.bindGroupLayoutCount = 1;
    pipeline_layout_descriptor.bindGroupLayouts = &win.light_bind_layout;
    win.light_pipeline_layout =
        wgpuDeviceCreatePipelineLayout(device, &pipeline_layout_descriptor);
    if (!win.light_pipeline_layout) {
        window_fail("can't build the pipeline that adds light");
    }
    light_group_rebuild();
    win.light = light_pipeline_build("fs_light");

    char *composite_wgsl = wgsl_join(COMPOSITE_PIECES,
                                     sizeof COMPOSITE_PIECES / sizeof COMPOSITE_PIECES[0]);
    win.composite_module = shader_module(composite_wgsl);
    free(composite_wgsl);
    if (!win.composite_module) window_fail("can't build the pipeline that lays light");
    WGPUBindGroupLayoutEntry composite_entries[4] = {{0}};
    composite_entries[0].binding = 0;
    composite_entries[0].visibility = WGPUShaderStage_Fragment;
    composite_entries[0].buffer.type = WGPUBufferBindingType_Uniform;
    composite_entries[0].buffer.minBindingSize = sizeof mn_srgb_bits;
    composite_entries[1].binding = 2;
    composite_entries[1].visibility = WGPUShaderStage_Fragment;
    composite_entries[1].texture.sampleType = WGPUTextureSampleType_UnfilterableFloat;
    composite_entries[1].texture.viewDimension = WGPUTextureViewDimension_2D;
    composite_entries[2].binding = 3;
    composite_entries[2].visibility = WGPUShaderStage_Fragment;
    composite_entries[2].texture.sampleType = WGPUTextureSampleType_UnfilterableFloat;
    composite_entries[2].texture.viewDimension = WGPUTextureViewDimension_2D;
    composite_entries[3].binding = 4;
    composite_entries[3].visibility = WGPUShaderStage_Fragment;
    composite_entries[3].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;
    composite_entries[3].buffer.minBindingSize = 8;
    WGPUBindGroupLayoutDescriptor composite_layout_descriptor = {0};
    composite_layout_descriptor.entryCount = 4;
    composite_layout_descriptor.entries = composite_entries;
    win.composite_bind_layout =
        wgpuDeviceCreateBindGroupLayout(device, &composite_layout_descriptor);
    if (!win.composite_bind_layout) window_fail("can't build the pipeline that lays light");
    WGPUPipelineLayoutDescriptor composite_pipeline_descriptor = {0};
    composite_pipeline_descriptor.bindGroupLayoutCount = 1;
    composite_pipeline_descriptor.bindGroupLayouts = &win.composite_bind_layout;
    win.composite_pipeline_layout =
        wgpuDeviceCreatePipelineLayout(device, &composite_pipeline_descriptor);
    if (!win.composite_pipeline_layout) {
        window_fail("can't build the pipeline that lays light");
    }
    WGPUColorTargetState target = {0};
    target.format = WGPUTextureFormat_RGBA8Unorm;
    target.writeMask = WGPUColorWriteMask_All;
    WGPUFragmentState fragment = {0};
    fragment.module = win.composite_module;
    fragment.entryPoint = view("fs_composite");
    fragment.targetCount = 1;
    fragment.targets = &target;
    WGPURenderPipelineDescriptor descriptor = {0};
    descriptor.layout = win.composite_pipeline_layout;
    descriptor.vertex.module = win.composite_module;
    descriptor.vertex.entryPoint = view("vs_composite");
    descriptor.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    descriptor.primitive.cullMode = WGPUCullMode_None;
    descriptor.multisample.count = 1;
    descriptor.multisample.mask = ~0u;
    descriptor.fragment = &fragment;
    win.composite = wgpuDeviceCreateRenderPipeline(device, &descriptor);
    if (!win.composite) window_fail("can't build the pipeline that lays light");
}

/* Lazily builds the Filter::Pixel / Filter::Smooth light pipeline. */
static void light_smooth_make(void) {
    if (win.light_smooth) return;
    win.light_smooth = light_pipeline_build("fs_light_smooth");
}

/* The composite's bind group, made again when the targets are. */
static void composite_group_ensure(const MnLightTargets *targets) {
    if (win.composite_group && win.composite_serial == targets->serial) return;
    if (win.composite_group) wgpuBindGroupRelease(win.composite_group);
    WGPUBindGroupEntry binds[4] = {{0}};
    binds[0].binding = 0;
    binds[0].buffer = win.srgb;
    binds[0].size = sizeof mn_srgb_bits;
    binds[1].binding = 2;
    binds[1].textureView = targets->copy_view;
    binds[2].binding = 3;
    binds[2].textureView = targets->light_view;
    binds[3].binding = 4;
    binds[3].buffer = win.shape_zeros;
    binds[3].size = 8;
    WGPUBindGroupDescriptor group_descriptor = {0};
    group_descriptor.layout = win.composite_bind_layout;
    group_descriptor.entryCount = 4;
    group_descriptor.entries = binds;
    win.composite_group = wgpuDeviceCreateBindGroup(mn_gpu_device(), &group_descriptor);
    if (!win.composite_group) window_fail("can't build the pipeline that lays light");
    win.composite_serial = targets->serial;
}

/* Releases what adds light and lays it onto the frame. */
static void light_drop(void) {
    if (win.composite_group) wgpuBindGroupRelease(win.composite_group);
    if (win.composite) wgpuRenderPipelineRelease(win.composite);
    if (win.composite_pipeline_layout) {
        wgpuPipelineLayoutRelease(win.composite_pipeline_layout);
    }
    if (win.composite_bind_layout) wgpuBindGroupLayoutRelease(win.composite_bind_layout);
    if (win.composite_module) wgpuShaderModuleRelease(win.composite_module);
    if (win.light_group) wgpuBindGroupRelease(win.light_group);
    if (win.light) wgpuRenderPipelineRelease(win.light);
    if (win.light_smooth) wgpuRenderPipelineRelease(win.light_smooth);
    if (win.light_pipeline_layout) wgpuPipelineLayoutRelease(win.light_pipeline_layout);
    if (win.light_bind_layout) wgpuBindGroupLayoutRelease(win.light_bind_layout);
    if (win.light_module) wgpuShaderModuleRelease(win.light_module);
    if (win.srgb) {
        wgpuBufferDestroy(win.srgb);
        wgpuBufferRelease(win.srgb);
    }
    win.composite_group = NULL;
    win.composite = NULL;
    win.composite_pipeline_layout = NULL;
    win.composite_bind_layout = NULL;
    win.composite_module = NULL;
    win.composite_serial = 0;
    win.light_group = NULL;
    win.light = NULL;
    win.light_smooth = NULL;
    win.light_pipeline_layout = NULL;
    win.light_bind_layout = NULL;
    win.light_module = NULL;
    win.srgb = NULL;
}
#endif

static void shapes_drop(void) {
#ifdef MN_LIGHT
    light_drop();
#endif
    if (win.shape_group) wgpuBindGroupRelease(win.shape_group);
    if (win.shapes) wgpuRenderPipelineRelease(win.shapes);
    if (win.shapes_smooth) wgpuRenderPipelineRelease(win.shapes_smooth);
    if (win.shape_pipeline_layout) {
        wgpuPipelineLayoutRelease(win.shape_pipeline_layout);
    }
    if (win.shape_bind_layout) {
        wgpuBindGroupLayoutRelease(win.shape_bind_layout);
    }
    if (win.shape_module) wgpuShaderModuleRelease(win.shape_module);
    if (win.shape_uniform) {
        wgpuBufferDestroy(win.shape_uniform);
        wgpuBufferRelease(win.shape_uniform);
    }
    if (win.shape_zeros) {
        wgpuBufferDestroy(win.shape_zeros);
        wgpuBufferRelease(win.shape_zeros);
    }
    if (win.records) {
        wgpuBufferDestroy(win.records);
        wgpuBufferRelease(win.records);
    }
    free(win.uniform_staging);
    win.shape_group = NULL;
    win.shapes = NULL;
    win.shapes_smooth = NULL;
    win.shape_pipeline_layout = NULL;
    win.shape_bind_layout = NULL;
    win.shape_module = NULL;
    win.shape_uniform = NULL;
    win.uniform_stride = 0;
    win.uniform_capacity = 0;
    win.uniform_staging = NULL;
    win.shape_zeros = NULL;
    win.records = NULL;
    win.records_capacity = 0;
#ifdef MN_TEXT
    if (win.font) {
        wgpuBufferDestroy(win.font);
        wgpuBufferRelease(win.font);
    }
    win.font = NULL;
    free(win.glyphs);
    win.glyphs = NULL;
#endif
#ifdef MN_IMAGES
    if (win.image_texels) {
        wgpuBufferDestroy(win.image_texels);
        wgpuBufferRelease(win.image_texels);
    }
    if (win.image_table) {
        wgpuBufferDestroy(win.image_table);
        wgpuBufferRelease(win.image_table);
    }
    win.image_texels = NULL;
    win.image_table = NULL;
    win.image_texels_size = 0;
    win.image_table_size = 0;
#endif
}

/* The most records sent at once. With gradients the buffer keeps one spare
 * record after them, which the last instance reads as the record after its
 * own. */
static uint64_t records_limit(void) {
    uint64_t cap = mn_gpu_largest_buffer() / sizeof(MnDraw);
#ifdef MN_GRADIENTS
    cap -= 1;
#endif
#ifdef MN_RECORDS_CAP
    if (cap > (uint64_t)MN_RECORDS_CAP) cap = (uint64_t)MN_RECORDS_CAP;
#endif
    return cap;
}

/* The records a buffer of `count` records to send keeps: one more with
 * gradients. */
static uint64_t records_kept(uint64_t count) {
#ifdef MN_GRADIENTS
    return count + 1;
#else
    return count;
#endif
}

/* Whether a record is a continuation, which is sent with its head. */
static bool record_is_more(const MnDraw *record) {
    return (record->kind & MN_DRAW_KIND) == MN_DRAW_MORE;
}

/* Makes the buffer of records hold `count` records, unless it does. */
static void records_size(uint64_t count) {
    if (win.records_capacity >= count) return;
    uint64_t cap = records_limit();
    uint64_t grown = win.records_capacity ? win.records_capacity : 64;
    if (grown > cap) grown = cap;
    while (grown < count) {
        if (grown >= cap / 2) {
            grown = count;
            break;
        }
        grown *= 2;
    }
    if (grown > cap) grown = count;
    if (win.records) {
        wgpuBufferDestroy(win.records);
        wgpuBufferRelease(win.records);
    }
    WGPUBufferDescriptor descriptor = {0};
    descriptor.usage = WGPUBufferUsage_Vertex | WGPUBufferUsage_CopyDst;
    descriptor.size = records_kept(grown) * sizeof(MnDraw);
    win.records = wgpuDeviceCreateBuffer(mn_gpu_device(), &descriptor);
    if (!win.records) {
        window_fail("can't make a buffer of %llu bytes",
                    (unsigned long long)descriptor.size);
    }
    win.records_capacity = grown;
}

static uint8_t resolve_view_filter(const MnFrame *frame,
                                   const MnViewState *vs) {
    if (!vs || vs->filter == MN_FILTER_DEFAULT) return frame->default_filter;
    return vs->filter;
}

static void fill_uniform_slot(MnUniform2D *u, const MnFrame *frame,
                              const MnViewState *vs, bool force_screen_crisp) {
    memset(u, 0, sizeof *u);
    uint32_t pw = frame->width;
    uint32_t ph = frame->height;
    int64_t ww = frame->point_width;
    int64_t wh = frame->point_height;
    int64_t vp_x = frame->vp_x;
    int64_t vp_y = frame->vp_y;
    int64_t vp_w = frame->vp_w;
    int64_t vp_h = frame->vp_h;
    double vw = frame->view_w;
    double vh = frame->view_h;
    bool has_camera = !force_screen_crisp && vs && vs->has_camera;
    uint8_t filter =
        force_screen_crisp ? MN_FILTER_CRISP : resolve_view_filter(frame, vs);
    uint32_t flags = ((uint32_t)(filter & 3u)) << 4u;

    u->vp_lo_px[0] = (float)vp_x;
    u->vp_lo_px[1] = (float)vp_y;
    u->vp_hi_px[0] = (float)(vp_x + vp_w);
    u->vp_hi_px[1] = (float)(vp_y + vp_h);
    u->pixels[0] = (float)pw;
    u->pixels[1] = (float)ph;
    u->cs[0] = 1.0f;
    u->cs[1] = 0.0f;

    if (!has_camera && vp_x == 0 && vp_y == 0 && vp_w == (int64_t)pw &&
        vp_h == (int64_t)ph && vw == (double)ww && vh == (double)wh) {
        flags |= 1u;
        u->inv_px[0] = (float)ww / (float)pw;
        u->inv_px[1] = (float)wh / (float)ph;
        u->fwd_px[0] = (float)pw / (float)ww;
        u->fwd_px[1] = (float)ph / (float)wh;
        u->origin_px[0] = 0.0f;
        u->origin_px[1] = 0.0f;
        u->flags = flags;
        return;
    }

    if (!has_camera) {
        u->inv_px[0] = (float)(vw / (double)vp_w);
        u->inv_px[1] = (float)(vh / (double)vp_h);
        u->fwd_px[0] = (float)((double)vp_w / vw);
        u->fwd_px[1] = (float)((double)vp_h / vh);
        u->origin_px[0] = (float)vp_x;
        u->origin_px[1] = (float)vp_y;
        u->flags = flags;
        return;
    }

    flags |= 2u;
    MnCamera2D cam = vs->camera;
    float cx = (float)cam.x;
    float cy = (float)cam.y;
    float cz = (float)cam.zoom;
    float ca = (float)cam.angle;
    bool ok = isfinite(cam.x) && isfinite(cam.y) && isfinite(cam.zoom) &&
              isfinite(cam.angle) && cam.zoom > 0.0 && isfinite(cx) &&
              isfinite(cy) && isfinite(cz) && isfinite(ca) && cz > 0.0f;
    float inv_x = 0.0f, inv_y = 0.0f, fwd_x = 0.0f, fwd_y = 0.0f;
    if (ok) {
        inv_x = (float)(vw / ((double)vp_w * cam.zoom));
        inv_y = (float)(vh / ((double)vp_h * cam.zoom));
        fwd_x = (float)(((double)vp_w * cam.zoom) / vw);
        fwd_y = (float)(((double)vp_h * cam.zoom) / vh);
        ok = isfinite(inv_x) && isfinite(inv_y) && isfinite(fwd_x) &&
             isfinite(fwd_y) && inv_x > 0.0f && inv_y > 0.0f && fwd_x > 0.0f &&
             fwd_y > 0.0f;
    }
    if (!ok) {
        flags |= 8u;
        u->flags = flags;
        return;
    }
    u->inv_px[0] = inv_x;
    u->inv_px[1] = inv_y;
    u->fwd_px[0] = fwd_x;
    u->fwd_px[1] = fwd_y;
    u->origin_px[0] = (float)((double)vp_x + (double)vp_w * 0.5);
    u->origin_px[1] = (float)((double)vp_y + (double)vp_h * 0.5);
    u->cam_pos[0] = cx;
    u->cam_pos[1] = cy;
    uint32_t abits = f32_to_u32(ca);
    if ((abits & 0x7f800000u) != 0u) {
        float s = 0.0f, c = 1.0f;
        mn_u32_sincosf(abits, &s, &c);
        u->cs[0] = c;
        u->cs[1] = s;
        flags |= 4u;
    }
    u->flags = flags;
}

/* Begins a render pass into `target`, cleared to `clear` or, when
 * that is NULL, keeping what it holds, and restores `state`. */
static WGPURenderPassEncoder frame_pass(WGPUCommandEncoder encoder,
                                        WGPUTextureView target,
                                        const MnColor *clear,
                                        const PassState *state) {
    WGPURenderPassColorAttachment attachment = {0};
    attachment.view = target;
    attachment.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    attachment.loadOp = clear ? WGPULoadOp_Clear : WGPULoadOp_Load;
    attachment.storeOp = WGPUStoreOp_Store;
    if (clear) {
        attachment.clearValue = (WGPUColor){clear->r / 255.0, clear->g / 255.0,
                                            clear->b / 255.0, 1.0};
    }
    WGPURenderPassDescriptor pass_descriptor = {0};
    pass_descriptor.colorAttachmentCount = 1;
    pass_descriptor.colorAttachments = &attachment;
    WGPURenderPassEncoder pass =
        wgpuCommandEncoderBeginRenderPass(encoder, &pass_descriptor);
    wgpuRenderPassEncoderSetPipeline(pass, state->pipeline);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, state->group, 1, &state->dyn_offset);
    wgpuRenderPassEncoderSetScissorRect(pass, state->scissor_x,
                                        state->scissor_y, state->scissor_w,
                                        state->scissor_h);
    return pass;
}

/* Sends `count` records at `records` to the buffer of records, at places no
 * recorded command reads, and draws them. When the buffer is full, the
 * commands so far are submitted and recording goes on in a new encoder and
 * pass with `state` restored. */
static void records_send(WGPUCommandEncoder *encoder, WGPURenderPassEncoder *pass,
                         WGPUTextureView target, const PassState *state,
                         uint64_t *used, const MnDraw *records, uint64_t count) {
    uint64_t done = 0;
    while (done < count) {
        uint64_t n = count - done;
        if (n > win.records_capacity - *used) {
            n = win.records_capacity - *used;
            /* A chunk never ends between a head and its continuation. */
            if (n > 0 && record_is_more(&records[done + n])) n--;
        }
        if (n == 0) {
            wgpuRenderPassEncoderEnd(*pass);
            wgpuRenderPassEncoderRelease(*pass);
            mn_gpu_device_submit_commands(wgpuCommandEncoderFinish(*encoder, NULL), false);
            wgpuCommandEncoderRelease(*encoder);
            *encoder = wgpuDeviceCreateCommandEncoder(mn_gpu_device(), NULL);
            *pass = frame_pass(*encoder, target, NULL, state);
            *used = 0;
            continue;
        }
        uint64_t offset = *used * sizeof(MnDraw);
        uint64_t bytes = n * sizeof(MnDraw);
        wgpuQueueWriteBuffer(mn_gpu_queue(), win.records, offset, records + done,
                             (size_t)bytes);
        wgpuRenderPassEncoderSetVertexBuffer(*pass, 0, win.records, offset, bytes);
#ifdef MN_GRADIENTS
        wgpuRenderPassEncoderSetVertexBuffer(*pass, 1, win.records,
                                             offset + sizeof(MnDraw), bytes);
#endif
        wgpuRenderPassEncoderDraw(*pass, 4, (uint32_t)n, 0, 0);
        *used += n;
        done += n;
    }
}

#ifdef MN_TEXT
/* The code point that begins at `*at` in the `length` bytes of `text`,
 * with `*at` moved past it. A byte that does not begin a character in
 * UTF-8 is a character of its own, beyond the font. */
static uint32_t text_next(const unsigned char *text, size_t length, size_t *at) {
    unsigned char lead = text[*at];
    size_t more = lead < 0x80 ? 0 : (lead & 0xE0) == 0xC0 ? 1 : (lead & 0xF0) == 0xE0 ? 2
                : (lead & 0xF8) == 0xF0 ? 3 : 4;
    if (more == 0) {
        *at += 1;
        return lead;
    }
    if (more == 4 || *at + more >= length) {
        *at += 1;
        return 0xFFFD;
    }
    uint32_t code = lead & (0x3Fu >> more);
    for (size_t k = 1; k <= more; k++) {
        unsigned char next = text[*at + k];
        if ((next & 0xC0) != 0x80) {
            *at += 1;
            return 0xFFFD;
        }
        code = code << 6 | (next & 0x3Fu);
    }
    *at += more + 1;
    return code;
}

/* A record of text: whether it draws, and its numbers and bytes. */
typedef struct TextRecord {
    float x, y, u;
    const unsigned char *bytes;
    size_t length;
} TextRecord;

static bool text_record(const MnFrame *frame, const MnDraw *record, TextRecord *text) {
    uint32_t place[2];
    memcpy(&place[0], &record->n[3], sizeof place[0]);
    memcpy(&place[1], &record->n[4], sizeof place[1]);
    float x = record->n[0], y = record->n[1], size = record->n[2];
    if (isnan(x) || isnan(y) || !(size > 0.0f)) return false;
    if (place[0] > frame->text_length || place[1] > frame->text_length - place[0]) {
        return false;
    }
    text->x = x;
    text->y = y;
    text->u = size / 12.0f;
    text->bytes = (const unsigned char *)frame->text + place[0];
    text->length = place[1];
    return true;
}

/* Whether a character shows a glyph: all but a space, U+00A0 and a line's
 * end. */
static bool text_shows(uint32_t code) {
    return code != ' ' && code != 0xA0 && code != '\n';
}

/* The number of records a span's records become: each record of text one
 * for each character that shows a glyph, any other one. */
static uint64_t span_glyph_count(const MnFrame *frame, const MnSpan *span, bool *texts) {
    uint64_t count = 0;
    *texts = false;
    for (size_t r = 0; r < span->count; r++) {
        const MnDraw *record = &span->records[r];
        if (record->kind != MN_DRAW_TEXT) {
            count++;
            continue;
        }
        *texts = true;
        TextRecord text;
        if (!text_record(frame, record, &text)) continue;
        for (size_t at = 0; at < text.length;) {
            if (text_shows(text_next(text.bytes, text.length, &at))) count++;
        }
    }
    return count;
}

/* Sends a span's records with each record of text replaced by the records
 * of its glyphs, GLYPHS_AT_ONCE at a time. */
static void span_send_glyphs(WGPUCommandEncoder *encoder, WGPURenderPassEncoder *pass,
                             WGPUTextureView target, const PassState *state,
                             uint64_t *used, const MnFrame *frame,
                             const MnSpan *span) {
    if (!win.glyphs) win.glyphs = mn_realloc(NULL, GLYPHS_AT_ONCE * sizeof(MnDraw));
    uint64_t made = 0;
    for (size_t r = 0; r < span->count; r++) {
        const MnDraw *record = &span->records[r];
        if (record->kind != MN_DRAW_TEXT) {
            /* A head and its continuation go in one batch. */
            size_t take =
                r + 1 < span->count && record_is_more(&span->records[r + 1]) ? 2 : 1;
            if (made + take > GLYPHS_AT_ONCE) {
                records_send(encoder, pass, target, state, used, win.glyphs, made);
                made = 0;
            }
            memcpy(&win.glyphs[made], record, take * sizeof(MnDraw));
            made += take;
            r += take - 1;
            if (made == GLYPHS_AT_ONCE) {
                records_send(encoder, pass, target, state, used, win.glyphs, made);
                made = 0;
            }
            continue;
        }
        TextRecord text;
        if (!text_record(frame, record, &text)) continue;
        uint32_t column = 0, row = 0;
        for (size_t at = 0; at < text.length;) {
            uint32_t code = text_next(text.bytes, text.length, &at);
            if (code == '\n') {
                column = 0;
                row += 12;
                continue;
            }
            if (text_shows(code)) {
                uint32_t glyph = code < 256 ? mn_font_glyph[code] : MN_FONT_REPLACEMENT;
                MnDraw *out = &win.glyphs[made++];
                memset(out, 0, sizeof *out);
                out->kind = GLYPH_KIND;
                out->n[0] = text.x;
                out->n[1] = text.y;
                out->n[2] = text.u;
                memcpy(&out->n[3], &glyph, sizeof glyph);
                memcpy(&out->n[4], &column, sizeof column);
                memcpy(&out->n[5], &row, sizeof row);
                out->color = record->color;
                if (made == GLYPHS_AT_ONCE) {
                    records_send(encoder, pass, target, state, used, win.glyphs, made);
                    made = 0;
                }
            }
            column += 6;
        }
    }
    records_send(encoder, pass, target, state, used, win.glyphs, made);
}
#endif

#ifdef MN_LIGHT
/* Whether the draws of a span add light. */
static bool span_adds_light(const MnFrame *frame, const MnSpan *span) {
    return span->view < frame->view_count &&
           frame->views[span->view].blend == MN_BLEND_ADD;
}

/* The light step of the layer whose spans are `first` to `end`, after its
 * other spans are on the frame: ends the frame's pass, clears the light
 * target and adds the layer's light spans into it, copies the viewport of
 * the frame, lays the light onto it, and opens the frame's pass again with
 * `state`. */
static void light_layer(WGPUCommandEncoder *encoder, WGPURenderPassEncoder *pass,
                        WGPUTextureView target, const PassState *state, uint64_t *used,
                        const MnFrame *frame, size_t first, size_t end) {
    while (first < end && !span_adds_light(frame, &frame->spans[first])) first++;
    if (first == end) return;
    wgpuRenderPassEncoderEnd(*pass);
    wgpuRenderPassEncoderRelease(*pass);
    MnLightTargets targets;
    mn_render_light_targets(&targets);
    composite_group_ensure(&targets);

    const MnSpan *head = &frame->spans[first];
    PassState light_state = *state;
    light_state.group = win.light_group;
    light_state.pipeline =
        resolve_view_filter(frame, &frame->views[head->view]) != MN_FILTER_CRISP
            ? win.light_smooth
            : win.light;
    light_state.dyn_offset = head->view * win.uniform_stride;
    static const MnColor dark = {0, 0, 0, 255};
    *pass = frame_pass(*encoder, targets.light_view, &dark, &light_state);
    for (size_t s = first; s < end; s++) {
        const MnSpan *span = &frame->spans[s];
        if (!span_adds_light(frame, span)) continue;
        uint8_t filter = resolve_view_filter(frame, &frame->views[span->view]);
        WGPURenderPipeline want = filter != MN_FILTER_CRISP ? win.light_smooth : win.light;
        uint32_t offset = span->view * win.uniform_stride;
        if (want != light_state.pipeline) {
            light_state.pipeline = want;
            wgpuRenderPassEncoderSetPipeline(*pass, want);
        }
        if (offset != light_state.dyn_offset) {
            light_state.dyn_offset = offset;
            wgpuRenderPassEncoderSetBindGroup(*pass, 0, light_state.group, 1, &offset);
        }
        if (!span->records) {
            uint64_t bytes = (uint64_t)span->count * sizeof(MnDraw);
            if (bytes == 0) continue;
            wgpuRenderPassEncoderSetVertexBuffer(*pass, 0, mn_gpu_records(&span->on_device),
                                                 0, bytes);
#ifdef MN_GRADIENTS
            wgpuRenderPassEncoderSetVertexBuffer(*pass, 1, mn_gpu_records(&span->on_device),
                                                 sizeof(MnDraw), bytes);
#endif
            wgpuRenderPassEncoderDraw(*pass, 4, (uint32_t)span->count, 0, 0);
            continue;
        }
        if (span->count != 0) mn_gpu_uploads++;
        records_send(encoder, pass, targets.light_view, &light_state, used, span->records,
                     span->count);
    }
    wgpuRenderPassEncoderEnd(*pass);
    wgpuRenderPassEncoderRelease(*pass);

    if (frame->vp_w > 0 && frame->vp_h > 0) {
        WGPUTexelCopyTextureInfo from = {0};
        from.texture = targets.frame;
        from.origin = (WGPUOrigin3D){(uint32_t)frame->vp_x, (uint32_t)frame->vp_y, 0};
        from.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyTextureInfo to = from;
        to.texture = targets.copy;
        WGPUExtent3D size = {(uint32_t)frame->vp_w, (uint32_t)frame->vp_h, 1};
        wgpuCommandEncoderCopyTextureToTexture(*encoder, &from, &to, &size);

        WGPURenderPassColorAttachment attachment = {0};
        attachment.view = target;
        attachment.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
        attachment.loadOp = WGPULoadOp_Load;
        attachment.storeOp = WGPUStoreOp_Store;
        WGPURenderPassDescriptor pass_descriptor = {0};
        pass_descriptor.colorAttachmentCount = 1;
        pass_descriptor.colorAttachments = &attachment;
        WGPURenderPassEncoder composite =
            wgpuCommandEncoderBeginRenderPass(*encoder, &pass_descriptor);
        wgpuRenderPassEncoderSetPipeline(composite, win.composite);
        wgpuRenderPassEncoderSetBindGroup(composite, 0, win.composite_group, 0, NULL);
        wgpuRenderPassEncoderSetScissorRect(composite, state->scissor_x, state->scissor_y,
                                            state->scissor_w, state->scissor_h);
        wgpuRenderPassEncoderDraw(composite, 3, 1, 0, 0);
        wgpuRenderPassEncoderEnd(composite);
        wgpuRenderPassEncoderRelease(composite);
    }
    *pass = frame_pass(*encoder, target, NULL, state);
}
#endif

/* Records the 2D rendering of `frame` into `target`: letterbox/background
 * clear, scissor clipping to the logical viewport, then each span's records
 * in order, switching pipelines and dynamic uniform offsets per view state.
 * With light, a layer's light spans are added after its other spans, and
 * laid onto the frame before the next layer. */
WGPUCommandEncoder mn_render_2d_record(WGPUCommandEncoder encoder,
                                       WGPUTextureView target,
                                       const MnFrame *frame) {
    shapes_make();

    bool has_bars = !(frame->vp_x == 0 && frame->vp_y == 0 &&
                      frame->vp_w == (int64_t)frame->width &&
                      frame->vp_h == (int64_t)frame->height);
    bool need_bg_fill =
        has_bars && (frame->letterbox.r != frame->background.r ||
                     frame->letterbox.g != frame->background.g ||
                     frame->letterbox.b != frame->background.b);

    size_t view_slots = frame->view_count > 0 ? frame->view_count : 1;
    size_t bg_slot = view_slots;
    size_t total_slots = view_slots + (need_bg_fill ? 1 : 0);
    shape_uniform_ensure(total_slots);

    bool need_smooth = false;
    if (frame->view_count == 0) {
        MnUniform2D u;
        fill_uniform_slot(&u, frame, NULL, false);
        memcpy(win.uniform_staging, &u, sizeof u);
    } else {
        for (size_t i = 0; i < frame->view_count; i++) {
            MnUniform2D u;
            fill_uniform_slot(&u, frame, &frame->views[i], false);
            memcpy(win.uniform_staging + i * (size_t)win.uniform_stride, &u,
                   sizeof u);
            if (resolve_view_filter(frame, &frame->views[i]) != MN_FILTER_CRISP) {
                need_smooth = true;
            }
        }
    }
    if (need_bg_fill) {
        MnUniform2D u;
        fill_uniform_slot(&u, frame, NULL, true);
        memcpy(win.uniform_staging + bg_slot * (size_t)win.uniform_stride, &u,
               sizeof u);
    }
    if (need_smooth) shapes_smooth_make();

    size_t upload_bytes = total_slots * (size_t)win.uniform_stride;
    wgpuQueueWriteBuffer(mn_gpu_queue(), win.shape_uniform, 0,
                         win.uniform_staging, upload_bytes);

#ifdef MN_TEXT
    bool stack_texts[64];
    uint64_t stack_counts[64];
    bool *span_texts = frame->span_count <= 64
                           ? stack_texts
                           : mn_malloc(mn_mul(frame->span_count, sizeof(bool)));
    uint64_t *span_counts =
        frame->span_count <= 64
            ? stack_counts
            : mn_malloc(mn_mul(frame->span_count, sizeof(uint64_t)));
#endif
    uint64_t total = need_bg_fill ? 1 : 0;
    for (size_t s = 0; s < frame->span_count; s++) {
        if (!frame->spans[s].records) continue;
#ifdef MN_TEXT
        span_counts[s] = span_glyph_count(frame, &frame->spans[s], &span_texts[s]);
        total += span_counts[s];
#else
        total += frame->spans[s].count;
#endif
    }
    uint64_t most = records_limit();
    if (most > total) most = total;
    if (most != 0) records_size(most);

#ifdef MN_LIGHT
    bool light_smooth = false;
    bool lit = false;
    for (size_t s = 0; s < frame->span_count; s++) {
        const MnSpan *span = &frame->spans[s];
        if (!span_adds_light(frame, span)) continue;
        lit = true;
        if (resolve_view_filter(frame, &frame->views[span->view]) != MN_FILTER_CRISP) {
            light_smooth = true;
        }
    }
    if (lit) light_make();
    if (light_smooth) light_smooth_make();
    size_t layer_first = 0;
    bool layer_lit = false;
#endif

    PassState pass_state = {0};
    pass_state.group = win.shape_group;
    pass_state.scissor_x = (uint32_t)frame->vp_x;
    pass_state.scissor_y = (uint32_t)frame->vp_y;
    pass_state.scissor_w = (uint32_t)frame->vp_w;
    pass_state.scissor_h = (uint32_t)frame->vp_h;
    if (need_bg_fill) {
        pass_state.pipeline = win.shapes;
        pass_state.dyn_offset = (uint32_t)(bg_slot * (size_t)win.uniform_stride);
    } else {
        uint8_t f0 = frame->view_count > 0
                         ? resolve_view_filter(frame, &frame->views[0])
                         : frame->default_filter;
        pass_state.pipeline =
            (f0 != MN_FILTER_CRISP && win.shapes_smooth) ? win.shapes_smooth : win.shapes;
        pass_state.dyn_offset = 0;
    }

    const MnColor *clear_color =
        need_bg_fill ? &frame->letterbox : &frame->background;
    WGPURenderPassEncoder pass =
        frame_pass(encoder, target, clear_color, &pass_state);
    uint64_t used = 0;

    if (need_bg_fill) {
        MnDraw bg_rect = {0};
        bg_rect.kind = MN_DRAW_RECT;
        bg_rect.n[0] = -1.0f;
        bg_rect.n[1] = -1.0f;
        bg_rect.n[2] = (float)frame->view_w + 2.0f;
        bg_rect.n[3] = (float)frame->view_h + 2.0f;
        bg_rect.color = (MnColor){frame->background.r, frame->background.g,
                                  frame->background.b, 255};
        records_send(&encoder, &pass, target, &pass_state, &used, &bg_rect, 1);
    }

    for (size_t s = 0; s < frame->span_count; s++) {
        const MnSpan *span = &frame->spans[s];
        uint32_t view_idx = span->view < frame->view_count ? span->view : 0;
#ifdef MN_LIGHT
        /* A layer's light is laid onto the frame before the next layer. */
        if (s > layer_first && frame->view_count > 0 &&
            frame->views[view_idx].layer !=
                frame->views[frame->spans[layer_first].view].layer) {
            if (layer_lit) {
                light_layer(&encoder, &pass, target, &pass_state, &used, frame,
                            layer_first, s);
            }
            layer_first = s;
            layer_lit = false;
        }
        if (span_adds_light(frame, span)) {
            layer_lit = true;
            continue;
        }
#endif
        uint8_t filter = frame->view_count > 0
                             ? resolve_view_filter(frame, &frame->views[view_idx])
                             : frame->default_filter;
        WGPURenderPipeline want_pipe =
            filter != MN_FILTER_CRISP ? win.shapes_smooth : win.shapes;
        uint32_t want_offset = view_idx * win.uniform_stride;
        if (want_pipe != pass_state.pipeline) {
            pass_state.pipeline = want_pipe;
            wgpuRenderPassEncoderSetPipeline(pass, want_pipe);
        }
        if (want_offset != pass_state.dyn_offset) {
            pass_state.dyn_offset = want_offset;
            wgpuRenderPassEncoderSetBindGroup(pass, 0, win.shape_group, 1,
                                              &want_offset);
        }
        if (!span->records) {
            /* Records a block wrote on the device are drawn where they are. */
            uint64_t bytes = (uint64_t)span->count * sizeof(MnDraw);
            if (bytes == 0) continue;
            wgpuRenderPassEncoderSetVertexBuffer(pass, 0, mn_gpu_records(&span->on_device),
                                                 0, bytes);
#ifdef MN_GRADIENTS
            /* midnight_gpu.c keeps a spare record after a table's records. */
            wgpuRenderPassEncoderSetVertexBuffer(pass, 1, mn_gpu_records(&span->on_device),
                                                 sizeof(MnDraw), bytes);
#endif
            wgpuRenderPassEncoderDraw(pass, 4, (uint32_t)span->count, 0, 0);
            continue;
        }
#ifdef MN_TEXT
        /* A span's records of text become the records of their glyphs; a
         * span is sent when it has a record after that. */
        if (span_texts[s]) {
            if (span_counts[s] != 0) {
                mn_gpu_uploads++;
                span_send_glyphs(&encoder, &pass, target, &pass_state, &used, frame, span);
            }
            continue;
        }
#endif
        if (span->count != 0) mn_gpu_uploads++;
        records_send(&encoder, &pass, target, &pass_state, &used, span->records,
                     span->count);
    }
#ifdef MN_LIGHT
    if (layer_lit) {
        light_layer(&encoder, &pass, target, &pass_state, &used, frame, layer_first,
                    frame->span_count);
    }
#endif
#ifdef MN_TEXT
    if (span_texts != stack_texts) {
        free(span_texts);
        free(span_counts);
    }
#endif
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    return encoder;
}

void mn_render_2d_finish(void) { shapes_drop(); }
