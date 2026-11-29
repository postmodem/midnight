/*
 * The window and its frames. See midnight_window.h.
 */

#include "midnight_window.h"
#include "midnight_gpu.h"

#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <SDL3/SDL.h>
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

#ifdef MN_IMAGES
#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wc23-extensions"
#endif
static const uint8_t mn_image_bytes[] = {
#embed "midnight_images.bin"
};
#if defined(__clang__)
#pragma clang diagnostic pop
#endif
#endif

static struct {
    /* The frame texture and the number of the frame it holds, when
     * `holds`. */
    WGPUTexture texture;
    WGPUTextureView view;
    uint32_t width;
    uint32_t height;
    uint64_t drawn;
    bool holds;
    /* What renders shapes: the pipeline, its uniform buffer and their
     * binding, and the buffer that records from CPU memory are sent to,
     * with how many it holds. */
    WGPURenderPipeline shapes;
    WGPUBuffer shape_uniform;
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
#endif
    /* Where the frame is copied to be read back, and its size in bytes. */
    WGPUBuffer readback;
    uint64_t readback_size;

    /* SDL's video part has been started. */
    bool sdl;
    /* The shown window, NULL when there is none; the surface on it and how
     * the surface is configured. */
    SDL_Window *window;
    WGPUSurface surface;
    WGPUSurfaceConfiguration config;
#ifdef __APPLE__
    SDL_MetalView metal;
#endif
    /* SDL says the window is hidden, minimized or occluded. */
    bool hidden;
    /* What draws the frame texture over the surface: made for the format
     * in `blit_format`, and a binding of the texture, remade with it. */
    WGPUTextureFormat blit_format;
    WGPUBindGroupLayout blit_layout;
    WGPURenderPipeline blit;
    WGPUBindGroup blit_group;
    /* What mn_window_show returns. */
    char how[64];
    char reason[300];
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

/* ---- The frame ----------------------------------------------------------- */

/* Renders the records of a frame. Each record is an instance of six
 * vertices: the smallest upright rectangle of pixels that holds its shape,
 * one pixel larger on every side and cut to the frame. The fragment stage
 * decides which pixels the shape covers, from the pixel's center in
 * points, by the tests of the reference's "Which pixels a shape covers".
 * Every product there passes through `mul`, an exclusive-or of its bits
 * with a word that is zero and known only when the shader runs, so that
 * each operation is rounded on its own. */
static const char *SHAPE_WGSL =
    "struct U {\n"
    "  inv: vec2<f32>,\n"    /* points a pixel, width / pixel_width */
    "  scale: vec2<f32>,\n"  /* pixels a point, for the rectangle of pixels */
    "  pixels: vec2<f32>,\n" /* the frame's size in pixels */
    "  _pad0: u32,\n"
    "  _pad1: u32,\n"
    "};\n"
    "@group(0) @binding(0) var<uniform> u: U;\n"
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
    "@group(0) @binding(4) var<storage, read> mn_z: array<u32, 2>;\n"
    "\n"
    "struct V {\n"
    "  @builtin(position) pos: vec4<f32>,\n"
    "  @location(0) @interpolate(flat) a: vec4<u32>,\n"
    "  @location(1) @interpolate(flat) b: vec4<u32>,\n"
    "  @location(2) @interpolate(flat) cs: vec2<f32>,\n"
    "};\n"
    "\n"
    "fn is_nan(bits: u32) -> bool {\n"
    "  return (bits & 0x7f800000u) == 0x7f800000u && (bits & 0x007fffffu) != 0u;\n"
    "}\n"
    "\n"
    "fn mul(x: f32, y: f32) -> f32 {\n"
    "  let a = bitcast<f32>(bitcast<u32>(x) ^ mn_z[0]);\n"
    "  let b = bitcast<f32>(bitcast<u32>(y) ^ mn_z[1]);\n"
    "  return bitcast<f32>(bitcast<u32>(a * b) ^ mn_z[0]);\n"
    "}\n"
    "\n"
    "fn add(x: f32, y: f32) -> f32 {\n"
    "  let a = bitcast<f32>(bitcast<u32>(x) ^ mn_z[0]);\n"
    "  let b = bitcast<f32>(bitcast<u32>(y) ^ mn_z[1]);\n"
    "  return bitcast<f32>(bitcast<u32>(a + b) ^ mn_z[0]);\n"
    "}\n"
    "\n"
    "fn sub(x: f32, y: f32) -> f32 {\n"
    "  let a = bitcast<f32>(bitcast<u32>(x) ^ mn_z[0]);\n"
    "  let b = bitcast<f32>(bitcast<u32>(y) ^ mn_z[1]);\n"
    "  return bitcast<f32>(bitcast<u32>(a - b) ^ mn_z[0]);\n"
    "}\n"
    "\n"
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
    "@vertex\n"
    "fn vs(@builtin(vertex_index) vi: u32, @location(0) a: vec4<u32>,\n"
    "      @location(1) b: vec4<u32>) -> V {\n"
    "  let kind = a.x;\n"
    "  let p = array<f32, 6>(bitcast<f32>(a.y), bitcast<f32>(a.z), bitcast<f32>(a.w),\n"
    "                        bitcast<f32>(b.x), bitcast<f32>(b.y), bitcast<f32>(b.z));\n"
    "  var shown = kind >= 1u && kind <= 4u && !(is_nan(a.y) || is_nan(a.z) ||\n"
    "    is_nan(a.w) || is_nan(b.x) || is_nan(b.y) || is_nan(b.z));\n"
    "  var lo = vec2<f32>(0.0, 0.0);\n"
    "  var hi = vec2<f32>(0.0, 0.0);\n"
    "  var cs = vec2<f32>(1.0, 0.0);\n"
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
    "    case 3u: {\n"
    "      shown = shown && p[4] > 0.0;\n"
    "      let h = p[4] * 0.5;\n"
    "      lo = vec2<f32>(min(p[0], p[2]) - h, min(p[1], p[3]) - h);\n"
    "      hi = vec2<f32>(max(p[0], p[2]) + h, max(p[1], p[3]) + h);\n"
    "    }\n"
    "    case 4u: {\n"
    "      lo = vec2<f32>(min(min(p[0], p[2]), p[4]), min(min(p[1], p[3]), p[5]));\n"
    "      hi = vec2<f32>(max(max(p[0], p[2]), p[4]), max(max(p[1], p[3]), p[5]));\n"
    "    }\n"
#ifdef MN_TEXT
    /* A glyph: its cell, six columns and twelve rows of the font's
     * pixels. */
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
    "          }\n"
    "        }\n"
    "      }\n"
    "    }\n"
#endif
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
    "        }\n"
    "      }\n"
    "    }\n"
    "    default: {\n"
    "    }\n"
    "  }\n"
    "  var plo = vec2<f32>(0.0, 0.0);\n"
    "  var phi = u.pixels;\n"
    "  if (!is_nan(bitcast<u32>(lo.x))) {\n"
    "    plo.x = clamp(floor(lo.x * u.scale.x) - 1.0, 0.0, u.pixels.x);\n"
    "  }\n"
    "  if (!is_nan(bitcast<u32>(lo.y))) {\n"
    "    plo.y = clamp(floor(lo.y * u.scale.y) - 1.0, 0.0, u.pixels.y);\n"
    "  }\n"
    "  if (!is_nan(bitcast<u32>(hi.x))) {\n"
    "    phi.x = clamp(ceil(hi.x * u.scale.x) + 1.0, 0.0, u.pixels.x);\n"
    "  }\n"
    "  if (!is_nan(bitcast<u32>(hi.y))) {\n"
    "    phi.y = clamp(ceil(hi.y * u.scale.y) + 1.0, 0.0, u.pixels.y);\n"
    "  }\n"
    "  let k = vec2<bool>(vi == 1u || vi == 4u || vi == 5u, vi == 2u || vi == 3u || vi == 5u);\n"
    "  let px = select(plo, phi, k);\n"
    "  var o: V;\n"
    "  o.pos = vec4<f32>(px.x * 2.0 / u.pixels.x - 1.0, 1.0 - px.y * 2.0 / u.pixels.y, 0.0, 1.0);\n"
    "  if (!shown) {\n"
    "    o.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);\n"
    "  }\n"
    "  o.a = a;\n"
    "  o.b = b;\n"
    "  o.cs = cs;\n"
    "  return o;\n"
    "}\n"
    "\n"
    /* Whether a center exactly on an edge of direction d, with the inside
     * on its right, counts: a left edge or a top edge, y down. */
    "fn on_edge_counts(d: vec2<f32>) -> bool {\n"
    "  return d.y < 0.0 || (d.y == 0.0 && d.x > 0.0);\n"
    "}\n"
    "\n"
    /* The test of the edge from a to b at c, computed from the edge's two
     * ends in one order whichever way it runs. */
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
    "\n"
#ifdef MN_TEXT
    /* The bound before column (or row) i of the font's pixels in a text
     * from o whose pixels are s points: one product, then one sum. */
    "fn text_edge(o: f32, i: i32, s: f32) -> f32 {\n"
    "  return o + mul(f32(i), s);\n"
    "}\n"
    "\n"
    /* The column (or row) e from lo - 1 to hi with text_edge(e) <= p <
     * text_edge(e + 1): lo - 1 when p is before the bound of lo, hi when
     * it is at or after the bound of hi. A division gives a first guess;
     * the tests of the bounds move it to the answer, a step at a time. */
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
#endif
    "@fragment\n"
    "fn fs(v: V) -> @location(0) vec4<f32> {\n"
    "  let c = vec2<f32>(mul(v.pos.x, u.inv.x), mul(v.pos.y, u.inv.y));\n"
    "  let n0 = bitcast<f32>(v.a.y);\n"
    "  let n1 = bitcast<f32>(v.a.z);\n"
    "  let n2 = bitcast<f32>(v.a.w);\n"
    "  let n3 = bitcast<f32>(v.b.x);\n"
    "  let n4 = bitcast<f32>(v.b.y);\n"
    "  let n5 = bitcast<f32>(v.b.z);\n"
    "  var inside = false;\n"
#ifdef MN_IMAGES
    "  var color = v.b.w;\n"
#endif
    "  switch v.a.x {\n"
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
    "    }\n"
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
    "          if (v.a.x == 8u && (v.b.z & 0x7f800000u) != 0u) {\n"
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
    "    case 9u: {\n"
    "      var q = c;\n"
    "      if ((v.b.y & 0x7f800000u) != 0u) {\n"
    "        let cx = add(n0, mul(n2, 0.5));\n"
    "        let cy = add(n1, mul(n3, 0.5));\n"
    "        q = inv_rotate(c, vec2<f32>(cx, cy), v.cs);\n"
    "      }\n"
    "      inside = n0 <= q.x && q.x < add(n0, n2) && n1 <= q.y && q.y < add(n1, n3);\n"
    "    }\n"
    "    default: {\n"
    "    }\n"
    "  }\n"
    "  if (!inside) {\n"
    "    discard;\n"
    "  }\n"
#ifdef MN_IMAGES
    "  return unpack4x8unorm(color);\n"
#else
    "  return unpack4x8unorm(v.b.w);\n"
#endif
    "}\n";

static WGPUShaderModule shader_module(const char *code) {
    WGPUShaderSourceWGSL source = {0};
    source.chain.sType = WGPUSType_ShaderSourceWGSL;
    source.code = view(code);
    WGPUShaderModuleDescriptor descriptor = {0};
    descriptor.nextInChain = &source.chain;
    return wgpuDeviceCreateShaderModule(mn_gpu_device(), &descriptor);
}

/* Makes the shape pipeline, its uniform buffer and their binding, unless
 * they are made. */
static void shapes_make(void) {
    if (win.shapes) return;
    WGPUDevice device = mn_gpu_device();
    WGPUShaderModule module = shader_module(SHAPE_WGSL);

    WGPUBufferDescriptor uniform_descriptor = {0};
    uniform_descriptor.usage = WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst;
    uniform_descriptor.size = 32;
    win.shape_uniform = wgpuDeviceCreateBuffer(device, &uniform_descriptor);
    if (!win.shape_uniform) window_fail("can't make a buffer of 32 bytes");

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
    uint64_t texels_size = sizeof mn_image_bytes;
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
#endif
    WGPUBindGroupLayoutEntry entries[BINDINGS] = {0};
    uint32_t entry_count = 0;
    entries[entry_count].binding = 0;
    entries[entry_count].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment;
    entries[entry_count].buffer.type = WGPUBufferBindingType_Uniform;
    entries[entry_count].buffer.minBindingSize = 32;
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
    WGPUBindGroupLayout layout = wgpuDeviceCreateBindGroupLayout(device, &layout_descriptor);
    if (!layout) window_fail("can't build the pipeline that draws shapes");
    WGPUPipelineLayoutDescriptor pipeline_layout_descriptor = {0};
    pipeline_layout_descriptor.bindGroupLayoutCount = 1;
    pipeline_layout_descriptor.bindGroupLayouts = &layout;
    WGPUPipelineLayout pipeline_layout =
        wgpuDeviceCreatePipelineLayout(device, &pipeline_layout_descriptor);
    if (!pipeline_layout) window_fail("can't build the pipeline that draws shapes");

    WGPUBindGroupEntry binds[BINDINGS] = {0};
    uint32_t bind_count = 0;
    binds[bind_count].binding = 0;
    binds[bind_count].buffer = win.shape_uniform;
    binds[bind_count].size = 32;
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
    binds[bind_count].size = texels_size;
    bind_count++;
    binds[bind_count].binding = 3;
    binds[bind_count].buffer = win.image_table;
    binds[bind_count].size = table_size;
    bind_count++;
#endif
    binds[bind_count].binding = 4;
    binds[bind_count].buffer = win.shape_zeros;
    binds[bind_count].size = 8;
    bind_count++;
    WGPUBindGroupDescriptor group_descriptor = {0};
    group_descriptor.layout = layout;
    group_descriptor.entryCount = bind_count;
    group_descriptor.entries = binds;
    win.shape_group = wgpuDeviceCreateBindGroup(device, &group_descriptor);
    if (!win.shape_group) window_fail("can't build the pipeline that draws shapes");

    /* A record: the kind and the first three numbers, then the other three
     * and the color, each as 32-bit words. */
    WGPUVertexAttribute attributes[2] = {0};
    attributes[0].format = WGPUVertexFormat_Uint32x4;
    attributes[0].offset = 0;
    attributes[0].shaderLocation = 0;
    attributes[1].format = WGPUVertexFormat_Uint32x4;
    attributes[1].offset = 16;
    attributes[1].shaderLocation = 1;
    WGPUVertexBufferLayout records = {0};
    records.stepMode = WGPUVertexStepMode_Instance;
    records.arrayStride = sizeof(MnDraw);
    records.attributeCount = 2;
    records.attributes = attributes;

    /* The color over the frame by its alpha; the frame's alpha stays. */
    WGPUBlendState blend = {0};
    blend.color.operation = WGPUBlendOperation_Add;
    blend.color.srcFactor = WGPUBlendFactor_SrcAlpha;
    blend.color.dstFactor = WGPUBlendFactor_OneMinusSrcAlpha;
    blend.alpha.operation = WGPUBlendOperation_Add;
    blend.alpha.srcFactor = WGPUBlendFactor_Zero;
    blend.alpha.dstFactor = WGPUBlendFactor_One;
    WGPUColorTargetState target = {0};
    target.format = WGPUTextureFormat_RGBA8Unorm;
    target.blend = &blend;
    target.writeMask = WGPUColorWriteMask_All;
    WGPUFragmentState fragment = {0};
    fragment.module = module;
    fragment.entryPoint = view("fs");
    fragment.targetCount = 1;
    fragment.targets = &target;
    WGPURenderPipelineDescriptor descriptor = {0};
    descriptor.layout = pipeline_layout;
    descriptor.vertex.module = module;
    descriptor.vertex.entryPoint = view("vs");
    descriptor.vertex.bufferCount = 1;
    descriptor.vertex.buffers = &records;
    descriptor.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    descriptor.primitive.cullMode = WGPUCullMode_None;
    descriptor.multisample.count = 1;
    descriptor.multisample.mask = ~0u;
    descriptor.fragment = &fragment;
    win.shapes = wgpuDeviceCreateRenderPipeline(device, &descriptor);
    if (!win.shapes) window_fail("can't build the pipeline that draws shapes");
    wgpuPipelineLayoutRelease(pipeline_layout);
    wgpuBindGroupLayoutRelease(layout);
    wgpuShaderModuleRelease(module);
}

static void shapes_drop(void) {
    if (win.shape_group) wgpuBindGroupRelease(win.shape_group);
    if (win.shapes) wgpuRenderPipelineRelease(win.shapes);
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
    win.shape_group = NULL;
    win.shapes = NULL;
    win.shape_uniform = NULL;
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
#endif
}

/* Makes the buffer of records hold `count` records, unless it does. */
static void records_size(uint64_t count) {
    if (win.records_capacity >= count) return;
    uint64_t cap = mn_gpu_largest_buffer() / sizeof(MnDraw);
    uint64_t grown = win.records_capacity ? win.records_capacity : 64;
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
    descriptor.size = grown * sizeof(MnDraw);
    win.records = wgpuDeviceCreateBuffer(mn_gpu_device(), &descriptor);
    if (!win.records) {
        window_fail("can't make a buffer of %llu bytes",
                    (unsigned long long)descriptor.size);
    }
    win.records_capacity = grown;
}

static void frame_texture_drop(void) {
    if (win.blit_group) wgpuBindGroupRelease(win.blit_group);
    if (win.view) wgpuTextureViewRelease(win.view);
    if (win.texture) {
        wgpuTextureDestroy(win.texture);
        wgpuTextureRelease(win.texture);
    }
    win.blit_group = NULL;
    win.view = NULL;
    win.texture = NULL;
    win.width = 0;
    win.height = 0;
    win.holds = false;
}

/* Makes the frame texture `width` by `height` pixels, unless it is. */
static void frame_texture_size(uint32_t width, uint32_t height) {
    if (win.texture && win.width == width && win.height == height) return;
    frame_texture_drop();
    WGPUTextureDescriptor descriptor = {0};
    descriptor.usage = WGPUTextureUsage_RenderAttachment |
                       WGPUTextureUsage_TextureBinding |
                       WGPUTextureUsage_CopySrc;
    descriptor.dimension = WGPUTextureDimension_2D;
    descriptor.size = (WGPUExtent3D){width, height, 1};
    descriptor.format = WGPUTextureFormat_RGBA8Unorm;
    descriptor.mipLevelCount = 1;
    descriptor.sampleCount = 1;
    win.texture = wgpuDeviceCreateTexture(mn_gpu_device(), &descriptor);
    if (!win.texture) {
        window_fail("can't make a frame of %ux%u pixels", width, height);
    }
    win.view = wgpuTextureCreateView(win.texture, NULL);
    if (!win.view) window_fail("can't make a view of a frame");
    win.width = width;
    win.height = height;
}

/* Begins a render pass into the frame texture, cleared to `clear` or, when
 * that is NULL, keeping what it holds. */
static WGPURenderPassEncoder frame_pass(WGPUCommandEncoder encoder,
                                        const MnColor *clear) {
    WGPURenderPassColorAttachment attachment = {0};
    attachment.view = win.view;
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
    wgpuRenderPassEncoderSetPipeline(pass, win.shapes);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, win.shape_group, 0, NULL);
    return pass;
}

