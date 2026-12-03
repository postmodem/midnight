# 0020 — Paint and light

- **Status:** implemented
- **Depends on:** 0019

## Goal

In Midnight 0.18 a draw paints one flat color, a shape is a rectangle, a
circle, a round-ended line or a triangle, and every draw is laid over what
is under it. A 2D scene with any light in it hits five walls at once, all
of them visible in a tree swaying in the wind:

- **No variation inside a draw.** A sky is thirty stacked rectangles with
  visible bands, a branch is flat wood, and a soft shadow is five
  translucent rectangles with a hard rim.
- **Shapes built from pieces seam.** A tapered branch is two triangles and
  a disc. Under `Filter::Pixel` and `Filter::Smooth` each piece's edge is
  smoothed on its own, so the shared diagonal lets up to 25% of the sky
  show through as a light hairline.
- **No ellipse.** Leaves are rotated rectangles that read as confetti.
- **No light.** A sun's glow is eight stacked translucent circles that
  show as rings, because each one is laid over the last in bytes and
  rounded on its own.
- **Color math by hand.** Lighting a leaf takes
  `Color((c.r * lit).to_i.clamp(0, 255), …)` three times, once a channel.

After this spec the same tree is written as what it is (its components
and `sun_light`, a function of a point, are left out):

```ruby
SKY = Gradient.down(Color(70, 110, 180), Color(220, 220, 230))
SUN_GLOW = Gradient.out(Color(255, 236, 190, 150), Color(255, 236, 190, 0))
SHADE = Color(20, 40, 20, 110)

render system sky, layer: 0
  Draw.rect(0, 0, 480, 236, SKY)
  Draw.circle(380, 60, 12, Color(255, 250, 230))
end

# Light added to the sky: it falls off smoothly and never bands.
render system sun_glow, layer: 1, blend: Blend::Add
  Draw.circle(380, 60, 90, SUN_GLOW)
end

render system shadow, layer: 2
  Draw.ellipse(240, 240, 78, 9, Gradient.out(SHADE, SHADE.with_alpha(0)))
end

# One tapered line a branch, shaded round from its middle to its sides.
render system wood, layer: 3
  every Branch, Pose do |b, p|
    bark = Color(78 - b.depth * 4, 56 - b.depth * 2, 40)
    Draw.line(p.x0, p.y0, p.x1, p.y1, b.base_w, Gradient.out(bark.scale(1.25), bark.scale(0.7)), end_width: b.tip_w)
  end
end

render system leaves, layer: 4
  every Leaf do |leaf|
    lit = sun_light(leaf.x, leaf.y)
    Draw.ellipse(leaf.x, leaf.y, leaf.size, leaf.size * 0.42, leaf.tint.scale(lit), angle: leaf.angle, z: -lit)
  end
end
```

Five pieces fit together as one design:

1. **Gradients in the color slot.** A built-in plain value `Gradient`,
   made by `Gradient.down(top, bottom)`, `Gradient.right(left, right)` or
   `Gradient.out(center, edge)`, goes where a shape takes its `Color`. It
   has two stops, is laid on the shape's own box and turns with it, and is
   interpolated in sRGB bytes, premultiplied, by an exact integer formula.
   An opaque gradient gives the same bytes on every device that keeps the
   strict rules, as every device the tests run on does.
2. **A tapered line and an ellipse.** `Draw.line(…, end_width: w)` draws
   the hull of a disc at each end, one shape with one coverage test, so a
   branch has no seam. `Draw.ellipse(x, y, rx, ry, color)` is centered and
   takes `angle:` and `z:`. Both have exact `Filter::Crisp` tests.
3. **Light.** A render-system clause `, blend: Blend::Add` makes every draw
   of the system add light. Light adds up in linear light, in a half-float
   target of its own, and is laid onto the frame at the end of the
   system's layer by an exact table and rule in a new definition file,
   [`docs/srgb.md`](../docs/srgb.md). The frame differs from the reference
   by at most one byte per light draw.
4. **Three color helpers.** `c.scale(f)`, `Color.lerp(a, b, t)` and
   `c.with_alpha(a)`, on bytes, rounded and clamped, never failing, so they
   stand in GPU blocks as they are. The reference states the tie rule of
   `x.round`.
5. **Dither when a color is stored to 8 bits.** An exact 8×8 ordered
   dither, part of storing a gradient's paint and the light step's result
   to bytes, removes the bands of an 8-bit frame without making any pixel
   depend on the device.

A draw record stays 32 bytes. The two statements whose numbers do not fit
in one, a tapered line with a gradient and a triangle with a gradient, take
a second record. A program that uses none of this spec keeps its generated
C and WGSL, its `draws` answers and its frames byte for byte, and the size
of every record it writes.

### How this serves the principles

- **Agents write, people review.** A gradient is a named value in the slot
  every 2D API puts paint in (`SKY = Gradient.down(…)`), so a reviewer reads
  what the sky is rather than four coordinates. Light is declared in the
  render system's header, where `layer:`, `camera:` and `filter:` already
  live and reset for every system, so "this whole system is light" is read
  in one place and never leaks into the next system. One statement draws one
  branch. `c.scale(lit)` says that alpha is kept.
- **The domain is in the language.** The compiler knows that a draw's paint
  is a `Gradient` and which systems add light, so it reserves records,
  builds the light pipeline and writes the table only for programs that
  need them, and it refuses `z:` in a system whose draws all land at the
  end of their layer.
- **Fast by construction.** Records stay 32 bytes for every draw but two
  statement forms, whose 64 bytes are known at compile time. The light
  step, its table, its target and its shader exist only in programs with
  a `blend: Blend::Add` system. Lines, ellipses, rotated rectangles and
  triangles are tested over a quadrilateral around them instead of their
  upright bounding box, so a long diagonal branch tests about as many
  pixels as it covers.
- **Observable and repeatable.** A gradient's bytes are an exact formula
  of the pixel's position (32-bit steps under the strict rules, a 16-bit
  quantized parameter, integer interpolation and an integer dither), so an
  opaque gradient is `±0` on every device that keeps the strict rules, as
  every device the tests run on does, and enters the frames whose
  checksums are tested. `draws` prints gradients, tapered lines, ellipses
  and light as written. Light is the one new bounded part: its sums are in
  half floats, whose rounding varies by device, and the reference states
  the bound and the CPU reference renderer checks it.
- **Errors teach.** The names other toolkits use (`Color.mix`,
  `c.lighten`, `c * f`, `Draw.polygon`, `Draw.glow`, `Gradient.linear`,
  `blendMode`-style clauses, `taper:`) each produce a one-line error naming
  the form to write.
- **Grown by building things in it.** Every piece answers a gap that a tree
  written in 0.18 showed, and the tree, rewritten, is this spec's
  acceptance example.

Six tensions are weighed and answered:

- **The documentation grows.** The reference gains about 200 lines, paid
  for in every session. The decode table goes in `docs/srgb.md`, which no
  agent reads to write a program, and `skills/midnight/SKILL.md` stays
  within 150 lines by condensing its bullets on pictures and header
  clauses.
- **`end_width:` is a geometric number given by name**, where until now
  only options (`angle:`, `z:`) were. The name says which end it belongs
  to, and the line without it is exactly today's line.
- **Light is bounded, not exact.** Half-float sums round differently on
  different devices. The bound is stated per light draw, the reference
  renderer checks it, light never reaches what a program computes, and the
  bound is an allowance a later spec can tighten to `±0`.
- **Light is not laid where it is drawn.** A light system's draws add onto
  the frame after every other draw of its layer, not at their place in
  source order. The header says it, `z:` in such a system is an error that
  says it, and the reference says it; a light that must sit under
  something gets a `layer:` of its own.
- **Light draws pay for exact coverage.** So that only the half-float sums
  vary between devices, a light draw computes its coverage under the
  strict rules, with correctly rounded `/` and `sqrt` done in integers,
  which is slower than the plain arithmetic of a shape laid over. The
  reference states the cost, measured in the benchmarks; shapes laid over
  keep their plain arithmetic.
- **Two built-in names are reserved**, `Gradient` and `Blend`. No program
  in the repository declares either.

## Scope

- Built-in plain value `Gradient` with constructors `Gradient.down(top,
  bottom)`, `Gradient.right(left, right)` and `Gradient.out(center, edge)`,
  `==`, `!=` and `to_s`; accepted wherever `Draw.rect`, `Draw.circle`,
  `Draw.ellipse`, `Draw.line` and `Draw.triangle` take their color, in
  render systems, GPU render systems (plain and strict) and loops on
  several cores; a constant expression when its colors are.
- The exact paint of a gradient: its box and direction on every shape, the
  parameter `t` in 32-bit steps under the strict rules, a 16-bit quantized
  `t`, premultiplied integer interpolation with a stated rounding.
- Storing a color to 8 bits with an exact 8×8 ordered dither, for the paint
  of a gradient and for the light step's result.
- `Draw.line(x1, y1, x2, y2, width, color, end_width: w)`, a tapered line
  drawn as one shape, and `Draw.ellipse(x, y, rx, ry, color)` with
  `angle:` and `z:`; exact `Filter::Crisp` tests and `Filter::Pixel` /
  `Filter::Smooth` coverage for both.
- Built-in enum `Blend` (`Over`, `Add`) and the render-system clause
  `, blend: EXPR` (a constant expression); the light step: a half-float
  light target per lit layer, light draws added in linear light, the
  composite `enc(dec(d) + L)` at the end of the layer; `docs/srgb.md`, the
  definition of the decode table and the encode rule, read by the runtime
  and the reference renderer.
- Color helpers `c.scale(f)`, `Color.lerp(a, b, t)` and `c.with_alpha(a)`,
  and the tie rule of `x.round` and `x.round(digits)` stated in "Numbers".
- Draw records: paint bits in the kind word, the second stop in a free
  number, a continuation record for a tapered line with a gradient and a
  triangle with a gradient, and every reader of records (sorting, pieces,
  chunking, `draws`, GPU blocks) keeping a continuation with its head.
- The renderer: coverage × paint in the 2D shader, oriented conservative
  quads with a 1.5-pixel margin, a separate light module, and
  `Capabilities.gradients` / `Capabilities.light` with `-DMN_GRADIENTS` /
  `-DMN_LIGHT` and the files the driver writes for them.
- `draws` text and JSON for gradients, ellipses, `end_width:` and `blend:`
  (`format` stays 3), the reference renderer (`tests/render/mod.rs`),
  `tests/json_lines/mod.rs`, `compare_draws`, the evals' harness parsers.
- Diagnostics for every new error and known-name errors for the names
  other toolkits use.
- `examples/tree.12am` with `.drive`, `.draws` and `.out`; `bench/draws.sh`
  cases; `docs/language.md` (Midnight 0.19), `docs/srgb.md`,
  `docs/json.md`, `docs/testing.md`, `README.md`, `AGENTS.md`,
  `skills/midnight/SKILL.md` (at most 150 lines), `tests/COVERAGE.md`,
  `Cargo.toml` (`0.19.0`).

## Non-goals

- Bloom, blur or glow as a pass over pixels. A glow is a `Gradient.out`
  shape in a `blend: Blend::Add` system.
- Other blend modes (`Blend::Multiply`, screen, subtract), light maps,
  shadows cast by shapes, and lights that are things (a `Light` type,
  occluders, normal maps).
- A linear frame: "over" stays the byte formula of the reference's
  "Color", and only light is added in linear light.
- Gradients with more than two stops, gradients placed in absolute
  coordinates or across several shapes, conic gradients, interpolation in
  other color spaces, and gradients on `Draw.text` or `Draw.image`.
- Polygons of more than three corners, quads, curves, paths, arcs and
  rounded rectangles.
- Removing the seam where two separate shapes share an edge under
  `Filter::Pixel` and `Filter::Smooth` (shared-edge flags, or a group drawn
  to a target of its own and laid down once).
- `Draw.text` and `Draw.image` in a `blend: Blend::Add` system, and a
  `blend:` clause whose value is computed while the program runs.
- A switch to turn dithering off, and dithering of solid colors, images,
  text or smoothed edges.
- A float color type and color spaces other than sRGB bytes.
- Evals. This spec asks no question an eval can answer; no eval runs, and
  the evals' harness and its self-test stay green as a regression check.

## Design

### Foundational vs. deferrable choices

**Foundational** (these fix user-facing forms, meanings and contracts that
later specs build on):

1. **A gradient is a value in the color slot.** `Gradient` is a plain
   built-in value, made only by `Gradient.down`, `Gradient.right` and
   `Gradient.out`, each with two colors, accepted by every shape statement
   in place of its `Color` and by nothing else. Its fields are not readable
   by name, so its representation can grow.
2. **A gradient lies on the shape's own box and turns with it.** Each shape
   defines its box and its directions (below); `out` on a rectangle is
   elliptical, by the rule of an ellipse in that box; on a line, `right`
   runs from the first end to the second and `down` and `out` run across.
3. **Gradients interpolate premultiplied sRGB bytes, exactly.** `t` is
   computed in 32-bit steps under the strict rules, quantized to 16 bits,
   and the bytes come from an integer formula with stated rounding. An
   opaque gradient is `±0` on every device that keeps the strict rules;
   equal stops paint exactly their color.
4. **A draw record is 32 bytes; two statement forms take 64.** A tapered
   line with a gradient and a triangle with a gradient write a second,
   continuation record. Which statements take two is known at compile
   time. The reference's costs say so.
5. **`Draw.line(…, end_width: w)` and `Draw.ellipse(x, y, rx, ry, color)`.**
   The tapered line is the hull of two discs, one shape; without
   `end_width:` it is today's line exactly. The ellipse is centered, takes
   `angle:` (clockwise, around its center) and `z:`. Their `Filter::Crisp`
   tests are exact formulas in the reference.
6. **Light is a render system's blend.** `, blend: Blend::Add` on a render
   system, a constant of the built-in enum `Blend` (`Over` the default,
   `Add`), makes every draw of the system a light draw. Light adds in linear
   light, without clamping, and is laid onto the frame at the end of the
   system's layer as `enc(dec(d) + L)`, by the decode table and encode
   rule of `docs/srgb.md`. No `*Srgb` texture format is used anywhere.
7. **The light bound.** A pixel may differ from the reference by at most
   `±1` per light draw covering it, on each of R, G and B, since the last
   opaque draw over it; the light step adds nothing to a pixel no light
   draw covers. A light draw's coverage is computed under the strict rules,
   so only the half-float sums vary between devices. The bound is stated
   as an allowance.
8. **Color helpers.** `c.scale(f)`, `Color.lerp(a, b, t)` and
   `c.with_alpha(a)` are the names, on bytes, rounded halves away from zero
   and clamped, never failing. `x.round` rounds halves away from zero.
9. **Reserved names.** `Gradient` and `Blend` are built in. `Light`,
   `Occluder` and a `light:` clause stay free.

**Deferrable** (each can come later without changing a program written to
this spec):

- Bloom and blur over the light target; `Blend::Multiply` and light maps;
  shadows.
- Gradients with more stops, conic gradients, other interpolation spaces,
  absolute placement, gradients on text and images: new constructors or
  options of `Gradient`, with the same color slot.
