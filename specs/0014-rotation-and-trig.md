# 0014 — Rotation and exact trigonometry

- **Status:** implemented
- **Depends on:** 0013

## Goal

A Midnight program can draw upright rectangles and mirrored images, and its
trigonometric functions (`Math.sin`, `Math.cos`, `Math.tan` and `Math.atan2`)
depend on the platform's C library in ordinary code, vary across devices in a
GPU system, and are banned in a `strict gpu system`. After this spec,
trigonometry gives the same bits on every machine and device, images turn by
quarter turns as values, and images and rectangles rotate by any angle:

```ruby
WHITE = Color(255, 255, 255)
TIRE  = Color(24, 24, 30, 140)
ROAD  = Image("art/corner.png")
CAR   = Image("art/car.png")

component Car
  x: Float32
  y: Float32
  vx: Float32
  vy: Float32
  heading: Float32
end

component Skid
  x: Float32
  y: Float32
  angle: Float32
end

system show
  Draw.image(16, 16, ROAD, 2, WHITE)
  Draw.image(256, 16, ROAD.turn_cw, 2, WHITE)
  Draw.image(256, 136, ROAD.turn_180, 2, WHITE)
  Draw.image(16, 136, ROAD.turn_ccw, 2, WHITE)

  each Skid do |skid|
    Draw.rect(skid.x - 4, skid.y - 1.5, 8, 3, TIRE, angle: skid.angle)
  end
  each Car do |car|
    Draw.image(car.x - CAR.width, car.y - CAR.height, CAR, 2, WHITE, angle: car.heading)
  end
end
```

Three pieces fit together as one design:

1. **Exact trigonometry everywhere.** `Math.sin`, `Math.cos`, `Math.tan` and
   `Math.atan2` no longer depend on the platform's `libm` or the GPU's
   hardware approximation. In ordinary 64-bit code they return the exact
   mathematical value rounded to the nearest `Float`, ties to even, on every
   machine. In GPU systems (both ordinary `gpu system` and `strict gpu system`)
   and in rotated draws, they run Midnight's own pure 32-bit integer
   fixed-point algorithm (`docs/trig.md`), giving the exact same 32-bit value
   on every GPU and CPU, within 0.53 ULP across the entire finite `Float32`
   range. `Math.sin`, `Math.cos`, `Math.tan` and `Math.atan2` are now allowed
   in `strict gpu system`.
2. **Quarter turns on `Image`.** An `Image` value gains `.turn_cw`,
   `.turn_ccw` and `.turn_180`, composing with `.flip_x` and `.flip_y` into
   the eight grid orientations ($D_4$). Quarter turns are exact index
   arithmetic with no trigonometry, swap `.width` and `.height` for 90-degree
   turns, work in constants and GPU systems, and keep `Image` at 8 bytes.
3. **Arbitrary-angle rotation on `Draw.image` and `Draw.rect`.** Both
   statements gain an optional named argument `angle:` after the five
   positional arguments, in radians, rotating clockwise on screen around the
   center of the upright box without moving what `(x, y)` means. The draw
   record stays 32 bytes, `draws` prints the exact 32-bit `angle` given, and
   which pixels a rotated image or rectangle covers is a rule in the
   reference that every device matches with no new pixel-difference allowance.

### How this serves the principles

- **Agents write, people review.** `(x, y)` never changes meaning when an
  angle is added: it is always the top left corner of the upright box, and
  rotation pivots around the box's center. Quarter turns name their direction
  explicitly (`.turn_cw`, `.turn_ccw`), avoiding the CW/CCW inversion across
  libraries. `angle:` is named at the call site so it cannot be swapped with
  `scale`, `width` or `height`.
- **The domain is in the language.** Quarter turns are part of `Image` so the
  compiler tracks swapped `.width` and `.height` at compile time (including
  in constants and GPU systems). Exact trig is built into the compiler and
  runtime so a simulation that steers or aims needs no external math library.
- **Fast by construction.** `Image` stays 8 bytes and `MnDraw` stays 32
  bytes. Quarter turns cost one bitwise operation and zero trig. Rotated
  draws compute `sin` and `cos` once per draw in the vertex shader via pure
  32-bit integer arithmetic and pass them flat to the fragment shader; GPU
  blocks write the angle directly into the record with no extra shader work.
- **Observable and repeatable.** `Math.sin`, `Math.cos`, `Math.tan` and
  `Math.atan2` give the same bits on every machine, build mode, thread count
  and GPU. `draws` prints quarter-turned images and `angle:` verbatim with no
  device, and rotated pictures match the reference renderer on every device
  without loosening the frame determinism rules.
- **Errors teach.** Common aliases from other engines (`.rotate_90`,
  `.turn_left`, `.transpose`, `Draw.image_rotated`, `rotation:`, `degrees:`,
  `pivot:`, `Math.radians`, `Math.degrees`, and `angle:` on circles, lines,
  triangles or text) each give a one-line diagnostic that says what to write.
- **Grown by building things in it.** Moving characters, aiming turrets,
  drifting cars and rotated tiles are the first things 2D games reach for
  once they have images, and exact trig is also required for deterministic
  steering and later 3D simulations.

One principle is worked against, and the design answers it: the reference's
size is paid at the start of every agent session. The exact 32-bit integer
trig algorithm, its hex constants, and the 49-entry `atan2` special-value
matrix belong in a dedicated definition document, `docs/trig.md`, leaving a
concise author-facing summary in `docs/language.md`.

## Scope

- Exact 64-bit `Math.sin`, `Math.cos`, `Math.tan` and `Math.atan2` in
  ordinary code (correctly rounded to nearest `Float`, ties to even), in an
  optional C11 runtime file linked only when a program uses ordinary trig.
- Exact 32-bit pure-integer `Math.sin`, `Math.cos`, `Math.tan` and
  `Math.atan2` in all GPU systems (strict and non-strict) and in rotated
  draws, defined in `docs/trig.md`.
- Lifting the `strict gpu system` compile error on `Math.sin`, `Math.cos`,
  `Math.tan` and `Math.atan2`.
- Quarter-turn members `.turn_cw`, `.turn_ccw` and `.turn_180` on `Image`,
  their composition with `.flip_x` and `.flip_y`, `.width`/`.height`
  swapping, constant expressions, GPU support, and canonical `to_s`/JSON.
- Optional named argument `angle:` on `Draw.image` and `Draw.rect`, in
  ordinary code, split loops and GPU systems.
- Exact per-pixel coverage rules for rotated images and rotated rectangles,
  and moving the window renderer's anti-FMA barrier into a read-only storage
  buffer.
- Quarter turns and `angle:` in `draws`, `query`, `resource`, JSON (`format`
  stays 2), the reference renderer and the eval harness's `draws` checker.
- An example (`examples/drift.12am`) exercising exact trig, quarter turns,
  rotated images and rotated rectangles.
- The reference becomes Midnight 0.13 and the compiler 0.13.0.

## Non-goals

- Exact `Math.exp`, `Math.log` and non-square `**` in ordinary code or in
  `strict gpu system`. They remain as in 0.12 (compile errors in strict GPU
  systems).
- `Math.asin`, `Math.acos`, `Math.atan`, `Math.sincos`, `Math.sinpi`,
  `Math.cospi`, `Math::TAU`, `Math.radians` and `Math.degrees`.