/* Sends `count` records at `records` to the buffer of records, at places no
 * recorded command reads, and draws them. When the buffer is full, the
 * commands so far are submitted and recording goes on in a new encoder and
 * pass. */
static void records_send(WGPUCommandEncoder *encoder, WGPURenderPassEncoder *pass,
                         uint64_t *used, const MnDraw *records, uint64_t count) {
    uint64_t done = 0;
    while (done < count) {
        if (*used == win.records_capacity) {
            wgpuRenderPassEncoderEnd(*pass);
            wgpuRenderPassEncoderRelease(*pass);
            mn_gpu_device_submit_commands(wgpuCommandEncoderFinish(*encoder, NULL), false);
            wgpuCommandEncoderRelease(*encoder);
            *encoder = wgpuDeviceCreateCommandEncoder(mn_gpu_device(), NULL);
            *pass = frame_pass(*encoder, NULL);
            *used = 0;
        }
        uint64_t n = count - done;
        if (n > win.records_capacity - *used) n = win.records_capacity - *used;
        uint64_t offset = *used * sizeof(MnDraw);
        uint64_t bytes = n * sizeof(MnDraw);
        wgpuQueueWriteBuffer(mn_gpu_queue(), win.records, offset, records + done,
                             (size_t)bytes);
        wgpuRenderPassEncoderSetVertexBuffer(*pass, 0, win.records, offset, bytes);
        wgpuRenderPassEncoderDraw(*pass, 6, (uint32_t)n, 0, 0);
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
                             uint64_t *used, const MnFrame *frame, const MnSpan *span) {
    if (!win.glyphs) win.glyphs = mn_realloc(NULL, GLYPHS_AT_ONCE * sizeof(MnDraw));
    uint64_t made = 0;
    for (size_t r = 0; r < span->count; r++) {
        const MnDraw *record = &span->records[r];
        if (record->kind != MN_DRAW_TEXT) {
            win.glyphs[made++] = *record;
            if (made == GLYPHS_AT_ONCE) {
                records_send(encoder, pass, used, win.glyphs, made);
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
                    records_send(encoder, pass, used, win.glyphs, made);
                    made = 0;
                }
            }
            column += 6;
        }
    }
    records_send(encoder, pass, used, win.glyphs, made);
}
#endif