- Text and images in light systems; a `blend:` clause computed at run time.
- Polygons, quads and curves; seam-free joins between separate shapes.
- Exact light (`±0`) by integer accumulation.
- Bounding the light step's work to the lit rectangle, or tiling it.
- The dither: its matrix, its thresholds, and which stores use it. It is
  part of storing a color to 8 bits and has no switch; a different
  pattern, or dither in more places, changes frames and no program.
- The `Filter::Pixel` / `Filter::Smooth` coverage formulas of the new
  shapes laid over, the shape of the oriented quads and their margin: the
  reference renderer mirrors them, and they change no `Filter::Crisp`
  pixel and no opaque interior pixel.

### What this must not preclude

1. **Per-pixel paint written in Midnight.** The 2D shader computes coverage
   and paint apart and composes them in one place. The paint step receives
   `t`, the shape-local coordinates `(U, V)` and the pixel, so a later paint
   function replaces it and reads the same paint words. The color slot is
   the paint slot: a later paint value takes the place `Color` and
   `Gradient` take, and `draws` prints its name and arguments.
2. **A linear half-float frame.** Light is defined in linear units with 1.0
   as full white and is never clamped before it is encoded; every sRGB
   conversion is by Midnight's table and rule, in shaders; dither is part of
   storing to 8 bits, so a linear frame dithers once, at its final encode.
   The light target is `rgba16float`, the format a linear frame would have,
   and the frame that leaves the renderer is always bytes, so `capture`,
   readback and the window's 1:1 blit stay as they are.
3. **`Blend::Multiply` and light maps.** `Blend` is an enum whose new
   variants are new modes, and the composite is a step with a mode, placed
   by layer.
4. **Bloom.** Each lit layer has a light target holding only its light,
   which is what a blur chain starts from; the composite is where a blurred
   level would be added.
5. **Gradients with more stops.** The quantized `t` is 16 bits; a ramp
   table sampled by `t` is exact in the same way. `Gradient`'s fields are
   hidden, so its layout can change; the paint word room is in the kind
   word's free bits.
6. **Polygons through a side array.** Continuation records already let a
   statement own more than one record; a list of corners can live beside the
   frame's records as text's bytes do.
7. **3D.** The names `Light` and `Occluder` and a `light:` clause are not
   taken. The bound is written per draw since the last opaque draw, on each
   of R, G, B, a form a 3D pass's bound can share.
8. **Exact light.** Stated as an allowance, the bound can tighten to `±0`
   (for example by integer atomics in the light target) without breaking a
   program or a test.
9. **Seam-free joins.** The kind word's bits 10 to 31 stay zero, room
   for per-edge flags. A group drawn to a target of its own and laid
   down once is a second kind of composite placed in the span order,
   as the light composite is placed at the end of its layer; a layer
   may hold both, the group's composite where the group ends and the
   light's at the layer's end.

---

### Built-in names

Two names join the built-in names a program cannot declare:

| Name | Kind | Gives a program a window? | Injected when |
| --- | --- | --- | --- |
| `Gradient` | Built-in plain value | No (as `Color`, `Camera2D`) | the source names `Gradient` |
| `Blend` | Built-in `enum` | No (as `Filter`) | the source names `Blend` |

Neither is injected into a program that does not name it, so the generated
C of every existing program is unchanged. `Blend::Over` and `Blend::Add`
are constant expressions; so is `Gradient.down(a, b)` (and `right`, `out`)
when `a` and `b` are.

```ruby
enum Blend
  Over
  Add
end
```

All-zero bytes are `Blend::Over`. `Gradient` is as if declared

```ruby
struct Gradient
  from: Color
  to: Color
  way: UInt8
end
```

with three fields the source cannot name (as `Window.open?` reads a field
the source cannot name): the first color, the second, and the direction
(`0` down, `1` right, `2` out). All-zero bytes are
`Gradient.down(Color(0, 0, 0, 0), Color(0, 0, 0, 0))`, a valid value that
paints nothing. No other direction can be made.

---

### Color helpers and `round`

| Expression | Type | Meaning |
| --- | --- | --- |
| `c.scale(f)` | `Color` | `r`, `g` and `b` each multiplied by `f` (`Float`), rounded and limited to 0..255; `a` kept. |
| `Color.lerp(a, b, t)` | `Color` | Each of `r`, `g`, `b` and `a` is `Math.lerp` of the two colors' bytes (as `Float`s) by `t` (`Float`), rounded and limited to 0..255. |
| `c.with_alpha(a)` | `Color` | `c` with its `a` set to `a` (`Int`) limited to 0..255. |

- **Rounding:** "rounded" is `x.round`: to the nearest whole number, halves
  away from zero. "Limited" is a clamp to 0..255. A product or an
  interpolation that is NaN gives 0. So `Color(10, 20, 30, 40).scale(0.5)`
  is `Color(5, 10, 15, 40)`, `Color(255, 0, 0).scale(2.0)` is
  `Color(255, 0, 0, 255)`, and `Color.lerp(Color(0, 0, 0), Color(255, 255,
  255), 0.5)` is `Color(128, 128, 128, 255)` (127.5 rounds up).
- `t` is not limited before `Math.lerp`: `Color.lerp(a, b, 1.5)`
  extrapolates, then each byte is limited.
- Arithmetic follows the code it stands in: 64-bit in ordinary code and
  constants, 32-bit in a GPU block, under the strict rules in a strict GPU
  system. None of the three can fail, so in a GPU block they are stores
  that never make the block wait, unlike `Color(…)` built from numbers the
  compiler cannot bound.
- All three are constant expressions when their arguments are, work in
  split loops on several cores, header clauses, render systems and GPU
  blocks, and give `midnight loops` no reason to keep a loop on one core.
- `c.with_alpha` takes an `Int`. A `Float` is a type error whose label says
  alpha is a byte: ``write `c.with_alpha(128)`: alpha is a byte from 0 to
  255``.
- Lightening and darkening are written with these: `c.scale(0.7)` darkens
  and keeps alpha; `Color.lerp(c, Color(255, 255, 255, c.a), 0.3)` lightens
  and keeps alpha.

**`x.round` in "Numbers".** The reference states what the compiler and the
runtime already do (`mn_float_round` is C's `round`; GPU code uses
`g32_round_half`): `x.round` gives the nearest whole number, halves away
from zero, so `2.5.round` is 3, `-2.5.round` is -3 and `0.5.round` is 1;
`x.round(digits)` rounds the value scaled by `10 ** digits` the same way.

---

### `Gradient`

#### Values

```ruby
SKY = Gradient.down(Color(70, 110, 180), Color(220, 220, 230))
GLOW = Gradient.out(Color(255, 236, 190, 150), Color(255, 236, 190, 0))
FADE = Gradient.right(Color(0, 0, 0, 200), Color(0, 0, 0, 0))
```

| Constructor | First color | Second color |
| --- | --- | --- |
| `Gradient.down(top, bottom)` | at the top of the shape's box | at the bottom |
| `Gradient.right(left, right)` | at the left of the box | at the right |
| `Gradient.out(center, edge)` | at the center of the box | at its edge |

- A `Gradient` is a plain value: it may be a constant, a local, a field of
  a struct, component, resource or event, a list element, a parameter or a
  result, and in a GPU block it follows the rules of `Color` (built, held in
  locals, read from a component, a constant or a resource field). Its
  constructors cannot fail.
- `==` and `!=` compare both colors and the direction. `to_s` writes the
  constructor with each color as `to_s` writes a `Color`:
  `Gradient.down(Color(r: 70, g: 110, b: 180, a: 255), Color(r: 220, g: 220, b: 230, a: 255))`.