- Compile-time constant folding of `Math.*` calls in Rust (constants calling
  `Math.*` continue to initialize at startup using Midnight's exact trig).
- Custom rotation pivots or origins (`pivot:`, `origin:`, `anchor:`) on
  draws. A program rotating around an arbitrary point offsets `x` and `y`
  with `Math.cos` and `Math.sin`.
- Rotating `Draw.text`, `Draw.circle`, `Draw.line` or `Draw.triangle`.
- Dynamic integer quarter-turn indexing (`image.turn(n)`).
- Smoothed or filtered rotation of texels (bilinear or RotSprite). A pixel
  still takes one texel's color.
- Arbitrary named options on `Draw.*` beyond `angle:`, or named arguments on
  other built-in statements.

## Design

### Foundational vs. deferrable choices

Foundational choices fixed by this spec (user-facing forms that future specs
build on):

1. **Mathematical contract of trig.** Ordinary 64-bit `Math.sin`, `Math.cos`,
   `Math.tan` and `Math.atan2` are IEEE 754-2019 correctly rounded ($\le 0.5$
   ULP, ties to even). 32-bit GPU and draw trig is defined by Midnight's
   deterministic pure-`u32` algorithm (`docs/trig.md`, $< 0.53$ ULP across
   the entire finite range, subnormals treated as zero).
2. **Quarter-turn members and canonical form on `Image`.** `.turn_cw`,
   `.turn_ccw`, `.turn_180` as zero-argument members; `.width`/`.height` swap
   on 90-degree turns; canonical `to_s` and JSON apply flips first, then
   optional quarter turn (`HERO.flip_x.turn_cw`, `"turn": "cw" | "ccw"`).
3. **Named trailing option `angle:` on `Draw.image` and `Draw.rect`.** `(x, y)`
   always remains the top left corner of the upright box; rotation pivots
   around the box center in radians, clockwise on screen; a zero or subnormal
   `angle` (`(bits & 0x7f800000u) == 0u`, including `+0.0` and `-0.0`) is
   pixel-identical to the upright draw.

Deferrable choices (additive in later specs without changing any program
written to this spec): `Math.asin`/`acos`/`atan`, `Math::TAU`, exact
`exp`/`log`/`**` in strict GPU systems, custom `pivot:` options, rotated
text, smoothed texel filtering, and compiler `sincos` fusion.

---

### Exact trigonometry

#### Ordinary code (64-bit `Float`)

In ordinary code (including top-level constants, functions, ordinary systems
and independent loops on several cores), `Math.sin(x)`, `Math.cos(x)`,
`Math.tan(x)` and `Math.atan2(y, x)` return the exact mathematical value
rounded to the nearest IEEE 754 binary64 `Float`, ties to even (IEEE 754-2019
Clause 9.2):

- **Same bits everywhere:** identical across operating systems, C libraries,
  CPU architectures, FMA availability, build modes (release and debug) and
  thread counts.
- **Full domain:** accurate across the entire finite `Float` range
  ($|x| < 2^{1024}$) via Payne-Hanek range reduction.
- **Subnormals preserved:** for subnormal `x`, `Math.sin(x)` and
  `Math.tan(x)` return `x` and `Math.cos(x)` returns `1.0`. `Math.atan2`
  scales subnormal and huge inputs without spurious underflow or overflow
  (for example, `Math.atan2(1e-320, 1e-320)` is `Math::PI / 4` and
  `Math.atan2(1e308, 1e308)` is `Math::PI / 4`).
- **Special values, symmetry, range and monotonicity** follow IEEE 754-2019
  §9.2.1 and C11 Annex F (§F.10.1):
  - `sin(±0.0) = ±0.0`, `cos(±0.0) = 1.0`, `tan(±0.0) = ±0.0`.
  - `sin(±Infinity) = NaN`, `cos(±Infinity) = NaN`, `tan(±Infinity) = NaN`;
    any `NaN` operand yields `NaN`.
  - `sin(-x) == -sin(x)`, `cos(-x) == cos(x)`, `tan(-x) == -tan(x)`,
    `atan2(-y, x) == -atan2(y, x)`.
  - `|sin(x)| <= 1.0`, `|cos(x)| <= 1.0`, `|atan2(y, x)| <= Math::PI`.
  - `sin` and `tan` are non-decreasing and `cos` is non-increasing on
    $[0, \pi / 2)$.
  - `atan2(y, x)` satisfies the full 49-entry special-value matrix of
    `docs/trig.md` (covering all combinations of `+0.0`, `-0.0`, finite
    positive/negative, `+Infinity`, `-Infinity` and `NaN`).

#### GPU systems and rotated draws (32-bit `Float`)

In every GPU system (both `gpu system` and `strict gpu system`, in functions
called from one, and in both GPU shader execution and CPU fallback) and in
the vertex stage of rotated draws, `Math.sin`, `Math.cos`, `Math.tan` and
`Math.atan2` compute Midnight's deterministic pure 32-bit integer algorithm,
defined in `docs/trig.md`:

- **Pure 32-bit integer arithmetic:** uses only wrapping `u32`/`i32`
  operations (no `f32` arithmetic, no `f64`, no `u64`, no lookup arrays and
  no `mn_z` xor barriers). Results are therefore bit-identical across every
  GPU, driver, CPU and build mode, independent of hardware FMA, shader
  reassociation or fast-math settings.
- **Subnormals count as zero:** matching the strict 32-bit rules, any
  subnormal operand ($0 < |x| < 2^{-126}$) is treated as zero with its sign,
  and any result whose rounded magnitude is below $2^{-126}$ flushes to zero
  with its sign (flush after rounding).
- **Full-domain accuracy:**
  - Payne-Hanek range reduction over the entire finite `Float32` domain using
    the first 7 fractional `u32` words (224 bits, 28 bytes) of $2 / \pi$,
    selected branchlessly via 4-way `select`. Covers the worst `binary32`
    cancellation point (`0x6f79be45`, 30 bits of cancellation) with full
    accuracy.
  - Quarter-turn Q1.31 Chebyshev-minimax polynomials (degree 4 for
    $S(u) = \sin(\frac{\pi}{2} t)/t$, degree 5 for $C(u) = \cos(\frac{\pi}{2} t)$,
    degree 5 for $\arctan(w)/w$ on $|w| \le 2 - \sqrt{3}$) with rounded
    32-bit high multiply (`p.hi + (p.lo >> 31u)`), exact normalized 64-by-32
    integer division (`div64_32_norm`) for `tan` and `atan2`, and the
    single-split $\pi / 6$ identity for `atan2`.
  - Worst-case error: at most **0.51 ULP** for `sin` and `cos` and at most
    **0.53 ULP** for `tan` (verified exhaustively over all $2^{32}$ `Float32`
    bit patterns, zero errors $\ge 2$ ULP, zero non-monotonicities on
    $[0, \pi / 2)$), and at most **0.53 ULP** for `atan2` (verified across
    all 49 IEEE 754 special-value combinations, 289 extreme/subnormal pairs
    and 50,000,000 random normal pairs, zero errors $\ge 2$ ULP), with exact
    symmetry and exact range bounds.
  - Combined internal `sincos(x)` (used by rotated draws) returns the exact
    same bits as `(sin(x), cos(x))` for every 32-bit input.
- **Strict GPU systems:** `Math.sin`, `Math.cos`, `Math.tan` and `Math.atan2`
  are now permitted in `strict gpu system` and in functions called from one.
  `Math.exp`, `Math.log` and `**` with a `Float` result other than `x ** 2.0`
  remain compile errors in `strict gpu system`.
- **Non-strict GPU systems:** `Math.sin`, `Math.cos`, `Math.tan` and
  `Math.atan2` use the same pure-`u32` helpers in non-strict GPU systems too,
  so they never suffer from WGSL's unbounded trig error outside $[-\pi, \pi]$
  and agree bit-for-bit between GPU and CPU everywhere. `Math.exp`,
  `Math.log`, `/`, `Math.sqrt` and `**` in non-strict GPU systems are
  unchanged.

#### `docs/trig.md`

`docs/trig.md`, a new normative document alongside `docs/png.md`, defines:

1. The 64-bit correctly-rounded contract (IEEE 754-2019 §9.2) and the full
   49-entry `atan2` special-value matrix plus `sin`/`cos`/`tan` special
   values and subnormal rules.
2. The complete pure-`u32` 32-bit algorithm (`mul32x32`, `mulhi_u32`,
   `div64_32_norm` with precondition `b >= 0x7fffffff` and `n_hi < b`,
   `div_norm_q32`, `pack_f32_u32`, `reduce_pio2_u32`, `eval_S_minimax`,
   `eval_C_minimax`, `eval_atan_P`, `u32_sinf`, `u32_cosf`, `u32_sincosf`,
   `u32_tanf`, `u32_atan2f`) and every verified hex constant:
   - `2/pi` (7 words): `0xa2f9836e`, `0x4e441529`, `0xfc2757d1`,
     `0xf534ddc0`, `0xdb629599`, `0x3c439041`, `0xfe5163ab`.
   - `S(u)` (Q1.31): `S0 = 0xc90fdaa2`, `S1 = 0x52aef396`, `S2 = 0x0a335dd6`,
     `S3 = 0x0099654f`, `S4 = 0x00052f21`.
   - `C(u)` (Q1.31): `C0 = 0x80000000`, `C1 = 0x9de9e64e`, `C2 = 0x20783e0f`,
     `C3 = 0x02aba774`, `C4 = 0x001e1e7d`, `C5 = 0x0000d077`.
   - `atan_P(u)` (Q1.31): `P0 = 0x80000000`, `P1 = 0x2aaaaaa1`,
     `P2 = 0x199993b5`, `P3 = 0x1247c321`, `P4 = 0x0e1324f1`,
     `P5 = 0x09bdc0b8`.
   - `atan2` fixed-point and `f32` constants: `TAN_PI_12_Q32 = 0x4498517a`,
     `SQRT3_Q31 = 0xddb3d743`, `SQRT3_Q30 = 0x6ed9eba1`,
     `PI_6_Q31 = 0x430548e1`, `PI_2_Q30 = 0x6487ed51`,
     `PI_Q30 = 0xc90fdaa2`, `PI_F32 = 0x40490fdb`, `PI_2_F32 = 0x3fc90fdb`,
     `PI_4_F32 = 0x3f490fdb`, `TPI_4_F32 = 0x4016cbe4`.
3. The top-5 worst `binary32` cancellation floats (`0x6f79be45`,
   `0x50a3e87f`, `0x6ff9be45`, `0x5123e87f`, `0x437ce5f1`) and their exact
   expected `sin`, `cos` and `tan` bit patterns.

---

### Quarter turns on `Image`

`Image` gains three zero-argument members alongside `.flip_x` and `.flip_y`:

| Member | Type | Meaning |
| ------ | ---- | ------- |
| `image.turn_cw` | `Image` | The picture turned 90 degrees clockwise. |
| `image.turn_ccw` | `Image` | The picture turned 90 degrees counter-clockwise (270 degrees clockwise). |
| `image.turn_180` | `Image` | The picture turned 180 degrees (equal to `image.flip_x.flip_y`). |

#### Semantics and composition ($D_4$)

- Each operation acts on the image's current oriented picture. On the empty
  image `Image()`, all three return `Image()`.
- **Dimensions:** `.turn_cw` and `.turn_ccw` swap `.width` and `.height` (a
  16 by 8 image turned 90 degrees is 8 wide and 16 high). `.turn_180`,
  `.flip_x` and `.flip_y` leave `.width` and `.height` unchanged.
- **Constants and GPU systems:** `.turn_cw`, `.turn_ccw` and `.turn_180` are
  constant expressions whenever their receiver is, and may be called on any
  `Image` in a GPU system or split loop. `.width` and `.height` remain
  compile-time known in constants and GPU systems for any chain of mirrors
  and quarter turns on a known image (`HERO.turn_cw.width`,
  `WALK[i].flip_x.turn_ccw.height`).
- **Non-commutativity:** mirrors and 90-degree turns do not commute:
  `img.flip_x.turn_cw == img.turn_cw.flip_y` and
  `img.flip_x.turn_cw != img.turn_cw.flip_x`. Every chain reduces to one of
  the eight orientations of the dihedral group $D_4$:
  - `img.turn_cw.turn_ccw == img` and `img.turn_ccw.turn_cw == img`
  - `img.turn_cw.turn_cw == img.turn_180 == img.flip_x.flip_y`
  - `img.turn_cw.turn_cw.turn_cw == img.turn_ccw`
  - `img.turn_cw.turn_cw.turn_cw.turn_cw == img`
- **Equality (`==`, `!=`):** two images are equal when they are the same
  declared image or frame in the same orientation, or both empty.

#### Internal 3-bit orientation encoding

`MnImage` stays 8 bytes (`head: uint32_t`, `frame: uint32_t`). `head` packs
bits 0..15 as the declaration ID (`0` for `Image()`), bit 16 as `fx`
(`MN_IMAGE_FLIP_X`), bit 17 as `fy` (`MN_IMAGE_FLIP_Y`), and adds **bit 18**
as `sw` (`MN_IMAGE_SWAP = 1u << 18`). Bits 19..31 are zero.

Let `o = fx | (fy << 1) | (sw << 2)` (0 to 7). For a source picture of width
`W` and height `H`:

- Display dimensions: `G = sw ? H : W`, `R = sw ? W : H` (`image.width == G`,
  `image.height == R`).
- Texel lookup for display column `c` (`0..G-1`) and row `r` (`0..R-1`):
  ```
  gc = fx ? (G - 1 - c) : c
  gr = fy ? (R - 1 - r) : r
  tc = sw ? gr : gc
  tr = sw ? gc : gr
  ```
  Source texel is `(tc, tr)` in the declared image or sheet cell.
- Closed-form right-composition on `o` (when `id != 0`):
  - `.flip_x`: `o ^ 1` (unchanged from 0.12)
  - `.flip_y`: `o ^ 2` (unchanged from 0.12)
  - `.turn_180`: `o ^ 3`
  - `.turn_cw`: `(fy ^ 1) | (fx << 1) | ((sw ^ 1) << 2)`
  - `.turn_ccw`: `fy | ((fx ^ 1) << 1) | ((sw ^ 1) << 2)`

#### Canonical `to_s` and JSON

Both `to_s` and JSON (`format: 2`) represent the eight orientations in
**flips-first, then optional quarter turn** order, preserving 0.12 output
byte-for-byte for all upright and mirrored images (`o = 0..3`):

| `o` | `(sw, fy, fx)` | Canonical `to_s` | Canonical JSON (`format: 2`) |
| --- | -------------- | ---------------- | ---------------------------- |
| `0` | `(0, 0, 0)` | `HERO` | `{"name":"HERO","flip_x":false,"flip_y":false}` |
| `1` | `(0, 0, 1)` | `HERO.flip_x` | `{"name":"HERO","flip_x":true,"flip_y":false}` |
| `2` | `(0, 1, 0)` | `HERO.flip_y` | `{"name":"HERO","flip_x":false,"flip_y":true}` |
| `3` | `(0, 1, 1)` | `HERO.flip_x.flip_y` | `{"name":"HERO","flip_x":true,"flip_y":true}` |
| `5` | `(1, 0, 1)` | `HERO.turn_cw` | `{"name":"HERO","flip_x":false,"flip_y":false,"turn":"cw"}` |
| `6` | `(1, 1, 0)` | `HERO.turn_ccw` | `{"name":"HERO","flip_x":false,"flip_y":false,"turn":"ccw"}` |
| `7` | `(1, 1, 1)` | `HERO.flip_x.turn_cw` | `{"name":"HERO","flip_x":true,"flip_y":false,"turn":"cw"}` |
| `4` | `(1, 0, 0)` | `HERO.flip_x.turn_ccw` | `{"name":"HERO","flip_x":true,"flip_y":false,"turn":"ccw"}` |

For a sheet frame `WALK[n]`, `[n]` precedes the flips and turn in `to_s` and
`"frame":n` follows `"name"` in JSON, as in 0.12. `turn` is omitted when not
quarter-turned; whenever `turn` is present, `flip_y` is `false`. Note that
`HERO.turn_180 == HERO.flip_x.flip_y` and prints `"HERO.flip_x.flip_y"`.

---

### Rotating `Draw.image` and `Draw.rect`

```ruby
Draw.image(x, y, image, scale, color, angle: a)
Draw.rect(x, y, width, height, color, angle: a)
```

- `angle:` is an optional named argument written after the five positional
  arguments. Its value is a `Float` (an `Int` converts to `Float`, as
  everywhere), kept as a 32-bit `Float` rounded to nearest when the statement
  runs.
- **Units and direction:** `angle` is in **radians**, rotating **clockwise on
  screen** (matching Midnight's y-down coordinate system, where
  `(Math.cos(a), Math.sin(a))` points right at `0`, down at `Math::PI / 2`,
  left at `Math::PI`, and up at `-Math::PI / 2`, so `Math.atan2(dy, dx)`
  passes straight to `angle:` with no sign flip or unit conversion).
- **Position and pivot:** `(x, y)` keeps its exact upright meaning — the top
  left corner of the upright box (`width` by `height` for `Draw.rect`,
  `image.width * scale` by `image.height * scale` for `Draw.image`). Rotation
  pivots around the center of that box:
  - `Draw.rect`: `(x + width * 0.5, y + height * 0.5)`
  - `Draw.image`: `(x + (image.width * scale) * 0.5, y + (image.height * scale) * 0.5)`
  An entity whose `(x, y)` is its center writes
  `Draw.image(e.x - img.width * scale * 0.5, e.y - img.height * scale * 0.5, img, scale, WHITE, angle: e.angle)`.
- **Orthogonality with quarter turns:** `Draw.image(x, y, BAR.turn_cw, 2, WHITE, angle: a)`
  places the turned box (`BAR.height * 2` wide by `BAR.width * 2` high) at
  `(x, y)` and rotates it by `a` around its center.
- **Evaluation order:** arguments evaluate left to right as written: the five
  positional arguments first, then `angle`. A runtime error in an earlier
  argument (such as an out-of-range sheet index in `image`) stops the program
  before `angle` is evaluated.
- **Where allowed:** everywhere `Draw.image` and `Draw.rect` are allowed —
  ordinary systems, functions, top-level code, independent loops on several
  cores, and GPU systems (strict and non-strict). A rotated draw counts as
  one draw statement (32 bytes per record, weight 8 plus its arguments).
- **No new runtime errors:** `angle: 0` draws identically to the upright
  statement; a `NaN` or infinite `angle` (`+Infinity` or `-Infinity`) covers
  no pixels and is not a runtime error.

---

### Which pixels a rotated image or rectangle covers

This extends "Which pixels a shape covers" and "Which pixels an image
covers", with their pixel centers `(px, py)` and 32-bit steps. Every `+`, `-`
and `*` below is one 32-bit IEEE 754 operation, rounded to nearest on its
own, never fused and never reassociated, on the 32-bit numbers the draw
keeps.

**Nothing.** Extending "The tests, exactly": a rotated `Draw.image` or
`Draw.rect` covers no pixel when `angle` is `NaN`, `+Infinity` or
`-Infinity`, in addition to the existing rules for its other numbers, sizes
and `Image()`.

**Zero-angle identity.** When `angle` is zero (`+0.0` or `-0.0`) or subnormal
(`(bits & 0x7f800000u) == 0u`, matching `sincos_f32`'s flush-to-zero rule),
`(qx, qy) = (px, py)` directly, with no pivot arithmetic. A draw with
`angle: 0`, `angle: -0.0` or a subnormal `angle` therefore covers the exact
same pixels as the upright draw at every position and window scale, and every
GPU and CPU takes the exact same branch.

**Non-zero finite `angle`.**

1. Compute the pivot `(cx, cy)`:
   - For `Draw.rect`: `cx = x + width * 0.5`, `cy = y + height * 0.5`.
   - For `Draw.image` (with oriented grid `G = image.width`,
     `R = image.height` and scale `u`): `bw = f32(G) * u`, `bh = f32(R) * u`,
     `cx = x + bw * 0.5`, `cy = y + bh * 0.5`.
2. Compute `(s, c) = sincos_f32(angle)` by Midnight's exact 32-bit algorithm
   (`docs/trig.md`).
3. Inverse-rotate the pixel center `(px, py)` around `(cx, cy)` (undoing
   clockwise rotation by `angle`):
   ```
   dx = px - cx
   dy = py - cy
   rx = (dx * c) + (dy * s)
   ry = (dy * c) - (dx * s)
   qx = cx + rx
   qy = cy + ry
   ```
4. Test `(qx, qy)` by the upright rule:
   - For `Draw.rect`: covered when `x <= qx < x + width` and
     `y <= qy < y + height`.
   - For `Draw.image`: covered when `(qx, qy)` lies in the rectangle of a
     texel in column `c` (`0..G-1`) and row `r` (`0..R-1`), by
     `x + c * u <= qx < x + (c + 1) * u` and
     `y + r * u <= qy < y + (r + 1) * u`, taking the source texel `(tc, tr)`
     from the 3-bit $D_4$ rule and multiplying by `color` as in 0.12.

- **No overlap or gap between texels:** because `(qx, qy)` is tested against
  the upright texel bounds, at most one texel covers any pixel, so a rotated
  image remains one draw for translucent blending.
- **Rect-image consistency:** when `scale` is a binary-exact number (such as
  1, 2 or 0.5), `Draw.image(x, y, img, scale, WHITE, angle: a)` of an opaque
  image covers the exact same pixels as
  `Draw.rect(x, y, img.width * scale, img.height * scale, c, angle: a)`.

**Determinism of a frame.** Because `(s, c)` is bit-exact across every device
and CPU and every product and sum of the rule passes through a barrier,
rotated images and rectangles require **no new pixel-difference allowance**:
a device may differ only under the existing 0.12 rule (at a pixel where the
two sides of a test are equal or one 32-bit step apart, or for infinite,
subnormal or overflowing numbers, and within one step per translucent draw).

Guidance for the reference: hard-edged rotated pixel art reads cleanly at
larger scales (such as 4 or more pixels per texel), while at 1 pixel per
texel single-texel lines break up and shimmer — use `.turn_cw`, `.turn_ccw`
and `.turn_180` for crisp 90-degree pixel-art rotations.

---

### `draws`, `query`, `resource` and JSON

- **Quarter-turned images** print in their canonical `to_s` form in `draws`,
  `query`, `resource` and `puts`:
  ```
  midnight: drive:   Draw.image(256.0, 16.0, ROAD.turn_cw, 2.0, Color(255, 255, 255, 255))
  ```
- **Rotated draws** echo the statement that made them, printing `, angle: `
  and the 32-bit `Float32` text form after `Color(...)` whenever `angle:` was
  written (including `angle: 0.0`, `angle: -0.0`, `angle: NaN`,
  `angle: Infinity`):
  ```
  midnight: drive:   Draw.rect(120.0, 80.0, 8.0, 3.0, Color(24, 24, 30, 140), angle: 0.5)
  midnight: drive:   Draw.image(40.0, 52.5, CAR.flip_x.turn_cw, 2.0, Color(255, 255, 255, 255), angle: -0.25)
  ```
  Draws written without `angle:` print unchanged.
- **JSON (`format` stays `2`):**
  - An `Image` object keeps its member order (`name`, optional `frame`,
    `flip_x`, `flip_y`) and adds optional `"turn"` (`"cw"` or `"ccw"`) at the
    end, omitted when not quarter-turned.
  - A `"rect"` or `"image"` shape object keeps its member order and adds
    optional `"angle"` (a `Float32`, or `"NaN"`, `"Infinity"`, `"-Infinity"`)
    after `"color"` when `angle:` was written, omitted otherwise:
    ```json
    {"shape":"rect","x":120.0,"y":80.0,"width":8.0,"height":3.0,"color":[24,24,30,140],"angle":0.5}
    {"shape":"image","x":40.0,"y":52.5,"image":{"name":"CAR","flip_x":true,"flip_y":false,"turn":"cw"},"scale":2.0,"color":[255,255,255,255],"angle":-0.25}
    ```

---

### Diagnostics

All diagnostics follow Midnight's style: one line, lower case, backticks
around source names, no trailing period, hint in the label.

**Quarter turns on `Image` and `Sheet`:**

| Written | Message | Label |
| ------- | ------- | ----- |
| `img.rotate_90`, `.rot90`, `.rotate90`, `.turn_90`, `.turn90`, `.turn_right`, `.rotate_cw`, `.cw`, `.rotated_cw` | ``unknown method `NAME` for `Image` `` | ``turn 90 degrees clockwise with `.turn_cw` `` |
| `img.rotate_270`, `.rot270`, `.rotate270`, `.turn_270`, `.turn270`, `.turn_left`, `.rotate_ccw`, `.ccw`, `.rotated_ccw` | ``unknown method `NAME` for `Image` `` | ``turn 90 degrees counter-clockwise with `.turn_ccw` `` |
| `img.rotate_180`, `.rot180`, `.rotate180`, `.turn180` | ``unknown method `NAME` for `Image` `` | ``turn 180 degrees with `.turn_180` `` |
| `img.rotate(…)`, `.rotate`, `.rotated(…)`, `.rotated`, `.turn(…)`, `.turn` | ``unknown method `NAME` for `Image` `` | ``use `.turn_cw`, `.turn_ccw` or `.turn_180` for quarter turns, or `angle:` on `Draw.image` `` |
| `img.transpose`, `.flip_d`, `.flip_diag`, `.flip_diagonal` | ``unknown method `NAME` for `Image` `` | ``combine `.flip_x` with `.turn_cw` or `.turn_ccw` `` |
| `WALK.turn_cw`, `.turn_ccw`, `.turn_180` (on a sheet) | ``a sheet has `frames`, `columns` and `rows` `` | ``pick a frame first: `WALK[i].turn_cw` `` (matching the name written) |

**Named option `angle:` and draw form errors:**

For `Draw.image` and `Draw.rect` (`{statement}` below), named arguments are
checked alongside the existing argument-form rules in this order, reporting at
most one form error per statement (returning early after a form error):

1. A named argument before a positional argument (such as
   `Draw.image(x: 8, 8, HERO, 2, WHITE)` or
   `Draw.image(x, y, HERO, 2, angle: 0.5, WHITE)`), anchored on the first
   named keyword:
   `named options come after the positional arguments`, label
   ``write `Draw.image(x, y, image, scale, color, angle: a)` `` (or the
   `Draw.rect` form).
2. A duplicate `angle:`, anchored on the duplicate `angle` keyword with a note
   pointing to the first `angle:`:
   `` `angle` was already given ``.
3. An unknown named option on `Draw.image` or `Draw.rect`, anchored on the
   unknown option keyword:
   - `rotation:`, `rot:`, `rad:`, `radians:`:
     `` `{statement}` has no option `NAME` ``, label
     ``use `angle:` (in radians, clockwise)``;
   - `deg:`, `degrees:`:
     `` `{statement}` has no option `NAME` ``, label
     ``use `angle:` in radians: `deg * Math::PI / 180.0` ``;
   - `pivot:`, `origin:`, `center:`, `anchor:`:
     `` `{statement}` rotates around its center ``, label
     ``offset `x` and `y` with `Math.cos` and `Math.sin` to rotate around another point``;
   - `flip_x:`, `flip_y:`, `flip:` (on `Draw.image` only; on `Draw.rect`,
     falls through to "any other name"):
     `` `Draw.image` has no option `NAME` ``, label
     ``mirror the image value instead: `image.flip_x` ``;
   - any other name (such as `x:`, `image:`, `color:`):
     `` `{statement}` has no option `NAME` ``, label
     ``only `angle:` is given by name: `Draw.image(x, y, image, scale, color, angle: a)` `` (or `Draw.rect`'s form).
4. Positional-order and arity rules on the positional arguments (after
   partitioning `args` into `(positional, angle)` so `positional.len()` is
   checked independently of `angle:`):
   - On `Draw.image`, rules 2–5 from 0013 keep their order (`Color` first;
     image/sheet/string first or second; 4 positional args with last not
     `Color`; 6 positional args where 4th and 5th are numbers → `takes one scale`),
     followed by: 6 positional args (no `angle:`) where 5th is `Color` →
     `` `Draw.image` takes its angle by name `` (anchored on the statement
     span, matching `takes one scale`), label
     ``write `Draw.image(x, y, image, scale, color, angle: a)` ``.
   - On `Draw.rect`, 6 positional args (no `angle:`) where 5th is `Color` (or
     5th is a number and 6th is `Color`) →
     `` `Draw.rect` takes its angle by name `` (anchored on the statement
     span), label
     ``write `Draw.rect(x, y, width, height, color, angle: a)` ``.
   - If `positional.len() != 5`: when `angle:` is present, report
     `` `{statement}` takes 5 arguments before `angle:`, but N were given ``;
     when `angle:` is absent, keep the existing
     `` `{statement}` takes 5 arguments, but N were given ``.
5. Type check on `angle:`'s value: expects `Float` (`Int` converts to
   `Float`); any other type gives the standard type mismatch error.

For the other draws when `angle:` is given by name (returning early so no
follow-up arity error is emitted):

| Written | Message | Label |
| ------- | ------- | ----- |
| `Draw.circle(..., angle: a)` | `` `Draw.circle` takes no `angle` `` | `a circle is the same at every angle` |
| `Draw.line(..., angle: a)` | `` `Draw.line` takes no `angle` `` | `give the rotated endpoints x1, y1, x2, y2` |
| `Draw.triangle(..., angle: a)` | `` `Draw.triangle` takes no `angle` `` | `give the rotated corners` |
| `Draw.text(..., angle: a)` | `` `Draw.text` takes no `angle` `` | `text cannot be rotated` |

Other named arguments on `Draw.circle`, `Draw.line`, `Draw.triangle` and
`Draw.text` keep their existing `` `Draw.NAME` takes no arguments by name ``
diagnostic (also returning early).

**Other toolkit names** (where the program defines nothing by that name):

| Written | Message | Label |
| ------- | ------- | ----- |
| `Draw.image_rotated`, `Draw.rotated_image`, `Draw.sprite_rotated`, `Draw.image_ex`, `Draw.texture_pro` | `` `Draw` has no `NAME` `` | ``write `Draw.image(x, y, image, scale, color, angle: a)` `` |
| `Draw.rect_rotated`, `Draw.rotated_rect`, `Draw.rect_pro` | `` `Draw` has no `NAME` `` | ``write `Draw.rect(x, y, width, height, color, angle: a)` `` |
| `Math.radians`, `Math.rad`, `Math.deg_to_rad`, `Math.to_radians` | ``unknown function `Math.NAME` `` | ``angles are in radians: multiply degrees by `Math::PI / 180.0` `` |
| `deg_to_rad(…)`, `radians(…)` | ``unknown function `NAME` `` | ``angles are in radians: multiply degrees by `Math::PI / 180.0` `` |
| `Math.degrees`, `Math.deg`, `Math.rad_to_deg`, `Math.to_degrees` | ``unknown function `Math.NAME` `` | ``angles are in radians: multiply by `180.0 / Math::PI` `` |
| `rad_to_deg(…)`, `degrees(…)` | ``unknown function `NAME` `` | ``angles are in radians: multiply by `180.0 / Math::PI` `` |

---

### What this spec must not preclude

| Later | What keeps it open |
| ----- | ------------------ |
| Exact `Math.exp`, `Math.log` and `**` (ordinary and strict GPU) | Same architecture: correctly-rounded C11 in `runtime/midnight_trig.c` (or companion math file) for 64-bit, pure-`u32` IR helpers in `src/emit/gpu/helpers.rs` for 32-bit, lifting the remaining compile errors in `src/check/gpu.rs`. |
| `Math.asin`, `Math.acos`, `Math.atan`, `Math.sinpi`, `Math.cospi`, `Math::TAU` | Additive members on `Math`. `sinpi`/`cospi` directly reuse the quarter-turn `eval_S_minimax`/`eval_C_minimax` polynomials already defined in `docs/trig.md`. |
| Compile-time constant folding of `Math.*` in Rust | Because 64-bit `Math.sin`/`cos`/`tan`/`atan2` are specified as IEEE 754-2019 correctly rounded ($\le 0.5$ ULP), a future Rust constant folder computes the unique mathematical result and matches runtime calls bit-for-bit. |
| Compiler fusion / CSE of `Math.sin(x)` and `Math.cos(x)` | Both 64-bit and 32-bit reductions share the same argument reduction; the compiler can fuse adjacent calls on the same `x` into internal `sincos` without changing a single output bit. |
| Custom rotation pivots (`pivot:` / `origin:`) or filter options (`filter:`) on `Draw.*` | Named options after the five positional arguments are now established in the language; additional named options slot in without changing positional arguments. |
| Rotated `Draw.text` | Deferring `angle:` on `Draw.text` with a clear compile error keeps the slot open once glyph expansion or per-text transforms are designed. |
| Smoothed / bilinear rotated sprites | `SHAPE_WGSL` maps `(px, py)` to exact rotated local coordinates `(qx, qy)` and reads texels from a storage buffer by index; bilinear filtering by hand from `(qx, qy)` extends the same pipeline without relying on a hardware sampler. |
| Decoupled render passes / variable FPS | Rotated draws and quarter turns live purely inside the tick's draw list (`MnDraw`) and read no render state back into simulation state. |
| 3D math and rotations (vectors, matrices, quaternions) | Exact 64-bit and 32-bit `sin`/`cos`/`tan`/`atan2` give 3D transforms, camera projections and deterministic wind/leaf simulations the portable trig foundation they require. |

---

### The compiler

- **Parser & AST (`src/parser.rs`, `src/ast.rs`):** `Parser::args` already
  parses `name: expr` into `ast::Arg`; no grammar or parser changes are
  required.
- **TIR (`src/tir.rs`, a contract):**
  - `Builtin` gains `ImageTurnCw`, `ImageTurnCcw`, `ImageTurn180`.
  - `StmtKind::Draw` carries `args: Vec<Expr>` in source evaluation order:
    5 expressions for upright `Rect`/`Image`, 6 expressions when `angle:` is
    present (the 6th expression being the `Float` angle).
  - `Capabilities` gains `ordinary_trig: bool`, computed by
    `Capabilities::of` over every TIR region emitted as ordinary C
    (`program.consts`, `program.resources`, `program.funcs`, `program.main`,
    and non-GPU `program.systems`, excluding `system.gpu == true` bodies)
    whenever `Builtin::{Sin, Cos, Tan, Atan2}` appears. `src/driver.rs`
    compiles and links `runtime/midnight_trig.c` only when
    `Capabilities.ordinary_trig` is true. (Because `src/emit.rs` emits every
    `def` in `program.funcs` into `program.c`, including `program.funcs`
    ensures `--debug` builds never have an unresolved `mn_sin`/`mn_cos`/
    `mn_tan`/`mn_atan2` symbol while GPU-block-only trig without a `def`
    still omits `midnight_trig.c`.)
- **Checker (`src/check/`):**
  - `src/check/gpu.rs`: remove `Builtin::{Sin, Cos, Tan, Atan2}` from the
    `strict` rejection list (keeping `Exp`, `Log` and non-square `**`).
  - `src/check/images.rs` & `src/check/members.rs`: add `.turn_cw`,
    `.turn_ccw`, `.turn_180` on `Image`; add `"turn_cw"`, `"turn_ccw"`,
    `"turn_180"` to `builtin_method_names(&Type::Image)` so typo suggestions
    work; update `eval_known_image_ast` and `known_image_size` to swap
    `(w, h)` on `.turn_cw`/`.turn_ccw` and preserve `(w, h)` on `.turn_180`
    so `.width` and `.height` fold accurately through arbitrary chains of
    flips and quarter turns in constants and GPU systems; add the
    quarter-turn and sheet diagnostics.
  - `src/check/exprs.rs`: allow `.turn_cw`, `.turn_ccw`, `.turn_180` in
    `constant_form`, and include `ImageTurnCw | ImageTurnCcw | ImageTurn180`
    in `is_pure`.
  - `src/check/stmts.rs`: extend `Checker::draw` to accept optional trailing
    `angle:` on `Draw.image` and `Draw.rect`, coercing `Int` to `Float` via
    `self.store(..., &Type::Float)`, with the exact diagnostic order above.
  - `src/check/effects.rs`: `ImageTurnCw`/`ImageTurnCcw`/`ImageTurn180` have
    no effect and weight `1` (same as `ImageFlipX`/`ImageFlipY`).
- **Ordinary C emission (`src/emit/expr.rs`, `src/emit/stmt.rs`,
  `src/emit/analysis.rs`, `src/driver.rs`):**
  - `analysis::fold` folds `ImageTurnCw`, `ImageTurnCcw`, `ImageTurn180` on
    `Folded::Image(head, frame)` using the exact right-composition formulas.
  - `Builtin::{Sin, Cos, Tan, Atan2}` emit `mn_sin`, `mn_cos`, `mn_tan`,
    `mn_atan2`.
  - `Builtin::{ImageTurnCw, ImageTurnCcw, ImageTurn180}` emit
    `mn_image_turn_cw`, `mn_image_turn_ccw`, `mn_image_turn_180`.
  - Upright 5-arg `Draw.rect` continues to emit inline `mn_draw()`
    (`MN_DRAW_RECT`) and upright 5-arg `Draw.image` continues to emit
    `mn_draw_image` (unchanged generated C for pre-0.13 programs). 6-arg
    rotated calls emit `mn_draw_rect_angle` and `mn_draw_image_angle` (in
    `src/emit/stmt.rs`, splitting off the 6th `angle` expression before
    `color` after left-to-right evaluation; likewise in
    `src/emit/gpu/lower.rs`, popping `angle` before `color` on 6-arg `Rect`
    and `Image`).
  - `src/driver.rs` includes `runtime/midnight_trig.c` in the C compilation
    only when `Capabilities.ordinary_trig` is true.
- **GPU lowering & helpers (`src/emit/gpu/`):**
  - `src/emit/gpu/ir.rs` (plus `c.rs`, `wgsl.rs` and `weight.rs`): add
    `BinOp::BitOr` (`|`) and `MathFn::Clz` (emitted as
    `x == 0u ? 32u : (uint32_t)__builtin_clz(x)` in C and
    `countLeadingZeros(x)` in WGSL), and remove the now-unused
    `MathFn::{Sin, Cos, Tan, Atan2}` variants. `ir::Stmt::Draw` already
    supports 6 `DrawWord` entries per record.
  - `src/emit/gpu/helpers.rs`: add non-`SHADER_ONLY` pure-`u32` `ir::Func`
    helpers `g32_sin`, `g32_cos`, `g32_tan`, `g32_atan2` (and single-word
    internal helpers `g32_mul32_hi`, `g32_pack_f32`, `g32_eval_s`,
    `g32_eval_c`, `g32_eval_atan_p`), using Rust statement-builders for
    multi-word intermediates (`mul32x32`, `div64_32_norm`, `reduce_pio2`,
    matching `mul64`/`sub64` in `helpers.rs`), implementing `docs/trig.md`
    verbatim. Emitted identically into both C and WGSL (never `SHADER_ONLY`,
    never needing `mn_z`).
  - `src/emit/gpu/lower.rs`:
    - Lower `Builtin::{Sin, Cos, Tan, Atan2}` to calls to `g32_sin`,
      `g32_cos`, `g32_tan`, `g32_atan2` in **both** plain and strict GPU
      blocks.
    - Lower `Builtin::{ImageTurnCw, ImageTurnCcw, ImageTurn180}` to inline
      bit operations on `Image.head` (guarding `id != 0`), matching
      `mn_image_turn_*`.
    - Lower 6-arg `Shape::Image` (popping `angle` before `color`) to
      `ir::Stmt::Draw` with kind `MN_DRAW_IMAGE_ROTATED` (8) and
      `n[5] = DrawWord::F32(angle)`.
    - Lower 6-arg `Shape::Rect` (popping `angle` before `color`) to
      `ir::Stmt::Draw` with kind `MN_DRAW_RECT_ROTATED` (9) and
      `n[4] = DrawWord::F32(angle)`.
  - `src/emit/gpu/weight.rs`: give `g32_sin`, `g32_cos`, `g32_tan` and
    `g32_atan2` fixed weight `HEAVY` (`8`), matching the reference's weight
    for every `Math` function, without recursing into their helper bodies.
  - `src/emit/gpu/check.rs`: `s32_check` stays unchanged (does not pull trig
    helpers into non-trig strict GPU programs).
- **Eval harness (`src/bin/midnight-eval/draws.rs`):** accept optional
  `.turn_cw`/`.turn_ccw` on image values (rejecting non-canonical suffixes
  such as `.flip_y.turn_cw` or `.turn_cw.flip_x` in `is_image`), and add
  `angle: Option<u32>` to `Shape::Draw` and `Shape::Image` for optional
  trailing `, angle: N` on `Draw.rect` and `Draw.image` (keeping upright
  draws distinct from `angle: 0.0`, and keeping `swapped()`/`by_center()`
  accurate).

---

### The runtime

- **`runtime/midnight_trig.c` (new, optional):** C11 implementation of
  `mn_sin`, `mn_cos`, `mn_tan` and `mn_atan2` adapted from MIT-licensed
  CORE-MATH (`cr_sin`, `cr_cos`, `cr_tan`, `cr_atan2`), stripped of
  `<fenv.h>` and `errno` writes so every function is pure, reentrant and safe
  to call from pieces of split loops (`MN_IN_PIECE`). Uses explicit `fma()`
  when hardware FMA is available (`defined(__FMA__) || defined(__ARM_FEATURE_FMA)`)
  and CORE-MATH's software `NO_FMA` Dekker-splitting path otherwise, so it is
  unaffected by `-ffp-contract=off` and produces identical 64-bit results
  with or without hardware FMA. Compiles cleanly with `-Wall -Wextra -Werror`
  and `-fsanitize=address,undefined` on all supported targets (`x86_64` and
  `aarch64`, Linux and macOS). Retains the MIT license notice at the top of
  the file.
- **`runtime/midnight_rt.h` (a contract):**
  - Under `/* ---- Numbers ---- */`: declare `double mn_sin(double x)`,
    `double mn_cos(double x)`, `double mn_tan(double x)` and
    `double mn_atan2(double y, double x)` (automatically permitted in
    "Several threads" pieces).
  - Under `/* ---- Images ---- */`: define `MN_IMAGE_SWAP (1u << 18)`, add
    `mn_image_turn_cw`, `mn_image_turn_ccw`, `mn_image_turn_180`, update
    `mn_image_width` and `mn_image_height` to swap `cell_width` and
    `cell_height` when `(img.head & MN_IMAGE_SWAP) != 0`, and list the three
    turn functions under "Several threads".
  - Under `/* ---- Drawing ---- */`: add `MN_DRAW_IMAGE_ROTATED = 8` and
    `MN_DRAW_RECT_ROTATED = 9` to the `MnDraw` kind enum (`sizeof(MnDraw)`
    stays 32 bytes), declare
    `void mn_draw_image_angle(float x, float y, MnImage image, float scale, MnColor color, float angle)`
    and
    `void mn_draw_rect_angle(float x, float y, float width, float height, MnColor color, float angle)`
    (upright `Draw.rect` continues to emit inline `mn_draw()`), and list both
    under "Several threads".
- **`runtime/midnight_rt.c` and `runtime/midnight_window_state.c`:**
  - `mn_sb_image` and `mn_json_image`: emit canonical flips-first, then
    optional `.turn_cw`/`.turn_ccw` (text) and optional `"turn":"cw"|"ccw"`
    (JSON).
  - `mn_draw_image_angle` and `mn_draw_rect_angle`: fill kind 8
    (`n[0..2] = x, y, scale`, `n[3..4] = image.head, image.frame`,
    `n[5] = angle`) and kind 9 (`n[0..3] = x, y, width, height`,
    `n[4] = angle`, `n[5] = 0.0f`) records, safe in pieces.
  - `draw_listed`, shape tables (`shapes[]`/`names[][]`/`numbers[]` or
    explicit branches), `window_draws` and `draws_json`: include kinds 8 and
    9, printing `, angle: <float32>` after `Color(...)` and writing
    `"angle":<float32>` after `"color"` in JSON (with `"shape":"image"` /
    `"shape":"rect"`).
- **`runtime/midnight_window.c` (`SHAPE_WGSL` and pipeline):**
  - Add an 8-byte read-only storage buffer `win.shape_zeros` holding
    `{0u, 0u}`, bound at `@group(0) @binding(4) var<storage, read> mn_z: array<u32, 2>`
    with `WGPUShaderStage_Vertex | WGPUShaderStage_Fragment` across all four
    `(MN_TEXT, MN_IMAGES)` bind-group permutations, and destroy/release
    `win.shape_zeros` in `shapes_drop()`. Replace `zbits` in `var<uniform> u`
    with padding `_pad: u32` so `struct U` stays 32 bytes (closing the
    uniform-inlining hazard on software drivers for all shapes, text and
    images).
  - Define `mul(x, y)`, `add(x, y)` and `sub(x, y)` unconditionally outside
    `#ifdef MN_IMAGES`, guarding both operands with `mn_z[0]` and `mn_z[1]`
    **and** guarding the result of `mul` with `mn_z[0]` (or equivalently
    wrapping every `+` and `-` in `edge`, `text_edge`, `circle` and `line` in
    `add`/`sub` as well), so no product can fuse into an FMA with an adjacent
    plain `+`/`-` anywhere in `SHAPE_WGSL`.
  - Include pure-`u32` `u32_sincosf` unconditionally in `SHAPE_WGSL` (so
    rotated `Draw.rect` works in programs compiled without `-DMN_IMAGES`).
  - Extend `struct V` with `@location(2) @interpolate(flat) cs: vec2<f32>`.
  - In `vs`:
    - `case 7u` (`MN_DRAW_IMAGE`) and `case 8u` (`MN_DRAW_IMAGE_ROTATED`):
      derive display grid `(G, R)` using `sw = (b.x & 0x40000u) != 0u`. For
      `case 8u`, reject non-finite `angle` via
      `(b.z & 0x7f800000u) == 0x7f800000u`; when zero or subnormal via
      `(b.z & 0x7f800000u) == 0u`, use upright bounds and `cs = vec2(1.0, 0.0)`;
      otherwise compute `(s, c)` via `u32_sincosf(b.z)`, pass `cs = vec2(c, s)`,
      and compute the conservative rotated AABB
      `ex = abs(c) * rx + abs(s) * ry`, `ey = abs(s) * rx + abs(c) * ry`
      around `(cx, cy)` before the existing `±1.0` pixel pad and frame clamp,
      guarding `lo`/`hi` against `NaN` from infinite boxes (`(+Inf) - (+Inf)`)
      before `clamp` (skipping or clamping to the full frame so `clamp` never
      receives `NaN`).
    - `case 9u` (`MN_DRAW_RECT_ROTATED`, **outside** `#ifdef MN_IMAGES`,
      explicitly assigning `shown`): reject non-finite `angle` via
      `(b.y & 0x7f800000u) == 0x7f800000u` (in addition to `is_nan` on
      `x, y, width, height`), require `width > 0.0 && height > 0.0`, test
      zero/subnormal via `(b.y & 0x7f800000u) == 0u`, and compute `cs`, the
      conservative rotated AABB, and the `NaN`-safe `lo`/`hi` clamp
      identically.
  - In `fs`:
    - `case 7u` and `case 8u`: for `case 8u` when
      `(v.b.z & 0x7f800000u) != 0u`, inverse-rotate `c` around `(cx, cy)`
      using `v.cs.x` (`cos`) and `v.cs.y` (`sin`) through `mul`/`add`/`sub`,
      then run `image_locate` with `(G, R)` and the 3-bit $D_4$ index rule
      (`fx`, `fy`, `sw`).
    - `case 9u` (**outside** `#ifdef MN_IMAGES`): when
      `(v.b.y & 0x7f800000u) != 0u`, inverse-rotate `c` around `(cx, cy)`
      using `v.cs`, then run the upright rectangle test.

---

### The reference renderer

`tests/render/mod.rs` is updated to:

- Add `angle: Option<f32>` to `Draw`, parse canonical quarter turns
  (`.turn_cw`, `.turn_ccw`) in `parse_image_ref` and optional trailing
  `, angle: <f32>` on `Draw.rect` and `Draw.image` in `parse_draw`.
- Include a pure Rust implementation of `docs/trig.md`'s pure-`u32`
  `u32_sincosf` (matching the C and WGSL algorithm bit-for-bit).
- Render all 8 $D_4$ orientations on upright and rotated images using the
  exact 3-bit index rule (`G`/`R` swap, `fx`, `fy`, `sw`).
- Update `bounds()` and `render_image()` to compute the conservative rotated
  AABB (with `NaN`-safe clamping) so rotated corners are not clipped to the
  upright box, and render rotated `Draw.rect` and `Draw.image` using the
  exact per-pixel rule above (including the integer-bit zero/subnormal
  short-circuit `(angle.to_bits() & 0x7f80_0000) == 0` and non-finite
  `angle` rejection).
- Unit tests in `tests/render/mod.rs`:
  - All 8 $D_4$ orientations on a non-square image (`13 × 7`) verifying exact
    corner texel coordinates (`o = 5` is 90° CW, `o = 6` is 90° CCW).
  - The scale-1.5 zero-angle counterexample (`300 × 200` at scale `1.5`,
    `x = 0.333333343f`, `width = 100.0f`), proving `angle: 0.0`,
    `angle: -0.0` and a subnormal `angle` match upright draws bit-for-bit.
  - Rotated rect and opaque rotated image pixel equality at binary-exact
    scales.
  - Non-finite angles (`NaN`, `+Infinity`, `-Infinity`) covering no pixels.
  - Huge angles (`1e20`, `0x6f79be45`) and negative angles.

---

### Tests

- **64-bit trig unit and run tests:**
  - `tests/run/math_trig_exact.12am`: exact 64-bit `Math.sin`, `Math.cos`,
    `Math.tan` and `Math.atan2` covering all 49 `atan2` special-value
    combinations, `±0.0`, `±Infinity`, `NaN`, subnormals (including
    `atan2(1e-320, 1e-320)` and `atan2(1e308, 1e308)`), symmetry, range
    bounds, quadrant boundaries, Kahan's worst-case double
    (`6381956970095103 * 2^797`), constant expressions, and an independent
    split `each` loop (`.split`, `thread_programs`).
  - A Rust/C unit test checking `mn_sin`, `mn_cos`, `mn_tan` and `mn_atan2`
    against known correctly-rounded Table Maker's Dilemma hard-to-round
    doubles and verifying bit-identity across release, debug, software
    `NO_FMA` (`-march=x86-64`) and hardware FMA (`-mfma` on `x86_64` hosts;
    native FMA vs. forced `NO_FMA` on `aarch64`).
- **32-bit trig unit, run and device tests:**
  - `tests/run/gpu_trig_exact.12am` and `tests/run/strict_trig.12am` (with
    no `# tolerance:` line!): exact `Math.sin`, `Math.cos`, `Math.tan` and
    `Math.atan2` in both plain `gpu system` and `strict gpu system`, and in a
    shared `def` called from ordinary code, a plain GPU system and a strict
    GPU system; covering all 49 `atan2` specials, subnormals (FTZ/DAZ),
    quadrant boundaries, and the top-5 worst `binary32` cancellation floats
    (`0x6f79be45`, `0x50a3e87f`, `0x6ff9be45`, `0x5123e87f`, `0x437ce5f1`).
  - `src/emit/tests/gpu.rs`: CPU test compiling `g32_sin`, `g32_cos`,
    `g32_tan` and `g32_atan2` to C and verifying exact special values,
    monotonicity, top-5 cancellation floats and 2,000,000 strided/random
    inputs on every `cargo test`.
  - `tests/device/strict_trig.c` + `gpu_strict_trig` in `tests/suite.rs` and
    `gpuTestsFor` in `flake.nix` (mirroring `tests/device/strict_div_sqrt.c`):
    extracts all `fn g32_*` functions emitted for `sin`/`cos`/`tan`/`atan2`
    from `midnight emit-wgsl` in declaration order and runs them on the
    device vs. CPU:
    - Hardware (`MIDNIGHT_TEST_GPU=hardware`): **all $2^{32}$** `Float32`
      bit patterns for `sin`, `cos` and `tan`, plus all 49 specials,
      extremes, subnormals and $2^{24}$ pairs for `atan2`.
    - Software (`MIDNIGHT_TEST_GPU=software`, `llvmpipe` / `nix flake check`):
      stride-256 sweep ($2^{24}$ inputs) plus all 33 special/cancellation
      values for `sin`/`cos`/`tan`, plus all 49 specials and $2^{20}$ pairs
      for `atan2`.
    - Requires **0 bit differences** between GPU and CPU and max error
      $\le 0.53$ ULP (0 errors $\ge 2$ ULP) against the 64-bit reference.
- **Quarter turns and rotation tests:**
  - `tests/run` (with `.drive` and `.draws`, tested in text and JSON by
    `draws_match_expected` and `run_both_forms`, and updating `compare_draws`
    `parts()` in `tests/suite.rs` to split off optional `, angle: ...` so
    tolerant GPU `.draws` tests work on rotated draws too):
    - Every $D_4$ identity and non-commutativity (`flip_x.turn_cw == turn_cw.flip_y`,
      `flip_x.turn_cw != turn_cw.flip_x`, `turn_180 == flip_x.flip_y`, four
      `turn_cw` = identity), `.width`/`.height` swap on non-square images
      (runtime, constant expression, sheet frame, and GPU known image),
      canonical `to_s`, `query`, `resource` and `draws` output for all 8
      orientations and `Image()`.
    - Rotated `Draw.image` and `Draw.rect` in ordinary code, functions, split
      loops (`.split`, `thread_programs`), plain GPU systems and strict GPU
      systems (`gpu_programs` with `.draws`, exact on CPU and GPU!).
    - Left-to-right evaluation order (all 6 arguments printing; sheet index
      failure preventing `angle` evaluation in `tests/panic`).
    - Edge angles: `0.0`, `-0.0`, subnormal, `NaN`, `+Infinity`, `-Infinity`,
      negative angles, huge angles (`1e20`, `0x6f79be45`), `Int` angle
      converting to `Float`, rotated draw before `Window.open`.
  - `tests/fail`: every new diagnostic in the tables above (all quarter-turn
    aliases, sheet turn error, named option before positional, duplicate
    `angle:`, all unknown option hints, wrong positional count with `angle:`,
    6-arg positional `Draw.image` and `Draw.rect` hints, `angle:` on
    `circle`/`line`/`triangle`/`text`, `Draw.image_rotated`/`Draw.rect_rotated`,
    `Math.radians`/`Math.degrees`).
  - Updated pre-existing fail and unit tests: remove
    `tests/fail/strict_math_{sin,cos,tan,atan2}.{12am,err}`; switch
    `tests/fail/strict_function_math.{12am,err}` and
    `src/check/tests/gpu.rs` (`a_function_is_checked_for_each_kind_of_system_that_calls_it`)
    to `Math.exp`; update `src/check/tests/gpu.rs`
    (`every_inexact_function_is_an_error_in_a_strict_system`) so trig is
    allowed while `Math.exp`, `Math.log` and non-square `**` remain errors;
    update `tests/fail/draw_image_form.{12am,err}` (lines 10, 11 and 22) and
    `src/check/tests/images.rs` (`draw_image_form_types_and_toolkit_hints`,
    lines 670 and 678) for the new named-option and 6-arg angle diagnostics.
  - `tests/loops`: an `each` calling `Math.sin`/`cos`/`tan`/`atan2`, turning
    images and drawing rotated images/rects runs on several cores (`cores`).
  - `tests/json` and `tests/json_lines/mod.rs`: update `text_leaves` to
    consume `.turn_cw`/`.turn_ccw` after `.flip_x`/`.flip_y`, enforce
    `flip_y == false` when `"turn"` is present in `image_text`, and
    round-trip verify `"turn"` on `Image` and `"angle"` on `"rect"` and
    `"image"` draws.
  - `tests/session`: session with quarter-turned images and rotated draws.
  - `window_drawn` and `window_shown`:
    - Programs covering all **four** `(MN_TEXT, MN_IMAGES)` bind-group
      permutations (rotated rects alone; rotated rects + text; rotated images
      alone; rotated images + rotated rects + text), at window scales `1`,
      `1.25`, `1.5` and `2`, held byte-for-byte against `tests/render/mod.rs`
      (within the existing translucent allowance for translucent draws).
    - Includes all 8 $D_4$ orientations on a non-square image, the scale-1.5
      `angle: 0.0`/`-0.0`/subnormal counterexample, non-finite angles, huge
      angles, and GPU-emitted rotated draws.
  - `bench/draws.sh`: adds rotated 16 by 16 images and rotated 16 by 16
    rectangles alongside upright ones; `docs/language.md` ("What a draw
    costs") records the measured frame times.
  - `src/bin/midnight-eval/draws.rs`: unit tests covering `.turn_cw`,
    `.flip_x.turn_ccw`, rejection of non-canonical suffixes (`.flip_y.turn_cw`,
    `.turn_cw.flip_x`), and `, angle: ...` on `Draw.rect` and `Draw.image`.
  - `skill_is_short_and_works`: verifies `skills/midnight/SKILL.md` stays at
    most 150 lines and its commands work.
  - `tests/COVERAGE.md`: maps every new construct, rule and diagnostic.

---

### What rotation and exact trig cost

- **Ordinary 64-bit trig:** competitive with system `libm` on the fast path
  (a few tens of nanoseconds per call); compiled into a program only when
  ordinary code calls `Math.sin`, `Math.cos`, `Math.tan` or `Math.atan2`.
- **32-bit GPU trig:** pure integer ALU with no lookup tables and no branch
  divergence (about 25–45 ns per call on one CPU thread, and sub-millisecond
  for hundreds of thousands of entities on a hardware GPU; about 2–5× native
  on software `llvmpipe`). Costs no storage-buffer binding (`mn_z` is not
  needed). Weight in `midnight loops` / CPU splitting stays 8, as for every
  `Math` function.
- **Quarter turns on `Image`:** 1 bit op (weight 1); `Image` stays 8 bytes;
  zero extra rendering cost over upright images.
- **Rotated `Draw.image` and `Draw.rect`:** `MnDraw` stays 32 bytes;
  `sincos` runs once per rotated draw in the vertex shader and is passed flat
  to the fragment shader, which adds 4 products and 6 additions/subtractions
  per tested pixel (roughly 25–30% extra render time over upright draws on
  `llvmpipe`). The vertex shader rasterizes the conservative rotated bounding
  box (largest at 45 degrees: up to $\sqrt{2}\times$ wider and higher).

---

### The example

`examples/drift.12am`: top-down cars drifting around a closed race course.

- Track corners and markings are built from a single compact picture turned
  with `.turn_cw`, `.turn_ccw` and `.turn_180`.
- Each car stores position, velocity and heading, using exact `Math.sin`,
  `Math.cos` and `Math.atan2` for forward thrust, lateral grip and drift slip
  angle, and draws with `Draw.image(..., angle: car.heading)`.
- When a car's lateral slip exceeds a threshold, it spawns fading tire skid
  marks drawn with `Draw.rect(..., angle: mark.angle)`.
- A player car steers with the arrow keys or WASD while AI cars follow the
  track; in headless driven runs (`examples/drift.drive`, `.draws`, `.out`)
  it produces bit-identical positions, skid marks and draws on every machine
  and device.

---

### Slices

1. **Exact 64-bit ordinary trig.** Add `runtime/midnight_trig.c` (adapted
   MIT CORE-MATH `mn_sin`, `mn_cos`, `mn_tan`, `mn_atan2`, pure/thread-safe,
   `defined(__FMA__) || defined(__ARM_FEATURE_FMA)` with `NO_FMA` fallback,
   `-Wall -Wextra -Werror` and UBSan clean), `Capabilities.ordinary_trig`,
   C emission and `driver.rs` conditional linking, `docs/trig.md` (64-bit
   section), `tests/run/math_trig_exact.12am` and unit tests (including
   software `NO_FMA` vs. hardware FMA parity). Verify `examples/nbody.out`
   and `tests/run/float_modes_agree.out` ordinary lines are unchanged.
2. **Exact 32-bit GPU trig.** Add `BinOp::BitOr` and `MathFn::Clz` to
   `src/emit/gpu/ir.rs` (removing unused `MathFn::{Sin, Cos, Tan, Atan2}`),
   add pure-`u32` `g32_sin`, `g32_cos`, `g32_tan`, `g32_atan2` in
   `src/emit/gpu/helpers.rs`, wire `src/emit/gpu/lower.rs` (both plain and
   strict GPU blocks) and `src/emit/gpu/weight.rs`, lift the strict compile
   error in `src/check/gpu.rs`, update affected `tests/fail` and
   `src/check/tests/gpu.rs`, update `tests/run/float_modes_agree.out` lines
   1–2, add `tests/run/gpu_trig_exact.12am`, `tests/run/strict_trig.12am`,
   `src/emit/tests/gpu.rs` helper sweep, `tests/device/strict_trig.c` +
   `gpu_strict_trig` (in `tests/suite.rs` and `flake.nix` `gpuTestsFor`),
   and finish `docs/trig.md` (adding `./docs/trig.md` to `flake.nix`
   `crateFiles` if read by any Rust test).
3. **Quarter turns and `angle:` without device rendering.** Add `MN_IMAGE_SWAP`,
   `.turn_cw`/`.turn_ccw`/`.turn_180` across checker (`is_pure`,
   `builtin_method_names`, `known_image_size`), `analysis::fold`, C/GPU
   emission, runtime `to_s`/JSON; add optional trailing `angle:` on
   `Draw.image` and `Draw.rect`, kinds 8 and 9 in `MnDraw`,
   `mn_draw_image_angle`/`mn_draw_rect_angle`, `draw_listed` and `draws`
   text/JSON, all new diagnostics, `tests/json_lines/mod.rs`, `compare_draws`
   in `tests/suite.rs` and `src/bin/midnight-eval/draws.rs`. All headless
   run/fail/panic/loops/json/session tests pass.
4. **Pixels.** Move `SHAPE_WGSL`'s anti-FMA zeros to storage buffer `mn_z`
   (`binding(4)` across all four `MN_TEXT × MN_IMAGES` layouts, released in
   `shapes_drop()`), hoist `add`/`sub` out of `#ifdef MN_IMAGES` while
   keeping `mul`'s result barrier, add vertex-stage pure-`u32` `u32_sincosf`
   + flat `cs` varying + kinds 8 and 9 (with integer-bit zero/subnormal test
   and `NaN`-safe rotated bounds) + 3-bit $D_4$ index mapping; update
   `tests/render/mod.rs` and its unit tests; pass `window_drawn` and
   `window_shown` on software and hardware devices across all four window
   scales and all four bind-group permutations.
5. **Example, benchmarks and documents.** Add `examples/drift.12am` (with
   `.drive`, `.draws`, `.out`), extend `bench/draws.sh`, measure and update
   `docs/language.md` (Midnight 0.13), `docs/json.md`, `docs/building.md`
   (documenting optional `runtime/midnight_trig.c` and updating `MATH_FLAGS`
   notes for `-fno-builtin-sin`/`cos`/`tan`/`atan2`), `docs/testing.md`,
   `skills/midnight/SKILL.md` ($\le 150$ lines), `AGENTS.md` (`docs/trig.md`
   under "What defines what", `midnight_trig.c` in rules),
   `tests/COVERAGE.md`, `Cargo.toml` (`0.13.0`), `README.md`, and the spec's
   Outcome.

The reference (`docs/language.md`) changes in these places:

- the version (0.13);
- "Built-ins → Numbers": exact 64-bit rounding for `Math.sin`, `Math.cos`,
  `Math.tan`, `Math.atan2` with link to `docs/trig.md`;
- "Declaring data → Constants" and "Images": `.turn_cw`, `.turn_ccw`,
  `.turn_180`, `.width`/`.height` swap, $D_4$ equality, canonical `to_s`, and
  angle guidance;
- "Drawing": `angle:` option on `Draw.image` and `Draw.rect`, radians
  clockwise, center pivot, top-left `(x, y)`, evaluation order, and teaching
  errors;
- "Which pixels a shape covers" / "The tests, exactly" / "Which pixels an
  image covers": non-finite `angle` under **Nothing.**, zero-angle identity,
  and the exact inverse-rotation rule;
- "Determinism of a frame" and "The command `draws`": `, angle: …` output
  and canonical turned image printing;
- "GPU systems" ("What a GPU block may contain", "Determinism", "Strict GPU
  systems"): trig is exact in all GPU systems and allowed in `strict gpu
  system`; only `Math.exp`, `Math.log` and non-square `**` remain banned in
  strict systems;
- "What things cost" / "What several cores cost" / "What a draw costs":
  quarter-turn weight (1), trig weight (8), rotated draw costs;
- "Grammar": note optional trailing named `angle:` on `Draw.rect` and
  `Draw.image`;
- "Not in 0.13": remove quarter turns, image/rect rotation and trig in strict
  GPU systems; list deferred non-goals (`pivot:`, rotated text, `asin`/`acos`/
  `atan`, `exp`/`log`/`**` in strict GPU).

## Acceptance criteria

1. Every program of `tests/run` and `examples` passes in release and debug
   modes, and every `.draws` file matches in text and JSON (`run_both_forms`),
   including `math_trig_exact`, `gpu_trig_exact`, `strict_trig`, the
   quarter-turn and rotation tests, and `examples/drift.12am`.
2. Every new diagnostic of this spec has a `tests/fail` program, and the
   sheet-index-before-`angle` panic test is in `tests/panic`.
3. 64-bit trig unit tests pass on release, debug, `-march=x86-64` (software
   `NO_FMA` path) and `-mfma` (hardware FMA path on `x86_64` hosts; native
   FMA vs. forced `NO_FMA` on `aarch64`) with bit-identical finite/infinite
   outputs (and `isnan` for `NaN` inputs), covering all 49 `atan2` specials,
   subnormals, Kahan's worst double and hard-to-round vectors.
4. `gpu_strict_trig` passes at full $2^{32}$ size on hardware GPU(s) and at
   software size on `llvmpipe` (0 GPU-vs-CPU bit diffs, max error $\le 0.53$
   ULP, 0 errors $\ge 2$ ULP, 0 non-monotonicities, 49/49 `atan2` specials).
5. `thread_programs` and `tsan_programs` give identical output and `draws`
   for split loops calling exact trig, turning images and drawing rotated
   images/rects; `midnight loops` gives no `one core` reason for any of them.
6. The reference renderer's unit tests pass (all 8 $D_4$ orientations on a
   non-square image, the scale-1.5 zero-angle counterexample, non-finite
   angles, huge angles, rect-image equality).
7. `window_drawn` passes across all four window scales (`1`, `1.25`, `1.5`,
   `2`) and all four `(MN_TEXT, MN_IMAGES)` bind-group permutations on
   `llvmpipe` in the build sandbox and on hardware GPU(s), and `window_shown`
   passes inside the isolated window compositor.
8. `gpu_programs` passes on `llvmpipe` and hardware GPU(s) with exact output
   (no tolerance) for `strict_trig`, `gpu_trig_exact` (where only trig and
   exact ops are used), and GPU-drawn rotated images/rects.
9. "What a draw costs" records rotated image and rotated rectangle frame
   times measured by `bench/draws.sh`.
10. `examples/drift.12am`, started by hand in release and debug, shows cars
    drifting around the course with quarter-turned track tiles and angled
    skid marks.
11. Every test suite, GPU mode, TSan mode, window mode and `nix flake check`
    pass.
12. The reference says 0.13 and `midnight --version` prints `midnight
    0.13.0`; `docs/trig.md` is present; `docs/json.md` stays `format` 2 with
    optional `"turn"` and `"angle"`; `skills/midnight/SKILL.md` is at most
    150 lines and passes `skill_is_short_and_works`; `tests/COVERAGE.md` maps
    every new construct, diagnostic and rule.
13. Pre-existing compatibility:
    - Every `.out`, `.err`, `.plan`, `.loops`, `.split`, `.stats`, `.frames`,
      `.draws`, `.queries`, `.session`, `.assets` and `.json` file from
      0.12.0 is unchanged (note `tests/json/*.json` normalize the version to
      `"VERSION"`, so no `.json` expected files change; `docs/json.md`'s
      example version line updates to `0.13.0`, and
      `src/bin/midnight-eval/grade.rs` if applicable) except:
      `tests/run/float_modes_agree.out` lines 1–2 (updated by 1 ULP to the
      exact 32-bit `sin`/`cos` values),
      `tests/fail/strict_math_{sin,cos,tan,atan2}.*` (removed),
      `tests/fail/strict_function_math.{12am,err}` (updated to `Math.exp`),
      `tests/fail/draw_image_form.{12am,err}` (updated for lines 10, 11 and
      22), `src/check/tests/gpu.rs`
      (`every_inexact_function_is_an_error_in_a_strict_system` and
      `a_function_is_checked_for_each_kind_of_system_that_calls_it`), and
      `src/check/tests/images.rs` (`draw_image_form_types_and_toolkit_hints`,
      lines 670 and 678).
    - For every valid program from 0.12.0 that uses neither `Math.sin`/
      `cos`/`tan`/`atan2` nor rotation, `midnight emit-c` and
      `midnight emit-wgsl` match 0.12.0 byte for byte (setting aside the
      version string); the Outcome records the count.
14. A debug build of every program with trig, quarter turns or rotation ends
    with no sanitizer report and no live buffer, headless and inside the
    window compositor.
15. No test, check or app opens a window on the desktop it is run from.

## Decisions

- **Correctly rounded ($\le 0.5$ ULP) 64-bit trig via MIT CORE-MATH in an
  optional C11 file.** Gives a one-sentence mathematical spec in the
  reference, guarantees identical bits across OSes, ISAs and FMA modes,
  preserves `examples/nbody.out` and `float_modes_agree.out` ordinary lines,
  and adds zero cost to programs that do not call trig.
- **Pure 32-bit integer (`u32`/`i32`) fixed-point trig for GPU systems and
  rotated draws.** Avoids WGSL's missing `f64`/`u64`, avoids all floating-point
  barriers and reassociation hazards, achieves $\le 0.53$ ULP across the
  entire finite `Float32` domain with 28 bytes of $2 / \pi$ and zero lookup
  tables, and runs the exact same algorithm on every GPU, CPU and reference
  renderer.
- **Exact pure-`u32` trig in all GPU systems (strict and non-strict).**
  WGSL provides no accuracy bound for `sin`/`cos` outside $[-\pi, \pi]$ and
  4096 ULP for `atan2`. Using the same barrier-free pure-`u32` helpers in
  every GPU system keeps one 32-bit trig definition everywhere and costs no
  `mn_z` binding.
- **`docs/trig.md` as a companion definition document.** Keeps `docs/language.md`
  concise for agent sessions while giving compiler, runtime and test authors
  an unambiguous bit-level specification.
- **`.turn_cw`, `.turn_ccw`, `.turn_180` on `Image`, flips-first canonical
  `to_s`/JSON.** Explicit direction names eliminate CW/CCW confusion; bit 18
  keeps `MnImage` at 8 bytes; `.width`/`.height` stay compile-time known;
  flips-first keeps all 0.12 outputs and JSON `format` 2 untouched.
- **Named trailing `angle:` on `Draw.image` and `Draw.rect`.** Keeps `(x, y)`
  as top left and rotates around the box center in radians clockwise, avoids
  adjacent untagged floats and doubled statement families, fits in 32-byte
  `MnDraw` (kinds 8 and 9), and echoes `angle` verbatim in `draws`.
- **Vertex-shader `sincos` + storage-buffer `mn_z` in `SHAPE_WGSL`.** Closes
  the uniform-inlining hazard on software drivers, computes trig once per
  rotated draw with zero fragment trig, and requires no new pixel-difference
  allowance.
- **Explicit zero/subnormal `angle` identity (`(bits & 0x7f800000u) == 0u`).**
  Prevents 32-bit pivot round-trip precision loss at fractional window scales
  and matches `sincos_f32`'s flush-to-zero rule so `angle: 0`, `angle: -0.0`
  and subnormals are pixel-identical to an upright draw across every GPU and
  CPU.
- **Defer `pivot:`, rotated `Draw.text`, `Math.asin`/`acos`/`atan`,
  `Math::TAU` and strict `exp`/`log`/`**`.** Keeps the spec cohesive and
  leaves clean room for each.

## Measured in planning

Measured in software (`clang` 21.1.8, `wgpu-native` 27.0.4.0, Mesa
`llvmpipe` 26.1.8, `-ffp-contract=off`):

- **Exhaustive 32-bit pure-`u32` trig sweep (all $2^{32}$ `Float32` bit
  patterns, zero warnings under `-Wall -Wextra -Werror`, zero UBSan/ASan
  reports):**
  - `u32_sinf`: max error **0.509740 ULP** (`0x768a0a0f`), 99.8243%
    bit-exact vs. correctly rounded `Float32`, **0** errors $\ge 2$ ULP,
    **0** non-monotonicities on $[0, \pi / 2)$.
  - `u32_cosf`: max error **0.509743 ULP** (`0x595109fc`), 99.8199%
    bit-exact, **0** errors $\ge 2$ ULP, **0** non-monotonicities on
    $[0, \pi / 2)$.
  - `u32_tanf`: max error **0.520107 ULP** (`0x63674097`), 99.7421%
    bit-exact, **0** errors $\ge 2$ ULP, **0** non-monotonicities on
    $[0, \pi / 2)$.
  - `u32_sincosf`: **0** bit differences against `(u32_sinf, u32_cosf)`
    across all $2^{32}$ inputs.
  - `u32_atan2f`: max error **0.522152 ULP** across 50,000,000 random normal
    pairs (99.7901% bit-exact, **0** errors $\ge 2$ ULP), **49/49** IEEE 754
    special combinations exact, **289/289** extreme and subnormal pairs
    exact, **0** parity or range violations.
  - Top-5 worst `binary32` cancellation floats (`0x6f79be45`, `0x50a3e87f`,
    `0x6ff9be45`, `0x5123e87f`, `0x437ce5f1`): **15/15** bit-exact for
    `sin`, `cos` and `tan`.
- **WGSL compute parity on `llvmpipe`:** **0** bit differences against C11
  across **68,157,573** evaluations (stride-256 $2^{24}$ sweeps of `sin`,
  `cos`, `tan` and `sincos`, 33 specials/cancellations each, 49 `atan2`
  specials and 1,048,576 random/extreme `atan2` pairs).
- **Offscreen render pipeline on `llvmpipe`:** binding `mn_z: array<u32, 2>`
  as `var<storage, read>` (`Vertex | Fragment`) alongside `u`, `texels` and
  `images` succeeded with 0 validation errors. Vertex-stage pure-`u32`
  `u32_sincosf` + flat `cs` + kinds 1, 7, 8, 9 + all 8 $D_4$ orientations on
  a 13 by 7 image + `angle == ±0.0` short-circuit (verified on the scale-1.5
  counterexample `x = 0x3eaaaaab, width = 100`) + non-finite angle guards
  matched the CPU reference renderer with **0 pixel differences** across all
  four window scales (`1.0`, `1.25`, `1.5`, `2.0`).
- **Software timings (full-path angles in $\pm[0.0625, 256]$):**
  - CPU single-thread (16-bit limb `mul32x32`): `sinf` 23.9 ns, `cosf` 23.5 ns,
    `sincos` 29.6 ns, `tanf` 44.8 ns, `atan2f` 40.2 ns.
  - `llvmpipe` compute (1,048,576 elements): `sin` 0.69 ms, `cos` 0.53 ms,
    `sincos` 0.66 ms, `tan` 1.33 ms, `atan2` 1.49 ms (2.1–4.9× native WGSL).
  - `llvmpipe` render (10,000 draws of 16 by 16 sprites/rects at 1920 by
    1080): upright sprites 6.94 ms → rotated 9.01 ms (+29.8%); upright rects
    4.94 ms → rotated 6.23 ms (+26.1%).
- **Pre-existing test compatibility:** 0 coordinate differences across all
  255 × 4 initial values in `examples/nbody.12am` under correctly-rounded
  64-bit trig; 0 differences on `tests/run/float_modes_agree.12am` ordinary
  lines (5–6) and `tan`/`atan2` GPU calls; 1 ULP improvement to exact
  correctly-rounded bits on the 2 GPU `sin`/`cos` calls in
  `tests/run/float_modes_agree.out` lines 1–2.

## Outcome

Implemented in Midnight **0.13.0**.

### Verification

- **64-bit ordinary trigonometry (`runtime/midnight_trig.c`, `docs/trig.md`):**
  `trig64_is_exact_across_modes` (`tests/runtime/trig64.c`) verifies bit-exact
  parity across release, debug (ASan/UBSan), software `NO_FMA` (`-march=x86-64`),
  and hardware FMA (`-mfma`) builds on all 49 `atan2` specials, subnormals,
  Kahan's worst-case double (`6381956970095103 * 2^797`), and hard-to-round
  vectors. `tests/run/math_trig_exact.12am` passes across single-thread and
  split-loop (`thread_programs` and `tsan_programs`) runs. `runtime/midnight_trig.c`
  is compiled and linked only when ordinary C code calls `Math.sin`, `Math.cos`,
  `Math.tan`, or `Math.atan2`.
- **32-bit pure-`u32` GPU trigonometry (`src/emit/gpu/trig.rs`, `docs/trig.md`):**
  `g32_trig_helpers_are_accurate` verifies 2,000,000 strided/random inputs plus
  all specials and cancellation vectors in `cargo test`. `gpu_strict_trig`
  (`tests/device/strict_trig.c`) passes on both software (`llvmpipe`: stride-256
  $2^{24}$ sweeps, 0 bit diffs, max `0.5201` ULP) and hardware GPU (full $2^{32}$
  exhaustive sweeps of `sin`, `cos`, and `tan` plus $2^{24}$ `atan2` pairs,
  49/49 specials, and 289 extreme pairs: 0 bit differences vs. CPU, max
  `0.5213` ULP, 0 errors $\ge 2$ ULP, 0 non-monotonicities). `tests/run/gpu_trig_exact.12am`
  and `tests/run/strict_trig.12am` pass with zero tolerance in `gpu_programs`
  (226 builds of 113 programs on both software and hardware devices).
- **Quarter turns and rotation (`runtime/midnight_window.c`, `tests/render/mod.rs`):**
  `image_turn`, `draw_angle`, `draw_image_angle_order`, `rotation_cores`,
  `json/rotation`, `session/rotation`, all new `tests/fail` diagnostic tests,
  and all 35 `tests/render/mod.rs` unit tests pass. `window_drawn` passes across
  all four window scales (`1`, `1.25`, `1.5`, `2`) and all four
  `(MN_TEXT, MN_IMAGES)` bind-group permutations (`rotate_rect_only`,
  `rotate_rect_text`, `rotate_image_only`, `rotate_all`, plus `examples/drift.12am`):
  192 runs of 24 programs, 264 captures, 0 pixel disagreements on both software
  and hardware GPUs. `window_shown` passes inside the isolated headless
  compositor (`tests/window/test.sh` and `nix run .#window-test`).
- **Threads, sanitizers, and flake:** `tsan_programs` (162 programs) and
  `tsan_pool_stress` pass with no report; `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --check`, `skill_is_short_and_works` (`skills/midnight/SKILL.md` is
  141 lines), `midnight-eval` unit and harness tests (99 tests), and
  `nix flake check` pass cleanly.
- **Measured draw costs (`bench/draws.sh`, `bench/draw_rotate.12am`):**
  Recorded in `docs/language.md` ("What a draw costs") across discrete GPU,
  integrated GPU, and software `llvmpipe` for 10,000 and 100,000 rotated
  16 by 16 rectangles and opaque images.
- **Criterion 13 (pre-0.13 compatibility):** Across all **549** valid 0.12.0
  programs that use neither `Math.sin`/`cos`/`tan`/`atan2` nor rotation
  (including **140** programs emitting WGSL shaders), `midnight emit-c` and
  `midnight emit-wgsl` match 0.12.0 byte for byte (0 differences, setting aside
  the version string). Only the expected files listed in Criterion 13 changed.
- **Example:** `examples/drift.12am` (with `.drive`, `.draws`, and `.out`)
  demonstrates quarter-turned track tiles, exact `Math.sin`/`cos`/`atan2` drift
  physics, rotated car sprites, and fading angled skid marks.

### Differences from the design

- Fixed a pre-existing WGSL binding offset in `src/emit/gpu/wgsl.rs` where a
  `strict gpu system` that emits draw records without any opaque float barrier
  (`!block.uses.opaque`) omitted `mn_z` without advancing the binding index for
  `records`; advancing the binding index aligns `records` with
  `records_binding(block)` in `runtime/midnight_gpu.c` while leaving all
  non-drawing strict WGSL output unchanged.