/* Records the rendering of `frame` into the frame texture: the background,
 * then each span's records in order, those of a GPU block from the buffer
 * the block wrote them to. Records in CPU memory are sent to the buffer of
 * records at places no recorded command reads; when the frame has more
 * than the buffer holds, the commands so far are submitted and recording
 * goes on in a new encoder, which is returned. */
static WGPUCommandEncoder frame_record(WGPUCommandEncoder encoder,
                                       const MnFrame *frame) {
    frame_texture_size(frame->width, frame->height);
    shapes_make();
    float uniform[8] = {0};
    uniform[0] = (float)frame->point_width / (float)frame->width;
    uniform[1] = (float)frame->point_height / (float)frame->height;
    uniform[2] = (float)frame->width / (float)frame->point_width;
    uniform[3] = (float)frame->height / (float)frame->point_height;
    uniform[4] = (float)frame->width;
    uniform[5] = (float)frame->height;
    wgpuQueueWriteBuffer(mn_gpu_queue(), win.shape_uniform, 0, uniform, sizeof uniform);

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
    uint64_t total = 0;
    for (size_t s = 0; s < frame->span_count; s++) {
        if (!frame->spans[s].records) continue;
#ifdef MN_TEXT
        span_counts[s] = span_glyph_count(frame, &frame->spans[s], &span_texts[s]);
        total += span_counts[s];
#else
        total += frame->spans[s].count;
#endif
    }
    uint64_t most = mn_gpu_largest_buffer() / sizeof(MnDraw);
    if (most > total) most = total;
    if (most != 0) records_size(most);

    WGPURenderPassEncoder pass = frame_pass(encoder, &frame->background);
    uint64_t used = 0;
    for (size_t s = 0; s < frame->span_count; s++) {
        const MnSpan *span = &frame->spans[s];
        if (!span->records) {
            /* Records a block wrote on the device are drawn where they are. */
            uint64_t bytes = (uint64_t)span->count * sizeof(MnDraw);
            if (bytes == 0) continue;
            wgpuRenderPassEncoderSetVertexBuffer(pass, 0, mn_gpu_records(&span->on_device),
                                                 0, bytes);
            wgpuRenderPassEncoderDraw(pass, 6, (uint32_t)span->count, 0, 0);
            continue;
        }
#ifdef MN_TEXT
        /* A span's records of text become the records of their glyphs; a
         * span is sent when it has a record after that. */
        if (span_texts[s]) {
            if (span_counts[s] != 0) {
                mn_gpu_uploads++;
                span_send_glyphs(&encoder, &pass, &used, frame, span);
            }
            continue;
        }
#endif
        if (span->count != 0) mn_gpu_uploads++;
        records_send(&encoder, &pass, &used, span->records, span->count);
    }
#ifdef MN_TEXT
    if (span_texts != stack_texts) {
        free(span_texts);
        free(span_counts);
    }
#endif
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    win.drawn = frame->number;
    win.holds = true;
    return encoder;
}