- `Gradient(…)` is an error naming the three constructors, and reading a
  field of a gradient is an error (see [Diagnostics](#diagnostics)).
- A `Gradient` stands only as the color of `Draw.rect`, `Draw.circle`,
  `Draw.ellipse`, `Draw.line` and `Draw.triangle`. `Draw.text`,
  `Draw.image`, `Window.background` and `View.letterbox` take a `Color`.

#### The box and the directions of each shape

The paint of a gradient at a pixel is a function of `t`, a number from 0
(the first color) to 1 (the second). `t` is computed from the pixel
center's point `(px, py)` in the draw's own coordinates (view or world
space), the same point the shape's coverage test uses. The gradient turns
with the shape's `angle:` and, like every draw, moves with the render
system's camera.

For a rectangle, a rotated rectangle, a circle, an ellipse and a triangle,
the shape defines a box by a center, half sizes `hx`, `hy` and the pixel's
offsets `(lx, ly)` from the center along the box's own axes:

| Shape | `hx`, `hy` | `lx`, `ly` |
| --- | --- | --- |
| `Draw.rect` without `angle:`, or with `angle:` zero or subnormal | `width * 0.5`, `height * 0.5` | `px - (x + hx)`, `py - (y + hy)` |
| `Draw.rect` with a non-zero finite `angle:` | `width * 0.5`, `height * 0.5` | `(dx * c) + (dy * s)` and `(dy * c) - (dx * s)` of the rotated rectangle's test (its offsets from the pivot) |
| `Draw.circle` | `radius`, `radius` | `px - x`, `py - y` |
| `Draw.ellipse`, `angle:` absent, zero or subnormal | `rx`, `ry` | `px - x`, `py - y` |
| `Draw.ellipse` with a non-zero finite `angle:` | `rx`, `ry` | `ex`, `ey` of the ellipse's test (below) |
| `Draw.triangle` | `(xmax - xmin) * 0.5`, `(ymax - ymin) * 0.5` | `px - (xmin + hx)`, `py - (ymin + hy)` |

where `xmin`, `xmax`, `ymin`, `ymax` are the least and greatest of the
triangle's three `x`s and three `y`s: a triangle's box is its upright
bounding box. Then, with `ix = 1 / hx` and `iy = 1 / hy` computed once for
the draw,

```
U = lx * ix
V = ly * iy
down:   t = (V + 1) * 0.5
right:  t = (U + 1) * 0.5
out:    t = sqrt((U * U) + (V * V))
```

So `down` and `right` run edge to edge of the box, and `out` runs from the
center to the ellipse that touches the middle of each side: on an ellipse
or a circle that is its rim, on a rectangle the inscribed ellipse, and a
rectangle's corners take the second color.

For a line, with or without `end_width:`, the box is the line's own: the
line as if drawn pointing right from its first end. `right` runs along the
line from the first end to the second, `down` across it from its left side
to its right (top to bottom when it points right), and `out` from its
center line to both sides, which shades a branch round:

```
dx = x2 - x1          qx = px - x1
dy = y2 - y1          qy = py - y1
l  = (dx * dx) + (dy * dy)
h1 = width * 0.5
h2 = end_width * 0.5          (h1 for a line without end_width:)
il = 1 / l                    once for the draw
iL = 1 / sqrt(l)              once for the draw
a  = lim(((qx * dx) + (qy * dy)) * il)
r  = h1 + (a * (h2 - h1))
right:  t = a
down:   e = ((qy * dx) - (qx * dy)) * iL
        t = ((e / r) + 1) * 0.5
out:    fx = qx - (a * dx)
        fy = qy - (a * dy)
        t = sqrt((fx * fx) + (fy * fy)) / r
```

`a` is the position along the line, limited to 0..1, so a round end takes
the color of its end; `r` is the half width at that position; `e` is the
signed distance from the line through the two ends. A line whose `l` is
zero (its two ends are the same point, or so near that their squared
distance counts as zero) takes the circle's rule, around `(x1, y1)` with the
radius `max(h1, h2)`.

**Every step above** is one 32-bit operation under the rules of strict GPU
systems ("Strict GPU systems" in the reference): an operand or a result
below 2 ** -126 in magnitude counts as zero; `+`, `-` and `*` are each
rounded to nearest on their own, never fused or rearranged; `/` and `sqrt`
are correctly rounded. `lim(v)` is `v` limited to 0..1, and 0 for a NaN,
tested on its bits. So a box whose half size counts as zero (a rectangle
of subnormal width, say) gives a `t` that is NaN or infinite, and paints
the first or the second color.
`(px, py)` is computed exactly as the `Filter::Crisp` coverage test
computes it, under every filter.

#### The exact paint

From `t` and the two colors `c0 = (r0, g0, b0, a0)` (first) and
`c1 = (r1, g1, b1, a1)` (second), all whole numbers:

1. **Quantize.** `tq = floor(lim(t) * 65536)`, a whole number from 0 to
   65536. (The product by a power of two and the floor are exact.)
2. **Interpolate premultiplied.** In unsigned 32-bit integers, which no
   step overflows:

   ```
   A  = a0 * (65536 - tq) + a1 * tq                     (at most 255 * 65536)
   Pr = (r0 * a0) * (65536 - tq) + (r1 * a1) * tq       (at most 65025 * 65536)
   ```

   and `Pg`, `Pb` likewise. `A` is the alpha with 16 fraction bits; `Pr / A`
   is the straight red.
3. **Unpremultiply to 16 fraction bits.** When `A` is 0, every channel is
   0. Otherwise, for each of `P = Pr, Pg, Pb`:

   ```
   q0 = P / A          s0 = P % A
   q1 = (s0 * 256) / A s1 = (s0 * 256) % A
   q2 = (s1 * 256) / A
   V  = q0 * 65536 + q1 * 256 + q2                     (floor(P * 65536 / A))
   ```

4. **Store to 8 bits** with the pixel's threshold `T` (next section):

   ```
   red = (V + T) >> 16          alpha = (A + T) >> 16
   ```

   and green and blue likewise. Every result is a byte, 0 to 255.

The four bytes are the gradient's color at that pixel, and the draw lays
that color down by the rules of "Color", exactly as a draw of that solid
color would: with an `a` of 255 it replaces the pixel, from 1 to 254 it is
laid over, with 0 nothing changes; under `Filter::Pixel` and
`Filter::Smooth` its alpha is multiplied by the coverage.

What follows:

- **Opaque gradients are exact.** With `a0 = a1 = 255`, `V` is
  `r0 * (65536 - tq) + r1 * tq` and the alpha byte is 255: every covered
  pixel is `±0` on every device that keeps the strict rules, and resets
  the pixel's tolerance as an opaque draw does.
- **Equal stops paint their color.** With `c0 = c1` and `a0` above 0, `V`
  is exactly `r0 * 65536` and every byte is `c0`'s whatever `T` is.
- **Fading to clear keeps its color.** `Gradient.out(c, c.with_alpha(0))`
  and `Gradient.out(c, Color(0, 0, 0, 0))` paint the same bytes: a clear
  stop contributes no color, only less alpha.
- **The ends are reached.** At `tq = 0` and `tq = 65536` the bytes are the
  stop's own (a stop whose `a` is 0 gives 0 in every byte, which paints
  nothing, as the stop would).

---

### Storing a color to 8 bits

A pixel at column `i` and row `j` of the frame (counted in physical pixels
from 0 at the frame's top left, letterbox bars included) has the threshold

```
x = i & 7
y = j & 7
u = x ^ y
M = ((u & 1) << 5) | ((y & 1) << 4) | ((u & 2) << 2) | ((y & 2) << 1) | ((u & 4) >> 1) | ((y & 4) >> 2)
T = M * 1024 + 512
```

`M` is the 8×8 Bayer matrix, each of 0 to 63 once in every 8×8 block (its
first row is 0 32 8 40 2 34 10 42), and `T` runs from 512 to 65,024 in
steps of 1,024, with a mean of 32,768: on average it rounds to nearest.

Storing to 8 bits happens in exactly two places, and both use `T`:

1. the paint of a gradient, step 4 above, on all four bytes;
2. the light step's encode (below), on red, green and blue.

Nothing else is dithered: a solid color, an image's texels and tint, text,
a smoothed edge's coverage and the device's own blending are as before.
Because `T` depends only on `(i, j)`, a dithered byte is as exact as an
undithered one.

---

### Tapered lines and ellipses

#### Statements

| Statement | Draws |
| --- | --- |
| `Draw.line(x1, y1, x2, y2, width, color)` | As in 0.18: the line from `x1`, `y1` to `x2`, `y2`, `width` thick, with round ends. |
| `Draw.line(x1, y1, x2, y2, width, color, end_width: w)` | The tapered line: a disc of diameter `width` around the first end, a disc of diameter `w` around the second, and everything between the lines that touch both: one shape. |
| `Draw.ellipse(x, y, rx, ry, color)` | The ellipse centered at `x`, `y`, `rx` across and `ry` down from its center; takes `angle:` and `z:`. |

- `end_width:` is a named option of `Draw.line` only, after the positional
  arguments, in any order with `z:`, at most once; arguments evaluate in
  written order. It is a `Float` (`Int` converts), kept as a 32-bit
  `Float` like every number of a draw.
- A tapered line draws nothing when `width` or `end_width` is below zero,
  when both are zero, or when a number is NaN. An end whose width is 0
  ends in a point. The reference's "Nothing" list names this rule.
- A tapered line is a shape of its own, tested by its own formula, even
  when `end_width` equals `width`; the line without `end_width:` keeps
  0.18's test, bit for bit.
- `Draw.ellipse` takes `angle:` (radians, clockwise on screen, around its
  center `(x, y)`) and `z:`, in either order. It draws nothing when `rx` or
  `ry` is not greater than zero, when a number is NaN, or when `angle` is
  NaN, `Infinity` or `-Infinity`. An `angle:` of zero or a subnormal
  `angle:` draws exactly what the ellipse without `angle:` draws.
- Both are allowed wherever the other shapes are: render systems,
  render-only helper `def`s, split loops on several cores, and GPU render
  systems, plain and strict. Both take a `Color` or a `Gradient`.
- `Draw.ellipse` with `rx` equal to `ry` is an ellipse, tested by the
  ellipse's formula; it may differ from `Draw.circle` at a pixel whose
  center lies within a rounding step of the rim.

#### Which pixels they cover under `Filter::Crisp`

Written in the reference's style ("The tests, exactly"): every step is one
32-bit `Float` operation, rounded on its own, on the numbers as the draw
keeps them; `(px, py)` is the pixel center; the parentheses give the order.
No center exactly on the boundary is inside: the comparisons are strict.

- **Tapered line.** With `r1 = width * 0.5`, `r2 = end_width * 0.5`,
  `dx = x2 - x1`, `dy = y2 - y1`, `qx = px - x1`, `qy = py - y1`,
  `ex = px - x2`, `ey = py - y2` and `w = r2 - r1`:

  ```
  A = ((dx * dx) + (dy * dy)) - (w * w)
  B = ((qx * dx) + (qy * dy)) + (r1 * w)
  C = ((qx * qx) + (qy * qy)) - (r1 * r1)
  ```

  The center is inside when `(qx * qx) + (qy * qy) < r1 * r1` (the first
  disc), or `(ex * ex) + (ey * ey) < r2 * r2` (the second), or `A > 0`,
  `B > 0`, `B < A` and `A * C < B * B` (between them). The shape is the
  union of the discs around the points of the line, each point's radius
  going evenly from `r1` to `r2`; `B / A` is where along the line the disc
  nearest to the center lies. When one disc holds the other (`A` is not
  above zero), the two disc tests alone decide, and a line whose ends are
  the same point is the larger disc.
- **Ellipse.** With `dx = px - x` and `dy = py - y`: when there is no
  `angle:`, or `angle` is zero or subnormal (`(bits & 0x7f800000) == 0`),
  `ex = dx` and `ey = dy`; otherwise, with `(s, c) = sincos_f32(angle)`
  ([`docs/trig.md`](../docs/trig.md)),

  ```
  ex = (dx * c) + (dy * s)
  ey = (dy * c) - (dx * s)
  ```

  Then with `a = ex * ry`, `b = ey * rx` and `k = rx * ry`, the center is
  inside when `(a * a) + (b * b) < k * k`.

The reference's existing allowance applies to both unchanged: a device may
differ only at a pixel where the two sides of one of the tests are equal or
one 32-bit step apart, and for a shape with a number that is infinite,
subnormal, or whose test overflows (the products of degree four overflow
for coordinates beyond about 10^9, as the line's do).

#### Coverage under `Filter::Pixel` and `Filter::Smooth`

Coverage is computed in pixel space from the pixel center `p`, with the
helpers of 0019 (`fwd`, `s_px`, the local pixel scales `sx`, `sy` along a
rotated shape's axes), in plain 32-bit arithmetic for shapes laid over, and
mirrored by the reference renderer; the existing `±2` per draw covers the
difference. A light draw computes the same formulas under the strict rules
(see "The light step"). `Filter::Pixel` and `Filter::Smooth` give shapes
the same coverage; they differ only for text and images.

- **Tapered line.** With `a = fwd(x1, y1)`, `b = fwd(x2, y2)`,
  `r1 = (width * 0.5) * s_px`, `r2 = (end_width * 0.5) * s_px`,
  `v = b - a` and `h = length(v)`:

  ```
  if h <= abs(r1 - r2):                         # one disc holds the other
    g = min(length(p - a) - r1, length(p - b) - r2)
    r = max(r1, r2)
  else:
    u  = v / h
    n  = (-u.y, u.x)
    lx = abs(dot(p - a, n))
    ly = dot(p - a, u)
    m  = (r1 - r2) / h
    k  = sqrt(1 - m * m)
    e  = ly * k - lx * m
    if e < 0:          g = length((lx, ly)) - r1
    else if e > k * h: g = length((lx, ly - h)) - r2
    else:              g = (lx * k + ly * m) - r1
    r = r1 + clamp(ly / h, 0, 1) * (r2 - r1)
  cov = clamp(min(g + 0.5, 0) - max(g - 0.5, -2 * r), 0, 1)
  ```

  `g` is the signed distance in pixels from the shape's edge (the exact
  distance to the hull of two discs), `r` the half width there. The last
  line is the box filter across a band, as the line of 0019 has it: a
  twig thinner than a pixel fades in proportion to its width.
- **Ellipse.** With `(dx, dy)` the draw-space offset of `c` from `(x, y)`,
  inverse-rotated by the ellipse's `angle` when it is finite and neither
  zero nor subnormal,
  `lx = dx * sx`, `ly = dy * sy`, `ax = rx * sx` and `ay = ry * sy` (the
  semi-axes in pixels):

  ```
  U = lx / ax
  V = ly / ay
  f = U * U + V * V - 1
  G = 2 * sqrt((U / ax) * (U / ax) + (V / ay) * (V / ay))
  g = max(f / max(G, 1.1754944e-38), max(abs(lx) - ax, abs(ly) - ay))
  cov = clamp(0.5 - g, 0, 1) * min(1, 2 * min(ax, ay))
  ```

  `g` is the implicit function over its gradient, the signed distance to
  the rim to first order, and never less than the signed distance to the
  ellipse's own box, which holds the ellipse: coverage is zero more than
  half a pixel outside the box. The last factor makes an ellipse thinner
  than a pixel fade as the circle of 0019 does.

#### Seams

A tapered line is one shape: its coverage at a pixel comes from one test,
so a branch has no seam where 0.18's two triangles had one. Two separate
shapes that share an edge still composite one over the other under
`Filter::Pixel` and `Filter::Smooth`, as "Which pixels a shape covers"
states today, and the reference keeps saying so: shapes that share a
fractional or diagonal edge can let up to 25% of what is under them show
along it. Drawn with overlapping round ends, an opaque chain of tapered
lines has no seam through its interior: inside a joint one of the two
shapes covers each pixel fully; where the two rims cross, a pixel is
covered at least as much as by either shape.

---

### Light: `blend: Blend::Add`

#### The clause

```ruby
render system sun_glow, layer: 1, blend: Blend::Add
  Draw.circle(380, 60, 90, Gradient.out(Color(255, 236, 190, 150), Color(255, 236, 190, 0)))
end

gpu render system sparks_glow, layer: 6, camera: render_cam, blend: Blend::Add
  every Spark do |s|
    Draw.circle(s.x, s.y, 6, Gradient.out(s.tint, s.tint.with_alpha(0)))
  end
end
```

The `system` production gains one clause:

```
sys_clause = ("when" | "layer" | "camera" | "filter" | "blend") ":" expr
```

- `blend:` is accepted on `render system`, `gpu render system` and
  `strict gpu render system`, once, in any order with the other clauses,
  introduced by a comma like them. On a simulation system it is the
  existing error for a render-only clause.
- Its value is a **constant expression** of type `Blend`: `Blend::Add`,
  `Blend::Over`, or a constant that holds one. The compiler knows which
  systems add light, and so can refuse `z:` in them and build light only
  into programs that have it. `blend: Blend::Over` means what leaving the
  clause out means, and compiles to the same code. `blend:` is not
  evaluated while the program runs: the system has its blend before its
  `when:` runs, and the other clauses' evaluation order is unchanged.
- `blend` is recognized as a clause name only when `:` follows, like
  `layer`, `camera` and `filter`: a variable or field named `blend` still
  compiles.
- A system whose blend is `Add` is a **light system**, and each of its
  draws is a **light draw**. A light system may use `when:`, `layer:`,
  `camera:` and `filter:`, every shape statement with a `Color` or a
  `Gradient`, `angle:` and `end_width:`, and `every` loops on several cores
  or on the GPU.
- In a light system, and in a render-only helper `def` while a light
  system calls it (directly or through other `def`s), a draw with `z:`,
  `Draw.text` and `Draw.image` are compile errors: a light adds after
  every draw of its layer, so it has no place among them to sort into, and
  light is drawn with shapes. The error stands at the draw, and a note
  names the light system and the call, as for a function called from a GPU
  system. A `def` that a light system and a system without light both call
  is an error for the light system's calls only.
- Omitted, the clause resets to `Blend::Over` for every render system, as
  the other clauses reset.

#### The light step

For each layer that has at least one light draw in the frame:

1. The layer's light draws add into a **light target**, a texture of
   16-bit floats (`rgba16float`) the size of the frame, cleared to zero for
   the layer. A light draw covering a pixel with paint bytes
   `(r, g, b, a)` and coverage `cov` (1 under `Filter::Crisp`; the shape's
   coverage under `Filter::Pixel` and `Filter::Smooth`) adds to that
   pixel, on each of red, green and blue,

   ```
   D[r] * ((a * cov) * (1 / 255))
   ```

   each product one 32-bit operation rounded on its own, where `D` is the
   decode table of [`docs/srgb.md`](../docs/srgb.md), the linear light of
   each sRGB byte, and `1 / 255` is the 32-bit float nearest to it. The
   paint bytes are the draw's color, or its gradient's bytes at that pixel,
   dithered as above.

   Under `Filter::Pixel` and `Filter::Smooth` the light pipelines compute a
   light draw's coverage by the formulas of "Coverage under `Filter::Pixel`
   and `Filter::Smooth`" (and of 0019 for the rectangle, circle, line and
   triangle) with every step one 32-bit operation under the rules of strict
   GPU systems: `fwd` by the same steps, `length(v)` as
   `sqrt((v.x * v.x) + (v.y * v.y))`, `/` and `sqrt` correctly rounded (the
   strict helpers of `midnight_strict.h`), `min`, `max`, `abs` and `clamp`
   on the bits, and the triangle's clipped area likewise. The reference
   renderer computes the same steps, so the value a light draw adds is the
   same 32-bit number on every device that keeps the strict rules. The
   device then rounds it to a half float and adds it into the light target
   with its own rounding. Light is never clamped while it adds up.
2. Every other draw of the layer is laid on the frame as usual, in
   painter's order, whatever its place among the light draws.
3. At the end of the layer, after every draw of the layer and before any
   draw of a higher layer, the light is laid onto the frame. Each frame
   pixel `d` (a byte, red, green and blue on their own) with light `L`
   becomes `enc(d, L)`:

   ```
   v  = D[d] + L                       one 32-bit addition
   lo = the largest k in 0..255 with D[k] <= v
   if lo == 255: the byte is 255
   else:         the byte is lo + 1 when (v - D[lo]) >= (D[lo + 1] - D[lo]) * ((127 - 2 * M) / 128),
                 and lo otherwise
   ```

   `lo` and `lo + 1` are the two bytes whose linear light lies on either
   side of `v`, and `M` is the pixel's Bayer index of "Storing a color to 8
   bits". Each step is one 32-bit operation rounded on its own, never
   fused. A sum of 1 or more gives 255. A channel whose `L` is zero keeps
   its byte: `v` is then `D[d]` and the byte is `d`. A pixel whose light is
   zero in all three is not written.
4. Pixels outside the viewport (letterbox bars) receive no light.

What follows:

- **Light commutes.** The light draws of a layer add up to the same sum in
  any order, apart from half-float rounding: the order an `every` visits
  its entities in no longer changes how overlapping glows look.
- **Light lands at the end of its layer.** A light drawn in layer 1 lies
  on everything of layer 1, even what a later system of layer 1 drew, and
  under everything of layer 2. A light that must lie under something gets
  its own `layer:`.
- **Light is linear.** Two lights that each add a quarter of full white to
  a pixel add half, not what two bytes laid over each other would make,
  and a faint light spread over many draws adds up instead of rounding
  away.
- **Dark stays dark where no light reaches.** The composite changes no byte
  where the layer's light is zero.

#### `docs/srgb.md`

A new definition file of the reference, like `docs/trig.md` and
`runtime/font.txt`, holding the decode table, the formula it comes from,
and the encode rule of the light step (step 3 above, with its dither):

- `D[k]` for `k` from 0 to 255: the float nearest to the sRGB transfer
  function of `k / 255`, that is `s / 12.92` for `s <= 0.04045` and
  `((s + 0.055) / 1.055) ** 2.4` above, with `s = k / 255`. `D[0]` is 0
  and `D[255]` is 1.

Each entry is written as its bits in hexadecimal and its shortest decimal
form, one line per `k`, in a fenced block the compiler and the reference
renderer both parse. The file's bits are the definition: a unit test holds
them to the formula computed at 64 bits (each the nearest float), and to
`D[k-1] < D[k]` for every `k`. The compiler embeds the file and
writes `midnight_srgb.h` from it for programs with light; the reference
renderer reads it. `AGENTS.md`'s "What defines what" names it in the slice
that adds it.

#### The bound

The reference's "Determinism of a frame" gains:

> - **Light** is added in linear light and laid onto the frame by the
>   table and the rule of [`docs/srgb.md`](srgb.md). A pixel may differ
>   from the reference by at most **`±1` per light draw** that covers it,
>   on each of R, G and B, since the last opaque draw over it. The light
>   step adds nothing to the tolerance of a pixel that no light draw
>   covers, and changes none of its bytes.

The light draws of a layer count at the end of the layer, where their light
is laid down, so an opaque draw later in the same layer does not reset
them. The value each light draw adds is the same 32-bit number on every
device that keeps the strict rules; the allowance comes from the
half-float target alone, whose additions devices round differently (to
nearest, or toward zero, at 16 or 32 bits inside the blender). A
half-float step is less than a ninth of a byte step at every level of
light, so `n` light draws move `v` by less than `n` byte steps; that moves
the dithered byte by at most `n`, and a difference of `k` in the frame
byte under the light moves the result by at most `k`, so earlier
allowances carry through without growing.

A gradient adds nothing to the bounds: its bytes are exact, and a draw of a
gradient falls under the rule of a draw of the color it paints at that
pixel (`±0` opaque, `±1` translucent under `Filter::Crisp`, `±2` per draw
for a smoothed edge or a translucent draw under `Filter::Pixel` and
`Filter::Smooth`). The reference's "Determinism of a frame" gains the
allowance for a gradient's `t`: a device may differ only for a draw with a
number that is infinite or subnormal, for one any of whose steps overflows
or has an operand or result below 2 ** -126 in magnitude, and on a device
that fails the start-up check of strict GPU systems (which the renderer
does not run): the paint keeps to the strict rules wherever the device
does. The same allowance holds for a light draw's strict coverage.

---

### Draw records

`MnDraw` stays 32 bytes: `uint32_t kind; float n[6]; MnColor color;`.

**The kind word.** Its low 8 bits are the shape's kind; bits 8 and 9 are
the paint: `0` a solid color, `1` `Gradient.down`, `2` `Gradient.right`,
`3` `Gradient.out`; bits 10 to 31 are zero. A solid draw's word is its kind
alone, as in 0.18, so generated code that writes `r->kind = MN_DRAW_RECT`
is unchanged. Every reader masks: the vertex shader's check of which kinds
it draws, the fragment shaders, `draw_listed`, the `draws` printers, the
sorting of `z:`, the GPU lowering and the reference renderer.

**New kinds** in `runtime/midnight_rt.h`:

| Kind | Name | `n[0]` … `n[5]` |
| --- | --- | --- |
| 10 | `MN_DRAW_ELLIPSE` | x, y, rx, ry, 0, second stop |
| 11 | `MN_DRAW_ELLIPSE_ROTATED` | x, y, rx, ry, angle, second stop |
| 12 | `MN_DRAW_LINE_TAPERED` | x1, y1, x2, y2, width, end_width |
| 13 | `MN_DRAW_MORE` | zero (a continuation record) |

**Where the second stop goes.** A gradient's first color is the record's
`color`. Its second color is the four bytes of `n[5]` for every shape
whose `n[5]` is free: rectangle (1), circle (2), line (3), rotated
rectangle (9), ellipse (10, 11). Where `n[5]` holds a number, the
statement takes a second record:

| Statement | Numbers | Second stop | Bytes |
| --- | --- | --- | --- |
| `Draw.rect`, with or without `angle:`, `Draw.circle`, `Draw.line`, `Draw.ellipse`, with a `Gradient` | at most 5 | `n[5]` | 32 |
| `Draw.line(…, end_width: w)` with a `Color` | 6 | none | 32 |
| `Draw.line(…, end_width: w)` with a `Gradient` | 6 | `color` of a continuation record | 64 |
| `Draw.triangle` with a `Gradient` | 6 | `color` of a continuation record | 64 |

No other statement overflows: an image and text take no gradient, and
`z:` is never in the record. Whether a statement takes two records follows
from its shape, its options and the type of its color, all known at compile
time.

The second stop is four bytes, never a number. Generated C writes it with
`memcpy` (or through `MnColor`), a GPU block writes it as a 32-bit unsigned
word, and the renderer reads it by shifts into four integer bytes. No step
tests it for NaN or moves it through a `float` or `f32` value: the vertex
shader's test of "a draw with a NaN among its numbers" covers only the
numbers of the shape (`n[0]` to `n[4]` for kinds 1, 2, 3, 9, 10 and 11 with
a gradient), as "The tests, exactly" lists them.

**Continuation records.** A continuation has kind `MN_DRAW_MORE`, zero
numbers, and the second stop as its `color`. It always directly follows the
record it continues (its head), and is never a draw of its own: the vertex
shader sends it nowhere, `draws` neither lists nor counts it, and `draws
from N` numbers draws, not records. Every part of the runtime that moves
records keeps a head and its continuation together and in order:

- `mn_draw2()` and `mn_draw2_z(z)` hand generated code two consecutive
  records at once; both may be called in a piece (they join the list in
  "Several threads" of `midnight_rt.h`).
- The `z:` sort moves a head and its continuation as one entry, and its key
  sidecar marks the continuation as following its head.
- Split loops collect a piece's records pairwise and join pieces in order,
  as today. A draw weighs 8 and its arguments whether it writes one record
  or two, so the pieces of a loop are those it had with a `Color` in the
  same place.
- `records_send` never ends a chunk between a head and its continuation;
  a records cap below 2 is refused.
- A GPU block reserves two record slots for each such statement: its
  records for each run (`MnGpuBlock.draws`) count slots, slot `s` holds
  the head and `s + 1` the continuation, and the run's first step stores
  kind 0 in both.
- `draws` readback of a GPU span finds the continuation of a head beside
  it.

**Reaching the continuation in the shader.** Instances read their record
as two `Uint32x4` attributes. In a program with gradients the 2D pipelines
bind the record buffer a second time as vertex buffer 1, one record
further on (locations 2 and 3), so every instance also reads the record
after its own; a span with no continuation binds slot 1 to the same range
as slot 0. The CPU record buffer and the records of each GPU block with a
continuation statement keep one spare zero record at the end, counted in
the buffer's size, so the last instance's second read stays in bounds: in a
program with gradients `records_limit()` is one less than the largest
buffer holds.

**Costs in the reference.** "What a draw costs" says: a draw of a shape or
an image appends 32 bytes to the frame's list, and a tapered line with a
gradient or a triangle with a gradient appends 64; a GPU block keeps 32
bytes for each draw statement for each entity, 64 for those two.

---

### The renderer

#### Coverage times paint

The fragment stages of `SHAPE_WGSL` (`fs` for `Filter::Crisp`, `fs_smooth`
for the others) are arranged as three steps that every kind shares:

1. **Coverage**, per kind: the exact test of "Which pixels a shape covers"
   in `fs`, the analytic coverage in `fs_smooth`. A kind's case computes
   coverage and, for a gradient, the shape-local `(U, V)` or the line's
   `a`, `e`, `r` that its `t` needs, and nothing else.
2. **Paint**: from the paint bits, the record's color and its second stop,
   `t` and the pixel, the four bytes of the paint (the color itself for a
   solid draw; the exact gradient bytes otherwise). One function serves
   every kind.
3. **Output**, in one place: `unpack4x8unorm` of the paint bytes in `fs`;
   `vec4(rgb * a_eff, a_eff)` with `a_eff = a * cov` in `fs_smooth`; the
   light value in the light module.

The paint step computes `(px, py)` with the strict inverse transform of
`fs` in both pipelines, so a gradient's bytes are the same under every
filter, and an opaque interior pixel under `Filter::Pixel` or
`Filter::Smooth` (coverage 1) is `±0`. Coverage stays a linear area
fraction, never adjusted for gamma.

`t` uses the strict `/` and `sqrt` of GPU code. The compiler prints the
WGSL of `s32_div` and `s32_sqrt` from the same IR
that strict GPU systems use (`src/emit/gpu/helpers.rs`, printed by
`src/emit/gpu/wgsl.rs`), and the driver writes it as a C string into
`midnight_strict.h` beside `midnight_render_2d.c` for a program with
gradients or light, as it writes `midnight_font.h`. The two functions call
no other helper and bind nothing. Only `midnight_render_2d.c` includes the
header; generated code never does. A test requires the text in the header
to be the text of `s32_div` and `s32_sqrt` in the shaders `midnight
emit-wgsl` prints for a strict GPU system that divides and takes a square
root, so there is one source, and `gpu_strict_div_sqrt` already holds
those functions to the CPU's `/` and `sqrtf` on every device it runs on.

#### Oriented quads

The vertex shader places an instance's four vertices on a quadrilateral
around the shape, instead of its upright bounding box, for the kinds whose
upright box is much larger than they are:

| Kind | Quadrilateral, before the margin |
| --- | --- |
| line, tapered line | the rectangle along the line from end to end, extended past each end and to each side by the larger half width |
| ellipse, rotated ellipse | the ellipse's own box, turned with it |
| rotated rectangle, rotated image | the shape's own box, turned with it |
| triangle | the rectangle along its longest edge, as high as the corner opposite |

Each side is moved out by a margin of 1.5 pixels (half a pixel for the
smoothed ramp and one for vertex rounding and the rasterizer's snapping),
in draw units 1.5 times the larger of `inv_px.x` and `inv_px.y`. The
corners go through the view and camera transform as the corners of the
upright box do today. A degenerate shape (a triangle with no area, a line
whose ends are the same point) and a quad whose corners are not finite,
or lie more than 2^16 pixels outside the viewport, use the upright box as
today.
The viewport's scissor clips the quad; the upright box is no longer
clamped to the viewport for these kinds. Circles, upright rectangles,
upright images and glyphs keep their upright box.

The quad only chooses which pixels run the test; the test decides
coverage, so the pixels a program gets do not change. The two triangles of
an instance share one diagonal, so no pixel is shaded twice by one draw.
The reference renderer keeps iterating the upright bounds of each draw.
Every shape's coverage is zero at a pixel center more than one pixel
outside the shape (in the larger of the two pixel sizes), so the quad, the
upright box and the reference renderer's bounds all hold every pixel a
draw changes. The reference renderer's bounds for an ellipse are the
upright bounds of its turned box, and for a tapered line those of its two
discs.

#### The light module

Light has a WGSL module of its own, `LIGHT_WGSL`, compiled only into
programs with light (`-DMN_LIGHT`), with its own pipeline layout, so
`SHAPE_WGSL` and its four `(MN_TEXT, MN_IMAGES)` bind-group permutations are
untouched:

- **The light pipelines** (one for `Filter::Crisp`, one for the others,
  built lazily like `shapes_smooth`) share with `SHAPE_WGSL`, as source
  text, `vs`, the `Filter::Crisp` tests and the paint step of every kind
  but glyphs and images, so a light draw under `Filter::Crisp` covers
  exactly the pixels the same draw covers when laid over. Their smoothed
  coverage is the formulas of `fs_smooth` written with the strict steps of
  "The light step" (the barrier `mul`, `add` and `sub` and the strict
  helpers). They read the decode table from a uniform buffer, write
  `vec4(D[r] * w, D[g] * w, D[b] * w, 0)` with
  `w = (a * cov) * (1 / 255)`, and blend `One, One` on color and
  `Zero, One` on alpha into the light target. Their bind group holds the
  view uniform, `mn_z` and the table; no font and no texels, since light
  systems draw no text and no images.
- **The composite pipeline** draws one triangle over the viewport,
  scissored to it. It reads the frame byte from a copy of the frame
  (`d = u32(round(x * 255.0))` of the loaded value) and the light from the
  light target with `textureLoad`, and computes `enc(d, L)` with the decode
  table, every `+`, `-` and `*` behind the `mn_z` barriers of
  `SHAPE_WGSL`; its bind group holds the table, `mn_z` and the two
  textures. It writes `byte / 255` with alpha 1 and discards pixels whose
  light is zero.
- **Order of work for a lit layer.** When the span loop reaches a layer
  with light spans, it draws the layer's other spans onto the frame, then
  clears the light target and draws the layer's light spans into it, then
  copies the viewport of the frame into the copy texture and runs the
  composite, then goes on with the next layer. Because light lands at the
  end of the layer and adds commutatively, this order gives the frame the
  reference defines. `records_send` restores the active target, pipeline,
  bind group, uniform offset, scissor and both vertex buffers whenever it
  reopens a pass, in the frame pass and in the light pass.
- **Targets.** The light target (`rgba16float`, 8 bytes a pixel) and the
  copy (`RGBA8Unorm`, 4 bytes a pixel) are the size of the frame, made at
  the first frame that has light, and remade with the frame's texture when
  it changes size. A light target or copy that the device cannot make
  stops the program with the renderer's error for a texture it cannot
  make, as a frame that cannot be made does. No `*Srgb` format is used for
  any texture, view or surface.

#### Nothing when unused

`tir::Capabilities` gains two flags, set in its one walk:

| Flag | Set when | The driver then |
| --- | --- | --- |
| `gradients` | a draw's color is a `Gradient` | writes `midnight_strict.h` and builds with `-DMN_GRADIENTS` (paint step, second vertex buffer) whenever it builds with `-DMN_RENDER` |
| `light` | a render system's `blend:` is `Blend::Add` | writes `midnight_srgb.h` and `midnight_strict.h` and builds with `-DMN_LIGHT` (light module, its strict coverage, targets, composite) whenever it builds with `-DMN_RENDER` |

A program without them is built without either flag and either file. Its
fragment shaders compute what they computed in 0.18; its vertex shader
places the oriented quads of "Oriented quads", which choose which pixels
run the test and change none of the pixels it gives. A light system's
header compiles to one more generated call after
`mn_window_render_state(…)`, `mn_window_render_blend(MN_BLEND_ADD)`;
`mn_window_render_state` resets the blend to `Over`, so a program without
light never names it and its generated C is unchanged. `MnViewState` gains
a `blend` byte, compared by `view_state_eq`, so spans break where the blend
changes as they break where the filter does; no generated code names
`MnViewState`.

`MIDNIGHT_GPU=stats` counts what it counts today. The light step's table,
targets, copy and composite are not uploads. Because the blend is part of a
draw's view state, a light system's draws are spans of their own: a light
system between two systems of the same layer, camera and filter adds the
uploads of the spans it splits, and nothing else.

---

### `draws` text and JSON

**Text.** A draw is printed as the statement that made it, as today, with
four additions:

- A gradient is printed as its constructor, each color with its four
  bytes, in the place of the color:
  `Draw.rect(0.0, 0.0, 480.0, 236.0, Gradient.down(Color(70, 110, 180, 255), Color(220, 220, 230, 255)))`.
  A gradient held in a constant prints its value, not the constant's name,
  as a color does.
- An ellipse prints as `Draw.ellipse(240.0, 238.0, 78.0, 9.0, Color(20, 40, 20, 110))`,
  with `, angle: …` whenever `angle:` was written and `, z: …` whenever
  `z:` was, in that order.
- A tapered line prints `, end_width: ` and its 32-bit `Float` after the
  color, before `, z: …`:
  `Draw.line(240.0, 236.0, 240.0, 190.0, 14.0, Gradient.out(Color(97, 70, 50, 255), Color(55, 39, 28, 255)), end_width: 8.68)`.
- The state line gains `blend:`, after `layer:`, `camera:` and `filter:`:
  `View.state(layer: 1, blend: Blend::Add)` before the first listed draw
  of a light system, and `blend: Blend::Over` when a page returns from a
  light system to a system without light. Each page starts from the
  default state `(layer: 0, screen, View.filter, Blend::Over)`.

Light draws are listed in the frame's painter's order with their layer, as
every draw is: in a layer where a draw has `z:`, a light draw sorts at
`z: 0.0` like any draw without it. The reference says that their light
lands at the end of the layer whatever their place in the list. A frame without gradients, ellipses, tapered lines or light prints
exactly what 0.18 prints.

**JSON** (`docs/json.md`; `format` stays 3: each addition is an optional member,
a new value of `shape`, or the form of a value of a type the language
gains; no member changes type):

- A `Gradient` value in `query` and `resource` answers is the object
  `{"gradient":"down","from":[r,g,b,a],"to":[r,g,b,a]}`, with
  `"gradient"` one of `"down"`, `"right"`, `"out"`: the form of a value of
  a type the language gains.
- A draw's `color` stays a color. A draw whose paint is a gradient has its
  first color as `color`, then two optional members after it: `gradient`
  (`"down"`, `"right"` or `"out"`) and `to` (the second color). Both are
  present exactly when the paint is a gradient.
- `shape` gains `"ellipse"`, whose arguments are `x`, `y`, `rx`, `ry`, then
  `color`, optional `gradient` and `to`, optional `angle`, optional `z`,
  optional `state`.
- A `line` gains optional `end_width` (a `Float32`), present when
  `end_width:` was written: its members are `…, width, color, gradient, to,
  end_width, z, state`.
- An entry of `states` gains optional `blend` (`"Add"`), after `filter`,
  omitted for `Blend::Over`.

```json
{"shape":"ellipse","x":240.0,"y":238.0,"rx":78.0,"ry":9.0,"color":[20,40,20,110],"gradient":"out","to":[20,40,20,0]}
{"shape":"line","x1":240.0,"y1":236.0,"x2":240.0,"y2":190.0,"width":14.0,"color":[78,56,40,255],"end_width":8.68}
```

`tests/json_lines/mod.rs` rebuilds the text from the JSON and the JSON from
the text for each of these, as it does for every member.

---

### Diagnostics

Every message is one line, lower case, with source names in backticks and
the hint in the label.

| Written | Message | Label |
| --- | --- | --- |
| `Draw.text(…, Gradient.down(a, b))` | `` `Draw.text` takes a `Color`, not a `Gradient` `` | `a gradient paints shapes: give the text a color` |
| `Draw.image(…, Gradient.down(a, b))` | `` `Draw.image` takes a `Color`, not a `Gradient` `` | `a gradient paints shapes: tint the image with a color` |
| `Gradient(a, b)` | `` `Gradient` is made by `Gradient.down`, `Gradient.right` or `Gradient.out` `` | ``write `Gradient.down(top, bottom)` `` |
| `Gradient.linear` | ``unknown method `linear` for the type `Gradient` `` | ``write `Gradient.down(top, bottom)` or `Gradient.right(left, right)` `` |
| `Gradient.vertical` | as above | ``write `Gradient.down(top, bottom)` `` |
| `Gradient.horizontal` | as above | ``write `Gradient.right(left, right)` `` |
| `Gradient.radial`, `Gradient.circular` | as above | ``write `Gradient.out(center, edge)` `` |
| `Gradient.up(a, b)` | as above | ``write `Gradient.down(b, a)` `` |
| `Gradient.left(a, b)` | as above | ``write `Gradient.right(b, a)` `` |
| `Gradient.conic`, `Gradient.sweep`, `Gradient.angular` | as above | ``a gradient goes `down`, `right` or `out` `` |
| any other `Gradient.NAME` | as above | ``write `Gradient.down(top, bottom)`, `Gradient.right(left, right)` or `Gradient.out(center, edge)` `` |
| `g.from`, `g.to`, any field of a gradient | ``unknown field `from` for `Gradient` `` | `keep the colors it is made from in constants` |
| `Draw.circle(…, end_width: w)` (any shape but `Draw.line`) | `` `Draw.circle` has no option `end_width` `` | ``taper a line: `Draw.line(x1, y1, x2, y2, width, color, end_width: w)` `` |
| `Draw.line(…, taper: w)`, also `width2:`, `tip_width:`, `to_width:`, `end:`, `w2:`, `width_end:` | `` `Draw.line` has no option `taper` `` | ``write `end_width: w` `` |
| `Draw.line(…, end_width: a, end_width: b)` | the existing duplicate-option error | |
| `Draw.oval`, `Draw.ellipse_rotated` | `` `Draw` has no `oval` `` | ``write `Draw.ellipse(x, y, rx, ry, color)` `` |
| `Draw.polygon`, `Draw.poly`, `Draw.quad`, `Draw.path` | `` `Draw` has no `polygon` `` | ``write `Draw.triangle(x1, y1, x2, y2, x3, y3, color)`, or a tapered `Draw.line(…, end_width: w)` `` |
| `Draw.curve`, `Draw.bezier`, `Draw.spline`, `Draw.arc` | `` `Draw` has no `curve` `` | ``draw a curve as a chain of `Draw.line(…, end_width: w)` `` |
| `Draw.capsule`, `Draw.taper`, `Draw.stroke` | `` `Draw` has no `taper` `` | ``write `Draw.line(x1, y1, x2, y2, width, color, end_width: w)` `` |
| `Draw.gradient`, `Draw.rect_gradient`, `Draw.gradient_rect`, `Draw.circle_gradient` | `` `Draw` has no `gradient` `` | ``put a `Gradient` in the color slot: `Draw.rect(x, y, width, height, Gradient.down(top, bottom))` `` |
| `Draw.light`, `Draw.glow` | `` `Draw` has no `glow` `` | ``draw a `Gradient.out` shape in `render system NAME, blend: Blend::Add` `` |
| `Draw.blend`, `Draw.set_blend`, `Draw.blend_mode` | `` `Draw` has no `blend` `` | ``set it on the header: `render system NAME, blend: Blend::Add` `` |
| `Draw.rect(…, blend: Blend::Add)` (any draw) | `` `Draw.rect` has no option `blend` `` | ``set it on the header: `render system NAME, blend: Blend::Add` `` |
| `system tick, blend: Blend::Add` | `` `blend:` can only appear on a `render system` `` | as the other render-only clauses |
| `render system s, blend: Blend::Add, blend: Blend::Over` | ``a system can have only one `blend:` clause`` | |
| `render system s, blend: mode_of(x)` | `` `blend:` takes a constant `` | ``write `blend: Blend::Add` or `blend: Blend::Over` `` |
| `render system s, light: …`, also `additive:`, `blend_mode:`, `composite:`, `mode:` | ``unknown system header clause `light:` `` | ``write `blend: Blend::Add` to add light`` |
| `Blend::Additive`, `Blend::Plus`, `Blend::Lighter` | ``unknown variant `Additive` for enum `Blend` `` | ``write `Blend::Add` `` |
| `Blend::Alpha`, `Blend::Normal`, `Blend::Mix` | as above | ``write `Blend::Over` `` |
| `Blend::Multiply`, `Blend::Screen`, `Blend::Subtract` | as above | `` `Blend` has `Over` and `Add` `` |
| `z:` on a draw in a light system | `` `z:` can't be used in a `blend: Blend::Add` system `` | ``light adds after every draw of its layer: give the system its own `layer:` `` |
| `Draw.text` in a light system | `` `Draw.text` can't be drawn in a `blend: Blend::Add` system `` | ``light is drawn with shapes: draw the text in a system without `blend:` `` |
| `Draw.image` in a light system | `` `Draw.image` can't be drawn in a `blend: Blend::Add` system `` | ``light is drawn with shapes: draw the image in a system without `blend:` `` |
| `z:`, `Draw.text` or `Draw.image` in a render-only `def` that a light system calls | the message of the matching row above, at the draw | the same label, and a note naming the light system and the call |
| `Color.mix`, `Color.blend`, `Color.interpolate` | ``unknown method `mix` for the type `Color` `` | ``write `Color.lerp(a, b, t)` `` |
| `c.lighten`, `c.lighter`, `c.brighten` | ``unknown method `lighten` for `Color` `` | ``write `Color.lerp(c, Color(255, 255, 255, c.a), f)` `` |
| `c.darken`, `c.darker`, `c.dim` | as above | ``write `c.scale(1.0 - f)` `` |
| `c.brightness`, `c.multiply`, `c.scaled` | as above | ``write `c.scale(f)` `` |
| `c.fade`, `c.with_opacity`, `c.opacity`, `c.alpha` | as above | ``write `c.with_alpha(a)`, with `a` from 0 to 255`` |
| `c * f`, `c * d` (`c`, `d` colors) | `` `Color` has no `*` operator `` | ``write `c.scale(f)` `` |
| `c + d`, `c - d` | `` `Color` has no `+` operator `` | ``write `Color.lerp(a, b, t)`, or build a `Color` from bytes`` |
| `c.with_alpha(0.5)` | the existing argument type error | ``write `c.with_alpha(128)`: alpha is a byte from 0 to 255`` |

The existing label for an unknown method of the type `Color` ("the type has
`Color.hex(…)` and `Color(r, g, b)`") names `Color.lerp(a, b, t)` too.
`tests/fail/draw_unknown_member.12am` replaces its `Draw.ellipse` line,
which names a statement now, with `Draw.oval`. The label of an unknown
named option of `Draw.line` becomes
`` only `end_width:` and `z:` are given by name: `Draw.line(x1, y1, x2, y2, width, color, end_width: w, z: key)` ``,
and the parser's labels that list the render clauses
(`` expected `when:`, `layer:`, `camera:`, or `filter:` `` and the label
after a trailing comma) name `blend:`.

None of these names is taken by the language: each is an error that a later
spec may turn into a feature.

---

### Costs

"What a draw costs" changes as follows; the figures are measured by
`bench/draws.sh` on the three devices the reference's tables already use,
and the tables gain rows for them.

- **Records.** 32 bytes a draw, 64 for a tapered line with a gradient and
  a triangle with a gradient, in ordinary code and in GPU blocks (see
  "Draw records").
- **Pixels tested.** A line, a tapered line, an ellipse, a rotated
  rectangle, a rotated image and a triangle cost a test for every pixel of
  a quadrilateral around them, at most 1.5 pixels wider on every side than
  their own box (the box along a line; an ellipse's or a rotated shape's
  turned box; a triangle's box along its longest edge). A circle, an
  upright rectangle and an upright image keep the smallest upright
  rectangle that holds them, made one pixel larger. A 400-pixel branch at
  45 degrees, 12 pixels wide, tests about 6,000 pixels instead of about
  88,000.
- **Paint.** A solid color costs what it costs. A gradient adds the
  integer interpolation and the dither for each pixel it covers, and
  `Gradient.out`, and `down` and `out` on a line, add a correctly rounded
  square root or division done in integers; the new rows below measure
  both. The rectangle that fills the sky with a gradient is that work for
  every pixel of the frame.
- **Light.** A layer with light costs, once a frame, a clear of the light
  target, its light draws (the same shapes, adding into 8-byte pixels), a
  copy of the viewport and the composite over it. Under `Filter::Pixel`
  and `Filter::Smooth` a light draw computes its coverage under the strict
  rules, with a correctly rounded square root or division done in integers
  for each pixel it tests where a shape laid over uses one plain
  operation. The reference states that cost; until the benchmarks measure
  it in slice 5, the estimate is several times the fragment work of the
  same smoothed shape laid over (strict `/` and `sqrt` take tens of integer
  operations each), and the measured rows replace the estimate. A program
  with light keeps 12 bytes for each pixel of the frame from the first
  frame that has light (8 for the light target, 4 for the copy): 24 MiB at
  1920 by 1080,
  768 MiB at the largest frame of 8192 by 8192. A program without light
  keeps nothing and does nothing for it.
- **The color helpers** cost the arithmetic they do, and never make a GPU
  block wait. The advice "Build a GPU block's colors from numbers the
  compiler can bound" names them as the way to vary a color in a block.

New rows, each measured beside the existing ones on a 1920 by 1080 frame
drawn by an ordinary `every`: 10,000 and 100,000 ellipses; 10,000 and
100,000 tapered lines; 10,000 and 100,000 rectangles with `Gradient.down`,
and the same with `Gradient.out`; 10,000 tapered lines with
`Gradient.out` (64-byte records); 10,000 lines of 400 pixels at 45
degrees, before and after oriented quads; one layer of 1,000 light circles
under `Filter::Crisp` and under `Filter::Smooth` beside the same circles
laid over (the cost of strict coverage), and one full-frame light
rectangle. A GPU block drawing a million
gradient circles is measured as the shapes are.

---

### Changes to the reference

`docs/language.md` becomes Midnight 0.19:

- **Types / The window.** `Gradient` and `Blend` among the built-in names;
  the color helpers beside `Color.hex`.
- **Numbers.** The tie rule of `x.round` and `x.round(digits)`.
- **Constants and defaults.** Gradient constructors and color helpers are
  constant expressions.
- **System header clauses.** `blend:` in the list and the grammar, with its
  constant rule and what a light system may not draw (reaching through
  helper `def`s); the heading names `blend:`, and every link to it
  follows.
- **Drawing.** `Draw.ellipse` and `end_width:` in the table; gradients in
  the color slot; the box and directions table; "Which pixels a shape
  covers" and "The tests, exactly" for the tapered line and the ellipse;
  the sentence on the names other toolkits give these calls drops
  `Draw.ellipse` and gains `Draw.oval`; the "Nothing" list gains the
  tapered line's rule;
  "Color" gains "Gradients" (the exact paint) and "Storing a color to 8
  bits"; a new subsection "Light" after "Color" (the clause, the light
  step, the composite, what follows), pointing to `docs/srgb.md`; "Draws in
  a GPU system" allows the new forms; "Determinism of a frame" gains the
  light item and the gradient allowance; "The command `draws`" gains the
  new forms and `blend:` on the state line; "What a draw costs" as above.
- **Errors.** The new compile errors are listed with their family; drawing
  still adds no run-time error.
- **Grammar.** `sys_clause` gains `"blend"`; the note on draws names
  `end_width:` beside `angle:` and `z:`.
- **Not in 0.19** (renamed from "Not in 0.18"): drops ellipses and "blending
  other than laying a color over what is under it"; rewrites "named
  options on draws other than `angle:` and `z:`" as "named options on
  draws other than `angle:` (on `Draw.rect`, `Draw.ellipse` and
  `Draw.image`), `end_width:` (on `Draw.line`) and `z:`"; adds gradients
  with more than two stops or on text and images, gradients in absolute
  coordinates, blend modes other than over and add, light maps, shadows,
  bloom and blur, text and images in light systems, a `blend:` computed
  while the program runs, joins without seams between separate shapes,
  and dithering of anything but gradients and light.

`docs/srgb.md` is new. `docs/json.md` gains the forms above.
`docs/testing.md` describes the new tests and the light bound in
`window_drawn`. `docs/building.md` gains `-DMN_GRADIENTS` with
`midnight_strict.h` and `-DMN_LIGHT` with `midnight_srgb.h` (and
`midnight_strict.h`), each whenever `-DMN_RENDER` is active, beside
`-DMN_IMAGES`. `flake.nix` adds `docs/srgb.md` to the files of the crate.
`README.md`'s paragraph on drawing counts seven statements and five shapes
(with `Draw.ellipse` and `end_width:`), names `blend:` among the header
clauses, mentions gradients and light, and its list of windows to run
gains `examples/tree.12am`. `AGENTS.md` gains `docs/srgb.md` in "What
defines what" and, in "Rules", the files and flags of gradients and light:
`midnight_strict.h` and `-DMN_GRADIENTS`, `midnight_srgb.h` and
`-DMN_LIGHT`, written and set only for programs that use them, included
only by `midnight_render_2d.c`, never by generated code.

`skills/midnight/SKILL.md` gains, in "Rendering, the view, images and
rotation", one bullet of four lines: `Draw.ellipse` and
`Draw.line(…, end_width: w)`; `Gradient.down/right/out(a, b)` in the color
slot of shapes; `, blend: Blend::Add` for glows and light, added at the end
of the layer; `c.scale(f)`, `Color.lerp(a, b, t)`, `c.with_alpha(a)`. Its
bullets on pictures and on header clauses are condensed to make room, and
the guide stays within 150 lines.

---

### Examples and harness

- **`examples/tree.12am`** (with `.drive`, `.draws` and `.out`): a tree in
  the wind, the acceptance showpiece. Its simulation: about 250 `Branch`
  entities, each a damped spring whose pose is propagated from the trunk
  out one depth at a time, about 1,000 `Leaf` entities, and a `Wind`
  resource of two slow sines and decaying random gusts. Its drawing uses
  this spec throughout: a `Gradient.down` sky, ground and hills (`Color.lerp` blends the far hill into the sky);
  the sun's glow as one `Gradient.out` circle in a `blend: Blend::Add`
  system; the ground shadow as one `Gradient.out` ellipse that leans with
  the wind; one tapered line a branch shaded with
  `Gradient.out(bark.scale(1.25), bark.scale(0.7))`; leaves as rotated
  ellipses lit with `leaf.tint.scale(lit)` and sorted by `z: -lit`; and a
  second light system in which sunlit leaves glow. It opens a 480 by 270
  window with `View.fit(480, 270)` and `View.filter = Filter::Smooth`. Its
  commands take a `draws` and a `capture` at the first tick, at tick 120,
  at tick 120 with `render 0.5`, and in a gust, so `window_drawn` holds
  every frame of it to the reference renderer at all four scales.
  `midnight loops` puts its render loops and its `sway` and `place_leaves`
  loops on all cores.
- **Programs unchanged.** Every other example keeps its source and its
  expected files; `examples/flock.12am` stays the zero-download canary.
- **`src/bin/midnight-eval/`**: `draws.rs` and `grade.rs` parse gradients,
  `Draw.ellipse`, `end_width:` and `blend:` on state lines;
  `cargo test --test harness` and `nix run .#eval -- self-test` stay
  green. No eval runs.

---

### Compiler and runtime architecture touchpoints

- **Frontend (`src/parser.rs`, `src/ast.rs`, `src/source.rs`):**
  - `blend` as a system header clause name (`ast::SystemClauseKind::Blend`),
    with the parser's existing comma, duplicate, empty and unknown-clause
    rules and the new unknown-clause hints.
  - `<built-in>` declarations of `Gradient` (fields the source cannot name)
    and `Blend`, each injected only when the source names it.
- **Checker (`src/check.rs`, `src/check/{decls,members,stmts,exprs,render,gpu,effects}.rs`, `src/tir.rs`):**
  - `Gradient.down/right/out` and the color helpers as built-in members,
    with their constant-expression rules and GPU (plain and strict) rules.
  - The color slot of the five shapes accepts `Color` or `Gradient`;
    `Draw.text` and `Draw.image` refuse `Gradient`.
  - `tir::Shape` gains `Ellipse`; `StmtKind::Draw` records `end_width:` in
    written order with `angle:` and `z:`; `tir::Shape::form` and the known
    names of `draw_unknown` follow.
  - `tir::System` gains `blend: Option<Blend>` (the constant's value);
    `render::check` refuses `z:`, `Draw.text` and `Draw.image` in a light
    system; `Capabilities` gains `gradients` and `light`.
  - Known-name errors for colors, gradients, shapes and clauses.
- **Codegen (`src/emit.rs`, `src/emit/{stmt,expr}.rs`, `src/emit/gpu/`):**
  - Draws of gradients write the paint bits and the second stop; the two
    overflowing forms call `mn_draw2` / `mn_draw2_z` and fill the
    continuation. Programs without gradients emit what they emit today.
  - GPU lowering reserves two record slots for an overflowing statement,
    writes the kind word with the paint bits from the gradient's direction,
    and stores kind 0 in both slots at the start of a run.
  - The color helpers in C (`static inline` in `midnight_rt.h`) and in the
    GPU IR (plain and strict helpers).
  - A light system's header emits `mn_window_render_blend(MN_BLEND_ADD)`.
  - `src/driver.rs` writes `midnight_strict.h` (from the same IR printer as
    `emit-wgsl`; for gradients or light) and `midnight_srgb.h` (from
    `docs/srgb.md`, embedded with `include_str!`, which `flake.nix` lists
    among the crate's files), and passes `-DMN_GRADIENTS` / `-DMN_LIGHT`,
    only when the capabilities say so.
  - `src/json.rs`, `src/plan.rs` and `src/loops.rs` need no new lines; the
    JSON of values gains the `Gradient` form.
- **C runtime (`runtime/`):**
  - `midnight_rt.h`: kinds 10 to 13 and the kind word's paint bits with
    their contract comment; `mn_draw2`, `mn_draw2_z` in "Several threads";
    `MnBlend`, `mn_window_render_blend`; the color helpers;
    `mn_sb_gradient`, `mn_json_gradient`.
  - `midnight_window_state.c`: `MnViewState.blend`; masking of kind words;
    continuation records through the list, the `z:` sort, the GPU span
    readback, `draw_listed`, the `draws` text and JSON (counting draws, not
    records) and `View.state(…, blend: …)`.
  - `midnight_loops.c`: pairwise collection of continuation records in
    pieces.
  - `midnight_gpu.c`: record buffers of blocks with continuation statements
    keep one spare zero record.
  - `midnight_render.h`, `midnight_render.c`: the light target and the
    copy, made lazily and remade on resize, beside the frame texture.
  - `midnight_render_2d.c`: coverage × paint in `SHAPE_WGSL`; the tapered
    line and ellipse in `vs`, `fs` and `fs_smooth`; oriented quads; the
    paint step and the strict helpers under `MN_GRADIENTS`, with the second
    vertex buffer; `LIGHT_WGSL`, the light pipelines, the composite and the
    per-layer order of work under `MN_LIGHT`; `records_send` keeping heads
    with their continuations and restoring the active target.
- **Tests (`tests/render/mod.rs`, `tests/json_lines/mod.rs`, `tests/suite.rs`):**
  - The reference renderer parses the new forms; mirrors the Crisp tests,
    the Smooth coverage, the exact paint, the dither and the light step
    with the table read from `docs/srgb.md`, the strict steps of a light
    draw's coverage included; accumulates light in 64-bit floats, rounds
    each pixel's sum to the nearest 32-bit float at the layer's end, and
    composites by the 32-bit steps of the light step; and adds one to a
    pixel's tolerance for each light draw of a layer covering it, at the
    layer's end.
  - `compare_draws` and the JSON round trips learn the new forms.

---

### Implementation slices

Each slice lands with its tests, in both build modes, with `cargo clippy`
and `cargo fmt` clean.

1. **Slice 1 — Color helpers and `round`.** `c.scale`, `Color.lerp`,
   `c.with_alpha` in the checker, C, constants, split loops and GPU blocks
   (plain and strict, on the device and on the CPU); their known-name and
   type errors; tests of rounding ties, clamping, NaN, extrapolation and
   alpha; tests of `x.round` and `x.round(digits)` at halves, on the CPU
   and in GPU systems.
2. **Slice 2 — Tapered lines and ellipses.** First, `bench/draws.sh`'s
   existing rows measured at 0.18.0 for the Outcome. `end_width:` and
   `Draw.ellipse` through parser, checker, TIR, C and GPU emit; kinds 10 to
   12; Crisp tests in `fs` and the reference renderer; Smooth coverage in
   `fs_smooth` and the reference renderer; oriented quads for every kind
   they apply to; `draws` text and JSON; the evals' harness parsers; the
   shape known-name errors; the seam test; `window_drawn` and
   `window_frames` fixtures.
3. **Slice 3 — Gradients and dither.** `Gradient` (built-in injection,
   hidden fields, constructors, `==`, `to_s`, JSON), the color slot of
   shapes, the paint bits and second stop, continuation records through
   every reader, two record slots in GPU blocks, `Capabilities.gradients`,
   `-DMN_GRADIENTS`, `midnight_strict.h`, coverage × paint, the exact
   paint with the dither, the second vertex buffer; the reference renderer;
   gradient known-name errors; `AGENTS.md`'s rules and `docs/building.md`
   for `midnight_strict.h` and `-DMN_GRADIENTS`; `window_drawn`,
   `window_frames` and split loop tests.
4. **Slice 4 — Light.** `Blend`, the `blend:` clause and its constant
   rule, the light-system errors, `MnViewState.blend`,
   `mn_window_render_blend`, `Capabilities.light`, `-DMN_LIGHT`,
   `docs/srgb.md` with its unit test, `AGENTS.md`'s entry and rules,
   `docs/building.md` and `flake.nix` (which embeds `docs/srgb.md`),
   `midnight_srgb.h`, `LIGHT_WGSL` with its strict coverage, the light
   target, the copy and the composite; `draws` state lines and JSON
   `blend`; the reference renderer's light step and bound; light tests.
5. **Slice 5 — The tree, benchmarks, documentation and version.**
   `examples/tree.12am` with `.drive`, `.draws` and `.out`;
   `bench/draws.sh` cases and the reference's new rows; `docs/language.md`
   (Midnight 0.19), `docs/json.md`, `docs/testing.md`, `README.md`,
   `AGENTS.md`, `skills/midnight/SKILL.md`, `tests/COVERAGE.md`;
   `Cargo.toml` and `Cargo.lock` at `0.19.0`; full verification; the
   Outcome.

---

## Acceptance Criteria

1. **Nothing changes for programs that use none of this spec.**
   - For every program of `tests/` and `examples/` at 0.18.0, `midnight
     emit-c` and `midnight emit-wgsl` are byte for byte 0.18.0's but for
     the version string the generated C carries (compared once, before the
     Outcome, with the output of a 0.18.0 build of `18e6904` over the same
     files; the Outcome records the comparison).
   - No `.out`, `.err`, `.plan`, `.loops`, `.split`, `.stats`, `.frames`,
     `.draws`, `.queries` or `.json` file of 0.18.0 changes, but for
     `tests/fail/draw_unknown_member.12am` and its `.err` (the line
     `Draw.ellipse(0, 0, 4, …)`, now a known statement with too few
     arguments, becomes `Draw.oval(0, 0, 4, …)`),
     `tests/fail/color_hex_calls.err` (its label names
     `Color.lerp(a, b, t)`), and the version in JSON headers.
   - For each of those programs the driver writes neither
     `midnight_strict.h` nor `midnight_srgb.h` and passes neither
     `-DMN_GRADIENTS` nor `-DMN_LIGHT` (a driver test checks the build
     commands of a program with neither capability, one with gradients and
     one with light).
   - `window_frames` checksums and `window_drawn` agreement of every 0.18.0
     program are unchanged on `llvmpipe` and on a hardware GPU, with the
     oriented quads in place.
2. **Color helpers and `round`.**
   - `tests/run` programs print `c.scale`, `Color.lerp` and `c.with_alpha`
     at rounding ties (`x.5` up, away from zero), past both ends (clamped),
     with NaN and infinite factors (0, or 255 where the product is
     `+Infinity`), with extrapolating `t`, with `a` kept by `scale`, and as
     constants and field defaults.
   - The same expressions in a plain GPU system, a strict GPU system on the
     device and with `MIDNIGHT_GPU=strict-cpu`, and an independent loop
     under `MIDNIGHT_THREADS=1` and `4,small` print the same: the strict
     ones are byte-identical to the CPU run; the plain ones print the same
     bytes for ties whose products are exact (`0.5`, `0.25`, `1.5`), and
     are held to the CPU run within one byte elsewhere. None adds a wait
     to its block (`MIDNIGHT_GPU=stats`).
   - `x.round` and `x.round(digits)` at `0.5`, `1.5`, `2.5`, `-0.5`,
     `-2.5` give the halves-away-from-zero results in ordinary code and in
     GPU systems.
3. **Tapered lines and ellipses, exact under `Filter::Crisp`.**
   - `window_drawn` fixtures draw tapered lines (end widths larger,
     smaller, equal to and zero, one disc inside the other, ends at the same
     point, 64 angles, sub-pixel offsets) and ellipses (64 angles, `angle:`
     absent, `0`, `-0.0`, subnormal, `NaN`, `Infinity`; `rx` equal to `ry`;
     thin ones; `rx` or `ry` not above zero) under all three filters, with
     and without a rotated `Camera2D`, at scales 1, 1.25, 1.5 and 2, in both
     build modes, on `llvmpipe` and on a hardware GPU; every capture agrees
     with the reference renderer within its tolerances, and every
     opaque `Filter::Crisp` pixel exactly.
   - A `.frames` program of opaque tapered lines and ellipses under
     `Filter::Crisp` has the same checksums on every device, and
     `frames_are_the_colors_painted`, which needs no device, gains the
     CRCs of its captures as the reference renderer draws their `draws`
     answers (kept in its `.frames` file).
   - A tapered line without `end_width:` is today's line: the C and WGSL of
     a program drawing only `Draw.line` without the option are 0.18.0's.
4. **No seam in a tapered branch.** `tests/run/taper_seam.12am` draws, under
   `Filter::Smooth`, at a fractional rotated position, an opaque
   trapezoidal branch twice: as two `Draw.triangle`s sharing a diagonal,
   and as one tapered `Draw.line`. A reference-renderer unit test finds a
   pixel on the triangles' diagonal, at least a pixel inside the shape,
   that is not the fill color, and no such pixel inside the tapered line;
   `window_drawn` holds both to the reference on devices, so every pixel at
   least a pixel inside the tapered line is the fill color exactly (`±0`).
5. **Oriented quads lose no pixel.** Programs drawing lines, tapered
   lines, ellipses, rotated rectangles, rotated images and triangles at 64
   angles, sub-pixel offsets and sizes from below a pixel to larger than
   the viewport, under every filter and a rotated camera, agree with the
   reference renderer at all four scales on both devices, including with
   `-DMN_RECORDS_CAP=4`; `bench/draws.sh` times the 400-pixel 45-degree
   lines before and after the oriented quads, and the Outcome records
   both.
6. **Gradients, exact.**
   - `window_drawn` fixtures draw `down`, `right` and `out` on every shape
     that takes them (rectangle, rotated rectangle, circle, ellipse, rotated
     ellipse, line, tapered line, triangle), opaque and translucent, under
     all three filters, at all four scales, in both build modes, on both
     devices, and agree with the reference renderer: opaque covered pixels
     exactly, others within the existing per-draw tolerances; including
     second stops whose four bytes are the bit pattern of a NaN
     (`Color(0, 0, 200, 255)`, `Color(10, 10, 255, 127)`) and of an
     infinity, degenerate boxes (a rectangle of subnormal width, a line
     whose `l` is zero though its ends differ), and pixels where `t` is
     NaN and the first color is painted.
   - A `.frames` program of opaque gradients on every shape under
     `Filter::Crisp`, including a 480-pixel sky, has the same checksums on
     every device, and `frames_are_the_colors_painted` gains them as in
     criterion 3.
   - Reference-renderer unit tests: equal stops paint their color exactly
     at every pixel; `Gradient.out(c, c.with_alpha(0))` and
     `Gradient.out(c, Color(0, 0, 0, 0))` paint the same bytes; the ends
     are the stops; `t`, `tq`, `V` and the bytes match hand-worked values
     for each shape and direction, including a zero-length line and a
     triangle's box.
   - The dither's `M` is the 8×8 Bayer matrix (each 0 to 63 once a block);
     a solid draw, an image and text are not dithered (their pixels are
     those of 0.18.0).
   - `midnight_strict.h` holds exactly the text of `s32_div` and
     `s32_sqrt` in what `midnight emit-wgsl` prints for a strict GPU system
     that divides and takes a square root.
   - Every combination of `-DMN_TEXT`, `-DMN_IMAGES`, `-DMN_GRADIENTS`
     and `-DMN_LIGHT` that a program can have builds and renders, held to
     the reference renderer in `window_drawn` and `window_shown` (programs
     with gradients, light, both, and neither, each with neither, text,
     images, and both).
7. **Continuation records.**
   - A tapered line with a gradient and a triangle with a gradient write 64
     bytes; `draws` lists and counts them once; `draws from N` pages that
     begin or end beside a continuation list the right draws.
   - With `z:` (CPU), the sort keeps each continuation behind its head;
     with `-DMN_RECORDS_CAP=4` and `=5`, no chunk splits a pair; the
     captures agree with the reference renderer.
   - An independent `every` drawing them runs on all cores (`midnight
     loops`) and gives the same `draws` and captures under
     `MIDNIGHT_THREADS=1`, `8,small`, `8,reverse` and `8,jitter`, and under
     ThreadSanitizer (`MIDNIGHT_TEST_TSAN=1`).
   - A GPU render system and a strict GPU render system drawing every new
     form (with branches that skip some draws) give, on the device and on
     the CPU (`MIDNIGHT_GPU=off` and `strict-cpu`), the same `draws` as the
     same block in an ordinary render system, with zero downloads
     (`MIDNIGHT_GPU=stats`, `midnight plan`).
8. **Light.**
   - Reference-renderer unit tests: the composite of zero light returns
     every byte; a sum of 1 or more gives 255; over a solid color, a light
     of half a byte step gives the higher byte at exactly 32 pixels of
     each 8×8 block; `docs/srgb.md`'s table holds the nearest floats to the
     formula, increasing.
   - `window_drawn` fixtures with light, held to the reference renderer
     with one unit of tolerance per covering light draw: a light over each
     filter; lights in two layers with an opaque draw between; a light in a
     plain and in a strict GPU render system; a light layer under a camera
     and with `View.fit` letterbox bars (the bars stay exact); 300 light
     circles covering one pixel; light past full white; a light system
     followed in the same layer by an opaque system (the light lies on
     top); a full-white light circle of radius 1,000 pixels over black
     under `Filter::Smooth`, captured at 2,048 by 2,048 pixels (its smoothed
     rim is where strict coverage matters); and a lit layer of at least 12
     light records captured with `-DMN_RECORDS_CAP=4`, so the record
     buffer fills inside the light pass. Every pixel no light draw covers
     agrees with the reference renderer within the tolerance it has
     without the light systems, and the composite writes none of them.
   - `tests/run` and `tests/fail` programs for `blend: Blend::Over` (its C
     is that of the same program without the clause), a named constant
     holding `Blend::Add` in the clause (a light system), a light system
     whose `when:` is false (the capture equals the same program without
     it), a light system in a layer where another system draws with `z:`
     (its `.draws` lists the light draws at `z: 0.0`), a GPU light render
     system's `draws` under `MIDNIGHT_GPU=off`, and a light system's `z:`,
     `Draw.text` and `Draw.image` reached through a helper `def`.
   - `light_stats`: `tests/run/light_stats.12am`, whose light systems each
     have a `layer:` no other system has, gives with `MIDNIGHT_GPU=stats`
     exactly the `stats` lines of the same program with its `blend:`
     clauses removed, in both build modes; and a `.stats` file holds a
     program whose light system lies between two systems of the same view
     state (two uploads more than without `blend:`), the same on every
     device.
   - `window_shown` includes a lit program, held to the reference renderer
     inside the private compositor.
9. **`draws` text and JSON.** `.draws` files and `tests/json_lines` cover
   every gradient direction, `Draw.ellipse` with and without `angle:` and
   `z:`, `end_width:` with `z:`, and `View.state(…, blend: Blend::Add)`
   and the return to `Blend::Over` across `draws from N` pages; each text
   rebuilds from its JSON and back. `query` and `resource` print gradients
   in both forms.
10. **Diagnostics.** `tests/fail` has a program for every row of
    [Diagnostics](#diagnostics), each with its expected `.err`.
11. **The tree.** `examples/tree.12am` checks clean, runs headless with its
    commands, and every capture agrees with the reference renderer at all
    four scales, in both build modes, on `llvmpipe` and on a hardware GPU;
    its `.draws` and `.out` match; and a person looking at its captures sees
    no seam along a branch, no band in the sky and no ring around the sun.
12. **Documentation and version.** `docs/language.md` is Midnight 0.19 with
    the changes listed above; `docs/srgb.md` exists and is named in
    `AGENTS.md`; `docs/json.md`, `docs/testing.md`, `docs/building.md`,
    `README.md`, `AGENTS.md` and `flake.nix` are updated;
    `skills/midnight/SKILL.md` is at most 150 lines; `tests/COVERAGE.md` maps every new construct, diagnostic and
    bound to its tests; `Cargo.toml` and `Cargo.lock` are `0.19.0`.
13. **Benchmarks.** `bench/draws.sh` has the new cases; the reference's
    tables have their rows; the Outcome records every existing row of
    "What a draw costs" before and after on the same machine.
14. **Full verification.** `cargo test`, `cargo test --test harness`,
    `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`,
    `nix flake check` (including the GPU checks on `llvmpipe`, ThreadSanitizer
    and the windows), `nix run .#gpu-test` and `nix run .#window-test` pass;
    `nix run .#eval -- self-test` passes. No eval runs.

## Outcome

Implemented in Midnight **0.19.0** (JSON `format` stays `3`).

### What was built

- **Color helpers and `round`.** `c.scale(f)`, `Color.lerp(a, b, t)` and
  `c.with_alpha(a)` in the checker, in C (`static inline` under "Numbers"
  in `midnight_rt.h`, so pieces call them), in constants and defaults, and
  in the GPU IR (plain and strict helpers), with their known-name and type
  errors. "Numbers" states the tie rule of `x.round`.
- **Tapered lines and ellipses.** `Draw.line(…, end_width: w)` and
  `Draw.ellipse(x, y, rx, ry, color)` with `angle:` and `z:` through
  parser, checker, TIR, C and GPU emit; kinds 10 to 12; the exact
  `Filter::Crisp` tests in `fs` and the reference renderer; the smoothed
  coverage in `fs_smooth` and the reference renderer; oriented
  quadrilaterals with a 1.5-pixel margin for lines, tapered lines,
  ellipses, rotated rectangles and images and triangles.
- **Gradients and the dither.** The built-in plain value `Gradient`
  (hidden fields, three constructors, `==`, `to_s`, JSON), accepted in the
  color slot of the five shapes in ordinary code, split loops and GPU
  blocks; the paint bits and the second stop in the record; continuation
  records through every reader (the list, the `z:` sort, pieces,
  `records_send`, GPU blocks with two slots a statement, `draws`);
  `Capabilities.gradients`, `-DMN_GRADIENTS` and `midnight_strict.h`
  printed from the IR of strict GPU systems; coverage times paint in the
  2D shader, with the exact paint and the 8×8 ordered dither.
- **Light.** The built-in enum `Blend`, the `blend:` clause and its
  constant rule, the light-system errors reaching through `def`s,
  `MnViewState.blend`, `mn_window_render_blend`, `Capabilities.light`,
  `-DMN_LIGHT`, `docs/srgb.md` (the decode table at 64 bits, rounded once)
  and `midnight_srgb.h` made from it, `LIGHT_WGSL` with its strict smoothed
  coverage, the light target, the copy of the frame and the composite, in
  the per-layer order of work; `draws` state lines and JSON `blend`.
- **The tree.** `examples/tree.12am` (`.drive`, `.draws`, `.out`): 255
  branches, each a damped spring whose pose is carried out from the trunk
  one depth at a time, 1,024 leaves, and a wind of two slow sines and
  random gusts that die away; a `Gradient.down` sky, ground and hills (the
  far hill blended toward the sky with `Color.lerp`), the sun's glow as one
  `Gradient.out` circle in a light system, the shadow as a `Gradient.out`
  ellipse leaning with the wind, one tapered line a branch shaded with
  `Gradient.out(bark.scale(1.25), bark.scale(0.7))`, leaves as turned
  ellipses lit with `leaf.tint.scale(lit)` and sorted by `z: -lit`, and a
  second light system in which the most sunlit leaves glow, under
  `View.fit(480, 270)` and `Filter::Smooth`. Its commands take a `draws`
  and a `capture` at the first tick, at tick 120, at tick 120 with
  `render 0.5` and nine ticks into a gust, and list a page of its leaves
  and glows. `midnight loops` puts `sway`, `place_leaves` and the three
  render loops on cores; `propagate`, which reads a parent's pose while
  writing poses, stays on one core.
- **Benchmarks.** `bench/draw_paint.12am` and `bench/draw_light.12am`,
  and their sections of `bench/draws.sh`, beside the 45-degree lines of
  `bench/draw_lines.12am`.
- **Documentation.** `docs/language.md` is Midnight 0.19 (it grew by
  about 460 lines, where the design estimated 200: the box and line
  formulas of a gradient, the exact paint, the dither, the light step and
  the tests of the two shapes are given in full); `docs/srgb.md`,
  `docs/json.md`, `docs/testing.md`, `docs/building.md`, `README.md`,
  `AGENTS.md`, `bench/README.md`, `skills/midnight/SKILL.md` (150 lines)
  and `tests/COVERAGE.md`. `Cargo.toml` and `Cargo.lock` are `0.19.0`.

### Acceptance criteria

1. **Nothing changes for programs that use none of this spec.** `midnight
   emit-c` and `midnight emit-wgsl` of every `.12am` file of `tests/` and
   `examples/` at 0.18.0, run on 0.18.0's own copies of the files, from a
   build of `18e6904` and from a build of 0.19.0, standard output, standard
   error and status, with the version the generated C carries set aside:
   of 2,116 outputs, the 4 that differ are the diagnostics of
   `tests/fail/color_hex_calls.12am` (its label names
   `Color.lerp(a, b, t)`) and of 0.18.0's
   `tests/fail/draw_unknown_member.12am` (whose `Draw.ellipse` line is now
   a known statement), each from `emit-c` and `emit-wgsl`; every program
   that compiles emits 0.18.0's C and WGSL byte for byte. Of the expected
   files of 0.18.0, only `tests/fail/draw_unknown_member.12am` and `.err`
   (`Draw.oval`) and `tests/fail/color_hex_calls.err` (the label names
   `Color.lerp(a, b, t)`) changed. `only_gradients_and_light_build_with_their_headers`
   checks the builds of a program with neither capability, one with
   gradients and one with light. `window_frames` checksums and
   `window_drawn` agreement of every 0.18.0 program are unchanged on
   `llvmpipe`, a discrete GPU and an integrated GPU, with the oriented
   quads in place.
2. **Color helpers and `round`.** `tests/run/color_helpers` (ties,
   clamping, NaN and infinite factors, extrapolation, alpha kept, constants,
   field and resource defaults, a split loop under every
   `thread_programs` setting) and `tests/run/color_helpers_gpu` (a plain
   and a strict GPU system, on the device and with `strict-cpu`; strict
   bytes those of the CPU, plain ties exact and other plain bytes within
   one of the strict ones; its `.stats` holds the waits of the same block
   with every helper replaced by a copy). `x.round` and `x.round(digits)`
   at `0.5`, `1.5`, `2.5`, `-0.5`, `-2.5` in both.
3. **Tapered lines and ellipses.** `taper_ellipse` and `oriented_quads`
   agree with the reference renderer at all four scales, in both build
   modes, on `llvmpipe`, a discrete GPU and an integrated GPU, every
   opaque `Filter::Crisp` pixel exactly; `taper_frames` has the same
   checksums on every device and in `frames_are_the_colors_painted`. A
   line without `end_width:` emits 0.18.0's C and WGSL (criterion 1).
4. **No seam.** `a_tapered_line_has_no_seam` finds a pixel of the
   triangles' diagonal that is not the fill color and none inside the
   tapered line of `tests/run/taper_seam`, which `window_drawn` holds to
   the reference on devices.
5. **Oriented quads lose no pixel.** `oriented_quads` in `window_drawn`
   and `window_records_cap_keeps_oriented_quads`; the 45-degree lines
   below.
6. **Gradients, exact.** `gradients` (every shape and direction, opaque
   and translucent, every filter, NaN and infinity bit patterns as second
   stops, degenerate boxes, NaN `t`) in `window_drawn`; `gradient_frames`
   (a 480-pixel sky among them) with the same checksums on every device
   and in `frames_are_the_colors_painted`; the reference renderer's unit
   tests of equal and clear stops, the ends, `t`, `tq`, `V` and the bytes
   by hand, and the Bayer matrix; the strict header's text checked against
   `emit-wgsl`; all sixteen combinations of `MN_TEXT`, `MN_IMAGES`,
   `MN_GRADIENTS` and `MN_LIGHT` that programs reach, in `window_drawn` and
   `window_shown`.
7. **Continuation records.** `gradient_records` (`.draws` with pages that
   begin and end beside a continuation, `.split`, GPU and strict GPU
   blocks with branches, the same `draws` on the device and on the CPU),
   `gradient_gpu_stats` (no transfer), `window_records_cap_keeps_continuations`
   (caps 4 and 5), and the `z:` sort in `gradients`. The split loops run
   under every setting of `thread_programs` (`1`, `4`, `3,small`,
   `7,small,reverse`, `64,small,jitter`, `2,small,awake`) and under
   ThreadSanitizer, which cover what `8,small`, `8,reverse` and `8,jitter`
   name.
8. **Light.** The reference renderer's unit tests of the decode table, the
   encode rule (zero light, a sum of 1 or more, half a step at 32 pixels
   of each 8×8 block), the light of a draw, the layer's end and strict
   coverage; `light`, `light_view`, `light_gpu`, `light_z`, `light_rim`
   (2,048 by 2,048) and `window_records_cap_keeps_light` in `window_drawn`,
   with one unit of tolerance per covering light draw; `blend_over` and
   `blend_over_is_no_clause`, the named constant and the `when: false`
   light system of `light`, `light_z`'s `.draws` at `z: 0.0`, `light_gpu`'s
   `.draws` under `MIDNIGHT_GPU=off`, `fail/light_draws`; `light_stats`
   (no uploads of its own; two more where a light system splits a span,
   the same on every device); `window_shown` includes the lit programs.
9. **`draws` text and JSON.** The `.draws` files of `gradients`,
   `taper_ellipse`, `light`, `light_z` and `examples/tree`, and the
   `tests/json_lines` unit tests, rebuild each text from its JSON and back;
   `gradient_values` prints gradients in `query` and `resource` in both
   forms.
10. **Diagnostics.** Every row has a `tests/fail` program (see
    `tests/COVERAGE.md`), the clause names of other toolkits also in the
    parser's unit tests.
11. **The tree.** It checks clean, runs headless with its commands, its
    `.draws` and `.out` match, and every capture agrees with the reference
    renderer at all four scales, in both build modes, on `llvmpipe`, a
    discrete GPU and an integrated GPU. Its captures show branches without
    seams, a sky without bands and a sun without rings.
12. **Documentation and version.** As listed above.
13. **Benchmarks.** Below.
14. **Full verification.** `cargo fmt --check` and `cargo clippy
    --all-targets -- -D warnings` are clean. `cargo test` passes 494 unit
    tests, 5 of the second binary, 97 of the evals' harness and 181 of the
    suite, the same with `MIDNIGHT_TEST_GPU=software` (`window_drawn`: 432
    runs of 54 programs, 664 captures; `window_frames`: 6 programs, 538
    captures; `gpu_programs`: 135 programs) and with
    `MIDNIGHT_TEST_GPU=hardware` on a discrete GPU; the drawing, frame,
    GPU-program, stats and records-cap tests pass on an integrated GPU too.
    `MIDNIGHT_TEST_TSAN=1` runs 194 programs with no report.
    `tests/window/test.sh`, `nix run .#gpu-test`, `nix run .#window-test`
    and `nix run .#eval -- self-test` pass, and `nix flake check` passes
    every check (`window_keeps_time`, whose limit is 2.3 seconds, once took
    2.6 seconds for its program of ten thousand shapes while the GPU and
    ThreadSanitizer checks ran beside it, and passed when run again). No
    eval ran.

### Benchmarks

What a frame of 1920 by 1080 adds to a tick, from `bench/draws.sh` on the
three devices of the reference's tables (a discrete GPU, an integrated GPU
and `llvmpipe`), before (0.18 with the color helpers) and after this spec,
in milliseconds:

The rows of "What a draw costs" that 0.18 had (drawn by an `every` of a
`render system`), before → after:

| Row | Discrete GPU | Integrated GPU | `llvmpipe` |
| --- | --- | --- | --- |
| no shapes | 0.150 → 0.152 | 0.181 → 0.188 | 0.877 → 0.861 |
| 10,000 shapes | 0.186 → 0.186 | 1.477 → 1.360 | 5.202 → 5.448 |
| 100,000 shapes | 0.357 → 0.350 | 12.209 → 11.076 | 41.297 → 44.271 |
| 1,000,000 shapes | 4.799 → 4.615 | 118.196 → 107.198 | 355.569 → 380.228 |
| 1,000,000 shapes, GPU block | 2.316 → 2.309 | 130.391 → 123.298 | 588.929 → 639.435 |
| no text | 0.152 → 0.151 | 0.192 → 0.199 | 0.868 → 0.870 |
| 10,000 characters | 0.179 → 0.180 | 1.757 → 1.838 | 5.558 → 5.657 |
| 100,000 characters | 0.373 → 0.373 | 15.591 → 16.425 | 42.022 → 43.025 |
| no images | 0.151 → 0.152 | 0.202 → 0.187 | 0.876 → 0.870 |
| 10,000 images | 0.206 → 0.206 | 4.139 → 4.177 | 7.104 → 7.149 |
| 100,000 images | 0.532 → 0.536 | 38.335 → 38.709 | 54.110 → 55.174 |
| 1,000,000 images | 4.626 → 4.760 | 377.968 → 381.500 | 404.795 → 411.022 |
| 1,000,000 images, GPU block | 3.113 → 3.169 | 376.887 → 380.455 | 397.881 → 410.249 |
| 10,000 images over a full-frame image | 0.217 → 0.218 | 6.128 → 6.175 | 8.552 → 8.559 |
| 10,000 rotated rectangles | 0.192 → 0.189 | 2.185 → 1.788 | 6.550 → 6.498 |
| 100,000 rotated rectangles | 0.409 → 0.390 | 19.368 → 15.278 | 50.904 → 51.301 |
| 1,000,000 rotated rectangles | 4.417 → 4.830 | 188.812 → 149.128 | 435.660 → 445.198 |
| 10,000 rotated images | 0.226 → 0.213 | 6.979 → 5.426 | 9.372 → 8.510 |
| 100,000 rotated images | 0.719 → 0.628 | 66.492 → 51.108 | 69.601 → 65.932 |
| 1,000,000 rotated images | 5.700 → 4.925 | 659.508 → 505.016 | 519.462 → 509.566 |
| 10,000 lines of 400 pixels at 45 degrees | 2.005 → 0.351 | 267.958 → 25.486 | 153.605 → 26.158 |

The oriented quadrilaterals make the 45-degree lines 5.7, 10.5 and 5.9
times faster, and rotated rectangles and images up to a quarter faster
on the integrated GPU. Frames of many small shapes cost `llvmpipe` up to
7% more, and a GPU block's unused records up to 9% more, where the vertex
stage places the four corners of a turned box for lines and triangles; a
million rotated rectangles cost the discrete GPU 9% more; the other rows
are within a few percent of their times before.

The new rows:

| Row | Discrete GPU | Integrated GPU | `llvmpipe` |
| --- | --- | --- | --- |
| 10,000 turned ellipses | 0.183 | 1.244 | 6.000 |
| 100,000 turned ellipses | 0.342 | 9.885 | 48.691 |
| 10,000 tapered lines | 0.181 | 1.323 | 5.469 |
| 100,000 tapered lines | 0.336 | 10.479 | 43.939 |
| 10,000 rectangles, `Gradient.down` | 0.221 | 8.121 | 9.641 |
| 100,000 rectangles, `Gradient.down` | 0.701 | 78.240 | 68.662 |
| 10,000 rectangles, `Gradient.out` | 0.229 | 9.812 | 10.544 |
| 100,000 rectangles, `Gradient.out` | 0.781 | 94.829 | 76.766 |
| 10,000 tapered lines, `Gradient.out` (64-byte records) | 0.233 | 7.048 | 9.397 |
| 1,000,000 circles, `Gradient.out`, GPU block | 5.362 | 920.226 | 561.507 |
| 1,000,000 circles, `Gradient.out`, ordinary | 6.223 | 921.174 | 565.879 |
| 1,000 circles laid over, `Filter::Crisp` | 0.169 | 1.397 | 2.376 |
| 1,000 light circles, `Filter::Crisp` | 0.199 | 3.372 | 4.813 |
| 1,000 circles laid over, `Filter::Smooth` | 0.169 | 1.776 | 2.769 |
| 1,000 light circles, `Filter::Smooth` | 0.231 | 10.671 | 9.014 |
| one full-frame rectangle laid over | 0.164 | 0.893 | 1.494 |
| one full-frame light rectangle | 0.200 | 3.972 | 5.254 |

Light under `Filter::Smooth` costs what the design estimated, several
times the same smoothed shapes laid over, on the integrated GPU and
`llvmpipe`; the discrete GPU hides it. The reference's tables hold these
rows, rounded.

### Readings of the design

Where the design left a choice, or its literal text and the code part, the
reference describes what the code does:

- **Color helpers.** A known name written on a value says "unknown method"
  even without parentheses (`c.lighter`); the labels use the design's
  templates (`c`, `f`, `a`), not the receiver's text. `c * x` takes the
  `scale` label for any right operand; `c / d` and `c % d` keep the label
  they had, and `f * c` keeps "expected a number". "Rounded" in C is a
  truncation and a step up at `>= 0.5`, equal to `round` on the values it
  sees, so `midnight_rt.h` needs no `math.h`. Plain GPU blocks are tested
  with finite factors (a plain block may give any result for comparisons
  with NaN); NaN and infinities are tested strict and on the CPU.
- **Barriers that compose.** The barrier `mul`, `add` and `sub` of
  `SHAPE_WGSL` XOR their results with `mn_z[0] ^ mn_z[1]`, so that nesting
  two (`add(mul(a, b), c)`) cannot cancel the barrier and let a compiler
  fuse an FMA; this holds the camera inverse of `fs` and every strict step
  that builds on them.
- **The tapered line's smoothed coverage** is written in the line's form
  `clamp(min(0.5, -g) + min(0.5, g + 2 * r), 0, 1)`: the same function as
  `min(g + 0.5, 0) - max(g - 0.5, -2r)`, but exactly 1 deep inside, so an
  opaque interior pixel stays `±0`.
- **The tapered line's test along a long line.** `A * C < B * B` is of
  degree four, and its rounding grows with the distance along the line:
  more than about `3000 * sqrt(2r + 1)` draw units from the first end, a
  pixel more than a pixel outside can test inside. Device and reference
  compute the same test, but the oriented quad and the reference's upright
  bounds then hold different such pixels. The reference states it beside
  the overflow of the products of degree four; the fixtures stay within
  ±3000.
- **`end:`** is a keyword; a call argument may be named `end:`, so that
  `Draw.line(…, end: w)` gets its known-name error.
- **Ellipse forms.** `Draw.ellipse` with six positional arguments gets the
  rectangle's "takes its angle by name" error; `Ellipse(…)` and
  `draw_ellipse` name `Draw.ellipse`.
- **Oriented quads.** A rotated rectangle or image whose angle is zero or
  subnormal keeps its upright box; a tapered line whose ends are one point
  and a triangle with no area (by the quad's own arithmetic) use the
  upright box. Corners are checked per vertex for finiteness and for lying
  within 65,536 pixels of the viewport, all four deciding alike. The vertex
  test of a NaN among an ellipse's numbers covers `n[0]` to `n[4]`.
- **A gradient's text and JSON** are generated for each program in
  `src/emit/types.rs`, as every record's are, instead of by runtime
  functions `mn_sb_gradient` and `mn_json_gradient`. A member of a
  gradient that is not one of its fields is
  ``unknown field or method `x` for `Gradient` ``; the hidden fields give
  ``unknown field `from` for `Gradient` ``.
- **`midnight_strict.h` and `midnight_srgb.h`** are text the compiler
  makes, as `midnight_font.h` is, so they are not entries of the runtime's
  static table: their text joins the runtime key's hash and is written
  into the cache's sources folder, or beside the build without a cache.
- **The paint step** computes `t` in one WGSL function (`g_t`) from the
  record, the strict Crisp point (`crisp_pt`, the steps of `fs`) and the
  turn, called after coverage from `fs` and `fs_smooth`; the coverage cases
  stay as they were, and one step reads the paint words.
- **The second record of an instance.** Every GPU block that draws, in a
  program with gradients, keeps the spare record, and the renderer binds
  vertex buffer 1 one record further on for every span; the CPU buffer
  likewise. A records cap below 2 is an `#error` under `MN_GRADIENTS`.
  The masking of the kind word, and the vertex NaN test that leaves out a
  second stop in `n[5]`, are in every program's shader; the paint step,
  the second vertex buffer and its attribute exist only under
  `MN_GRADIENTS`, and a program without gradients keeps its generated C
  and WGSL.
- **The `z:` sort** gives a continuation its head's key, skips
  continuation records (known by their kind) and moves each with its head.
- **`min` and `max`** of a triangle's box, and `max(h1, h2)` of a line
  whose `l` is zero, are selects on `<` (the first of equal values),
  mirrored by the reference with subnormals flushed.
- **`blend:`** accepts `Blend::Over`, `Blend::Add` or a constant that holds
  one through any chain of constants; any other expression of type `Blend`
  is `` `blend:` takes a constant ``, and one of another type gets the
  ordinary type error. `Blend` is put into a program when the source names
  it or writes a `blend:` clause, after the other built-ins, and its
  typedef is emitted only when a value has its type, so a clause-only
  `blend: Blend::Over` leaves the C alone. `tir::SystemClauseKind::Blend`
  exists for the checker's messages; the value is `tir::System.blend` and
  never enters the clauses that run. The parser's empty clause is
  "expected a blend expression after `blend:`".
- **Light-system errors** are one per offending draw, with a note naming
  the first light system that reaches it, in the form of the existing
  notes ("light system `glow` calls `mark` here", "… reaches `label` from
  here, through `labels`"); `z:` is marked at its value.
- **The light module** shares `SHAPE_WGSL` as text through named pieces
  joined at run time; the shape module's text is byte for byte what it
  was for all sixteen combinations of `MN_TEXT`, `MN_IMAGES`,
  `MN_GRADIENTS` and `MN_LIGHT`. The paint step is shared only under
  `MN_GRADIENTS`; a light build without gradients paints the color. Light
  draws' smoothed coverage writes `min`, `max`, `abs` and the limit to
  0..1 as selects on `<` and a bit mask. `light_out` and the composite use
  the barrier helpers without flushing subnormals (a subnormal light is
  below a half float's resolution). `lo` is found by an 8-step binary
  search over the table. The light target is cleared with the frame
  pass's clear; its alpha is never read. A light target or copy the device
  cannot make stops the program with "can't make a light target of WxH
  pixels" or "can't make a copy of a frame of WxH pixels".
- **Tests.** The uploads of `tests/run/light_split.12am` are held in
  `light_split.captured.stats` by `light_stats`, which runs with captures
  (the `.stats` harness blanks them, so no frame renders there). The light
  system whose `when:` is false is part of `tests/run/light.12am`, whose
  capture agrees with the reference exactly where no light covers.
  `tests/fail/window_builtin_gradient` and `window_builtin_blend` hold the
  two reserved names.
- **The cost tables** this spec adds to the reference name their devices
  generically ("a discrete GPU", "an integrated GPU", `llvmpipe`), the same
  three as the tables before them.