/* ---- Showing the frame on the surface ------------------------------------ */

/* A triangle that covers the target; each pixel is the frame's pixel at
 * the same place, as it is. */
static const char *BLIT_WGSL =
    "@group(0) @binding(0) var frame: texture_2d<f32>;\n"
    "@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {\n"
    "  let x = f32((i << 1u) & 2u);\n"
    "  let y = f32(i & 2u);\n"
    "  return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);\n"
    "}\n"
    "@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {\n"
    "  return textureLoad(frame, vec2<i32>(p.xy), 0);\n"
    "}\n";

static void blit_drop(void) {
    if (win.blit_group) wgpuBindGroupRelease(win.blit_group);
    if (win.blit) wgpuRenderPipelineRelease(win.blit);
    if (win.blit_layout) wgpuBindGroupLayoutRelease(win.blit_layout);
    win.blit_group = NULL;
    win.blit = NULL;
    win.blit_layout = NULL;
    win.blit_format = WGPUTextureFormat_Undefined;
}

/* Makes the pipeline that draws to a surface of `format`, unless it is
 * made. */
static void blit_make(WGPUTextureFormat format) {
    if (win.blit && win.blit_format == format) return;
    blit_drop();
    WGPUDevice device = mn_gpu_device();
    WGPUShaderModule module = shader_module(BLIT_WGSL);

    WGPUBindGroupLayoutEntry entry = {0};
    entry.binding = 0;
    entry.visibility = WGPUShaderStage_Fragment;
    entry.texture.sampleType = WGPUTextureSampleType_Float;
    entry.texture.viewDimension = WGPUTextureViewDimension_2D;
    WGPUBindGroupLayoutDescriptor layout_descriptor = {0};
    layout_descriptor.entryCount = 1;
    layout_descriptor.entries = &entry;
    win.blit_layout = wgpuDeviceCreateBindGroupLayout(device, &layout_descriptor);
    if (!win.blit_layout) window_fail("can't build the pipeline that shows a frame");
    WGPUPipelineLayoutDescriptor pipeline_layout_descriptor = {0};
    pipeline_layout_descriptor.bindGroupLayoutCount = 1;
    pipeline_layout_descriptor.bindGroupLayouts = &win.blit_layout;
    WGPUPipelineLayout pipeline_layout =
        wgpuDeviceCreatePipelineLayout(device, &pipeline_layout_descriptor);
    if (!pipeline_layout) window_fail("can't build the pipeline that shows a frame");

    WGPUColorTargetState target = {0};
    target.format = format;
    target.writeMask = WGPUColorWriteMask_All;
    WGPUFragmentState fragment = {0};
    fragment.module = module;
    fragment.entryPoint = view("fs");
    fragment.targetCount = 1;
    fragment.targets = &target;
    WGPURenderPipelineDescriptor descriptor = {0};
    descriptor.layout = pipeline_layout;
    descriptor.vertex.module = module;
    descriptor.vertex.entryPoint = view("vs");
    descriptor.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    descriptor.multisample.count = 1;
    descriptor.multisample.mask = ~0u;
    descriptor.fragment = &fragment;
    win.blit = wgpuDeviceCreateRenderPipeline(device, &descriptor);
    if (!win.blit) window_fail("can't build the pipeline that shows a frame");
    wgpuPipelineLayoutRelease(pipeline_layout);
    wgpuShaderModuleRelease(module);
    win.blit_format = format;
}

/* Records the pass that draws the frame texture over `target`. */
static void blit_record(WGPUCommandEncoder encoder, WGPUTextureView target) {
    if (!win.blit_group) {
        WGPUBindGroupEntry entry = {0};
        entry.binding = 0;
        entry.textureView = win.view;
        WGPUBindGroupDescriptor descriptor = {0};
        descriptor.layout = win.blit_layout;
        descriptor.entryCount = 1;
        descriptor.entries = &entry;
        win.blit_group = wgpuDeviceCreateBindGroup(mn_gpu_device(), &descriptor);
    }
    WGPURenderPassColorAttachment attachment = {0};
    attachment.view = target;
    attachment.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    attachment.loadOp = WGPULoadOp_Clear;
    attachment.storeOp = WGPUStoreOp_Store;
    attachment.clearValue = (WGPUColor){0.0, 0.0, 0.0, 1.0};
    WGPURenderPassDescriptor pass_descriptor = {0};
    pass_descriptor.colorAttachmentCount = 1;
    pass_descriptor.colorAttachments = &attachment;
    WGPURenderPassEncoder pass =
        wgpuCommandEncoderBeginRenderPass(encoder, &pass_descriptor);
    wgpuRenderPassEncoderSetPipeline(pass, win.blit);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, win.blit_group, 0, NULL);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
}

/* Submits `encoder`'s commands as one submission. */
static void submit(WGPUCommandEncoder encoder) {
    mn_gpu_device_submit_commands(wgpuCommandEncoderFinish(encoder, NULL), true);
    wgpuCommandEncoderRelease(encoder);
}

static void frame_size_check(const MnFrame *frame) {
    if (frame->width > MN_WINDOW_LARGEST || frame->height > MN_WINDOW_LARGEST) {
        window_fail("the desktop made the window %ux%u pixels, larger than %d by %d",
                    frame->width, frame->height, MN_WINDOW_LARGEST,
                    MN_WINDOW_LARGEST);
    }
}

void mn_window_draw(const MnFrame *frame) {
    if (frame->width == 0 || frame->height == 0) return;
    if (!win.window || win.hidden) return;
    frame_size_check(frame);
    mn_gpu_device_wait();
    WGPUCommandEncoder encoder =
        frame_record(wgpuDeviceCreateCommandEncoder(mn_gpu_device(), NULL), frame);
    WGPUSurfaceTexture target = {0};
    if (win.config.width == frame->width && win.config.height == frame->height) {
        wgpuSurfaceGetCurrentTexture(win.surface, &target);
    }
    WGPUTextureView target_view = NULL;
    switch (target.status) {
    case WGPUSurfaceGetCurrentTextureStatus_SuccessOptimal:
    case WGPUSurfaceGetCurrentTextureStatus_SuccessSuboptimal:
        target_view = wgpuTextureCreateView(target.texture, NULL);
        blit_record(encoder, target_view);
        break;
    case WGPUSurfaceGetCurrentTextureStatus_Outdated:
    case WGPUSurfaceGetCurrentTextureStatus_Lost:
        wgpuSurfaceConfigure(win.surface, &win.config);
        break;
    case WGPUSurfaceGetCurrentTextureStatus_OutOfMemory:
    case WGPUSurfaceGetCurrentTextureStatus_DeviceLost:
    case WGPUSurfaceGetCurrentTextureStatus_Error:
        window_fail("the window's surface gave no texture (status %d)",
                    (int)target.status);
    default:
        break;
    }
    submit(encoder);
    if (target_view) {
        wgpuSurfacePresent(win.surface);
        wgpuTextureViewRelease(target_view);
    }
    if (target.texture) wgpuTextureRelease(target.texture);
}

/* ---- Reading a frame back ------------------------------------------------ */

static void on_map(WGPUMapAsyncStatus status, WGPUStringView message,
                   void *done, void *unused) {
    (void)message;
    (void)unused;
    *(int *)done = status == WGPUMapAsyncStatus_Success ? 1 : -1;
}

/* Bytes per row of a copy to a buffer: a multiple of 256. */
static uint32_t padded_row(uint32_t width) { return (width * 4 + 255) & ~255u; }

const char *mn_window_read(const MnFrame *frame, unsigned char *rgba) {
    if (!mn_gpu_device() && !mn_window_device(NULL)) {
        return "the program has no device";
    }
    if (frame->width == 0 || frame->height == 0) return "the frame has no pixels";
    frame_size_check(frame);
    WGPUDevice device = mn_gpu_device();
    bool redraw = !win.holds || win.drawn != frame->number ||
                  win.width != frame->width || win.height != frame->height;
    uint32_t row = padded_row(frame->width);
    uint64_t size = (uint64_t)row * frame->height;
    if (redraw || win.readback_size < size) mn_gpu_device_wait();
    WGPUCommandEncoder encoder = wgpuDeviceCreateCommandEncoder(device, NULL);
    if (!encoder) window_fail("can't make a command encoder");
    if (redraw) {
        encoder = frame_record(encoder, frame);
    }
    if (win.readback_size < size) {
        if (win.readback) {
            wgpuBufferDestroy(win.readback);
            wgpuBufferRelease(win.readback);
        }
        WGPUBufferDescriptor descriptor = {0};
        descriptor.usage = WGPUBufferUsage_MapRead | WGPUBufferUsage_CopyDst;
        descriptor.size = size;
        win.readback = wgpuDeviceCreateBuffer(device, &descriptor);
        if (!win.readback) {
            window_fail("can't make a buffer of %llu bytes",
                        (unsigned long long)size);
        }
        win.readback_size = size;
    }
    WGPUTexelCopyTextureInfo from = {0};
    from.texture = win.texture;
    WGPUTexelCopyBufferInfo to = {0};
    to.buffer = win.readback;
    to.layout.bytesPerRow = row;
    to.layout.rowsPerImage = frame->height;
    WGPUExtent3D extent = {frame->width, frame->height, 1};
    wgpuCommandEncoderCopyTextureToBuffer(encoder, &from, &to, &extent);
    submit(encoder);
    mn_gpu_device_wait();

    int done = 0;
    WGPUBufferMapCallbackInfo callback = {0};
    callback.mode = WGPUCallbackMode_AllowProcessEvents;
    callback.callback = on_map;
    callback.userdata1 = &done;
    wgpuBufferMapAsync(win.readback, WGPUMapMode_Read, 0, (size_t)size, callback);
    while (done == 0) wgpuDevicePoll(device, true, NULL);
    if (done < 0) window_fail("can't read a frame back");
    const unsigned char *mapped =
        wgpuBufferGetConstMappedRange(win.readback, 0, (size_t)size);
    if (!mapped) window_fail("can't read a frame back");
    for (uint32_t y = 0; y < frame->height; y++) {
        memcpy(rgba + (size_t)y * frame->width * 4, mapped + (size_t)y * row,
               (size_t)frame->width * 4);
    }
    wgpuBufferUnmap(win.readback);
    return NULL;
}

/* ---- The shown window ---------------------------------------------------- */

/* Whether a display can be reached without guessing one: on Linux and the
 * BSDs a Wayland or X11 display must be named. */
static bool display_named(void) {
#ifdef __APPLE__
    return true;
#else
    const char *names[] = {"WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"};
    for (size_t i = 0; i < sizeof names / sizeof names[0]; i++) {
        const char *value = getenv(names[i]);
        if (value && *value != '\0') return true;
    }
    return false;
#endif
}

/* A surface on the shown window from the native handles SDL gives for
 * `driver`, or NULL. */
static WGPUSurface surface_for(const char *driver) {
    SDL_PropertiesID props = SDL_GetWindowProperties(win.window);
    WGPUSurfaceDescriptor descriptor = {0};
    WGPUSurfaceSourceWaylandSurface wayland = {0};
    WGPUSurfaceSourceXlibWindow xlib = {0};
#ifdef __APPLE__
    WGPUSurfaceSourceMetalLayer metal = {0};
#endif
    if (strcmp(driver, "wayland") == 0) {
        wayland.chain.sType = WGPUSType_SurfaceSourceWaylandSurface;
        wayland.display = SDL_GetPointerProperty(
            props, SDL_PROP_WINDOW_WAYLAND_DISPLAY_POINTER, NULL);
        wayland.surface = SDL_GetPointerProperty(
            props, SDL_PROP_WINDOW_WAYLAND_SURFACE_POINTER, NULL);
        if (!wayland.display || !wayland.surface) return NULL;
        descriptor.nextInChain = &wayland.chain;
    } else if (strcmp(driver, "x11") == 0) {
        xlib.chain.sType = WGPUSType_SurfaceSourceXlibWindow;
        xlib.display = SDL_GetPointerProperty(
            props, SDL_PROP_WINDOW_X11_DISPLAY_POINTER, NULL);
        xlib.window = (uint64_t)SDL_GetNumberProperty(
            props, SDL_PROP_WINDOW_X11_WINDOW_NUMBER, 0);
        if (!xlib.display || !xlib.window) return NULL;
        descriptor.nextInChain = &xlib.chain;
#ifdef __APPLE__
    } else if (strcmp(driver, "cocoa") == 0) {
        win.metal = SDL_Metal_CreateView(win.window);
        if (!win.metal) return NULL;
        metal.chain.sType = WGPUSType_SurfaceSourceMetalLayer;
        metal.layer = SDL_Metal_GetLayer(win.metal);
        descriptor.nextInChain = &metal.chain;
#endif
    } else {
        return NULL;
    }
    return wgpuInstanceCreateSurface(mn_gpu_instance(), &descriptor);
}

static const char *mode_name(WGPUPresentMode mode) {
    switch (mode) {
    case WGPUPresentMode_Mailbox:
        return "mailbox";
    case WGPUPresentMode_Immediate:
        return "immediate";
    default:
        return "fifo";
    }
}

/* Builds the surface's configuration from what it lists for the device:
 * the first of RGBA8Unorm and BGRA8Unorm, the first of mailbox, immediate and FIFO,
 * opaque when it can be. Returns false when it lists no such format or
 * mode, or can't be drawn to. */
static bool surface_config(void) {
    WGPUSurfaceCapabilities caps = {0};
    if (wgpuSurfaceGetCapabilities(win.surface, mn_gpu_adapter(), &caps) !=
        WGPUStatus_Success) {
        return false;
    }
    WGPUSurfaceConfiguration config = {0};
    config.device = mn_gpu_device();
    config.usage = WGPUTextureUsage_RenderAttachment;
    static const WGPUTextureFormat formats[] = {WGPUTextureFormat_RGBA8Unorm,
                                                WGPUTextureFormat_BGRA8Unorm};
    for (size_t f = 0; f < 2 && !config.format; f++) {
        for (size_t i = 0; i < caps.formatCount; i++) {
            if (caps.formats[i] == formats[f]) config.format = formats[f];
        }
    }
    static const WGPUPresentMode modes[] = {
        WGPUPresentMode_Mailbox, WGPUPresentMode_Immediate, WGPUPresentMode_Fifo};
    for (size_t m = 0; m < 3 && !config.presentMode; m++) {
        for (size_t i = 0; i < caps.presentModeCount; i++) {
            if (caps.presentModes[i] == modes[m]) config.presentMode = modes[m];
        }
    }
    config.alphaMode = WGPUCompositeAlphaMode_Auto;
    for (size_t i = 0; i < caps.alphaModeCount; i++) {
        if (caps.alphaModes[i] == WGPUCompositeAlphaMode_Opaque) {
            config.alphaMode = WGPUCompositeAlphaMode_Opaque;
        }
    }
    bool drawable = (caps.usages & WGPUTextureUsage_RenderAttachment) != 0;
    wgpuSurfaceCapabilitiesFreeMembers(caps);
    if (!config.format || !config.presentMode || !drawable) return false;
    win.config = config;
    return true;
}

/* The shown window's sizes now. */
static void sizes_now(MnWindowSizes *sizes) {
    int width = 0, height = 0, pixel_width = 0, pixel_height = 0;
    SDL_GetWindowSize(win.window, &width, &height);
    SDL_GetWindowSizeInPixels(win.window, &pixel_width, &pixel_height);
    sizes->width = width;
    sizes->height = height;
    sizes->pixel_width = pixel_width;
    sizes->pixel_height = pixel_height;
}

/* Configures the surface for the window's pixel size, when it has one and
 * it is not what the surface has. */
static void surface_size(const MnWindowSizes *sizes) {
    uint32_t width = (uint32_t)sizes->pixel_width;
    uint32_t height = (uint32_t)sizes->pixel_height;
    if (width == 0 || height == 0) return;
    if (width == win.config.width && height == win.config.height) return;
    win.config.width = width;
    win.config.height = height;
    wgpuSurfaceConfigure(win.surface, &win.config);
}

static void key_table_make(void);

const char *mn_window_show(const char *title, int64_t width, int64_t height,
                           MnWindowSizes *sizes, const char **how) {
    if (!display_named()) return "no display was found";
    if (!win.sdl) {
#ifndef __APPLE__
        SDL_SetHint(SDL_HINT_VIDEO_DRIVER, "wayland,x11");
#endif
        SDL_SetHint(SDL_HINT_NO_SIGNAL_HANDLERS, "1");
        SDL_SetHint(SDL_HINT_TOUCH_MOUSE_EVENTS, "0");
        SDL_SetHint(SDL_HINT_PEN_MOUSE_EVENTS, "0");
        SDL_SetHint(SDL_HINT_MOUSE_FOCUS_CLICKTHROUGH, "1");
        if (!SDL_InitSubSystem(SDL_INIT_VIDEO)) return "no display was found";
        key_table_make();
        win.sdl = true;
    }
    win.window = SDL_CreateWindow(title, (int)width, (int)height,
                                  SDL_WINDOW_RESIZABLE |
                                      SDL_WINDOW_HIGH_PIXEL_DENSITY);
    if (!win.window) {
        snprintf(win.reason, sizeof win.reason, "SDL can't make a window: %s",
                 SDL_GetError());
        return win.reason;
    }
    win.hidden = false;
    const char *driver = SDL_GetCurrentVideoDriver();
    if (!driver) driver = "";
    if (!mn_gpu_instance()) {
        mn_window_close();
        return "wgpu-native has no instance";
    }
    win.surface = surface_for(driver);
    if (!win.surface) {
        snprintf(win.reason, sizeof win.reason,
                 "no surface can be made on a window of SDL's `%s`", driver);
        mn_window_close();
        return win.reason;
    }
    if (!mn_gpu_device() && !mn_window_device(win.surface)) {
        mn_window_close();
        return "no device can draw to the desktop";
    }
    if (!surface_config()) {
        snprintf(win.reason, sizeof win.reason, "%s can't draw to the desktop",
                 mn_gpu_device_name());
        mn_window_close();
        return win.reason;
    }
    blit_make(win.config.format);
    sizes_now(sizes);
    sizes->closed = false;
    win.config.width = 0;
    win.config.height = 0;
    surface_size(sizes);
    snprintf(win.how, sizeof win.how, "%s, %s", driver,
             mode_name(win.config.presentMode));
    *how = win.how;
    return NULL;
}

/* The number of the `Key` variant of each SDL scancode below 256, plus
 * one; 0 for a scancode without a `Key`. */
static uint8_t key_of_scancode[256];

static void key_table_make(void) {
    uint8_t key = 0;
#define MN_KEY_SCANCODE(name, usage) key_of_scancode[usage] = ++key;
    MN_KEYS(MN_KEY_SCANCODE)
#undef MN_KEY_SCANCODE
}

/* Whether a mouse event is made by SDL from touch or a pen. */
static bool from_touch_or_pen(SDL_MouseID which) {
    return which == SDL_TOUCH_MOUSEID || which == SDL_PEN_MOUSEID;
}

void mn_window_poll(MnWindowSizes *sizes) {
    SDL_Event event;
    bool closed = false;
    while (SDL_PollEvent(&event)) {
        switch (event.type) {
        case SDL_EVENT_QUIT:
        case SDL_EVENT_WINDOW_CLOSE_REQUESTED:
            closed = true;
            break;
        case SDL_EVENT_KEY_DOWN:
        case SDL_EVENT_KEY_UP: {
            SDL_Scancode code = event.key.scancode;
            if (event.key.repeat || code < 0 || code >= 256) break;
            if (key_of_scancode[code] == 0) break;
            mn_window_key(key_of_scancode[code] - 1u, event.type == SDL_EVENT_KEY_DOWN);
            break;
        }
        case SDL_EVENT_MOUSE_BUTTON_DOWN:
        case SDL_EVENT_MOUSE_BUTTON_UP:
            if (from_touch_or_pen(event.button.which)) break;
            if (event.button.button < 1 || event.button.button > MN_MOUSE_BUTTON_COUNT) {
                break;
            }
            mn_window_button(event.button.button - 1u,
                             event.type == SDL_EVENT_MOUSE_BUTTON_DOWN, event.button.x,
                             event.button.y);
            break;
        case SDL_EVENT_MOUSE_MOTION:
            if (from_touch_or_pen(event.motion.which)) break;
            mn_window_move(event.motion.x, event.motion.y);
            break;
        case SDL_EVENT_MOUSE_WHEEL:
            if (from_touch_or_pen(event.wheel.which)) break;
            mn_window_wheel(event.wheel.x, event.wheel.y);
            break;
        case SDL_EVENT_WINDOW_MOUSE_LEAVE:
            mn_window_leave();
            break;
        case SDL_EVENT_WINDOW_FOCUS_GAINED:
        case SDL_EVENT_WINDOW_FOCUS_LOST:
            mn_window_focus(event.type == SDL_EVENT_WINDOW_FOCUS_GAINED);
            break;
        case SDL_EVENT_WINDOW_HIDDEN:
        case SDL_EVENT_WINDOW_MINIMIZED:
        case SDL_EVENT_WINDOW_OCCLUDED:
            win.hidden = true;
            break;
        case SDL_EVENT_WINDOW_SHOWN:
        case SDL_EVENT_WINDOW_RESTORED:
        case SDL_EVENT_WINDOW_EXPOSED:
            win.hidden = false;
            break;
        default:
            break;
        }
    }
    sizes_now(sizes);
    sizes->closed = closed;
    surface_size(sizes);
}

void mn_window_close(void) {
    if (win.surface) {
        if (mn_gpu_device()) mn_gpu_device_wait();
        if (win.config.width != 0) wgpuSurfaceUnconfigure(win.surface);
        wgpuSurfaceRelease(win.surface);
    }
    win.surface = NULL;
    win.config = (WGPUSurfaceConfiguration){0};
#ifdef __APPLE__
    if (win.metal) SDL_Metal_DestroyView(win.metal);
    win.metal = NULL;
#endif
    if (win.window) SDL_DestroyWindow(win.window);
    win.window = NULL;
}

/* ---- The end ------------------------------------------------------------- */

void mn_window_finish(void) {
    if (mn_gpu_device()) mn_gpu_device_wait();
    mn_window_close();
    blit_drop();
    shapes_drop();
    frame_texture_drop();
    if (win.readback) {
        wgpuBufferDestroy(win.readback);
        wgpuBufferRelease(win.readback);
    }
    win.readback = NULL;
    win.readback_size = 0;
    if (win.sdl) SDL_Quit();
    win.sdl = false;
}
