# 0019 — The view

- **Status:** implemented
- **Depends on:** 0017

## Goal

In Midnight 0.17, every `Draw.*` statement draws directly in raw window points
from `(0, 0)` at the top left, with hard binary edges, fixed source-order
layering, and a window that is always resizable. Real 2D games immediately hit
five walls:

- **Resizing and tiling window managers.** Opening a `320×200` game on a tiling
  window manager or a resized desktop stretches the window to fill its tile,
  forcing every program to hand-roll integer scaling, centering offsets, and
  per-draw coordinate math (as `examples/catch.12am` and `examples/drift.12am`
  currently do).
- **No 2D camera.** Panning, zooming, and camera rotation (including trauma
  shake) must be manually applied to every draw call, cannot compose
  automatically with `gpu render system` draws in VRAM, and require hand-rolled
  inverse transforms for `Mouse.x`/`Mouse.y` and `MousePressed` clicks.
- **No layers or Y-sorting.** Draw order is strictly source order across render
  systems and unspecified ECS visiting order inside an `every` loop (which
  shifts whenever an entity despawns), making multi-file layering and top-down
  Y-sorting across archetypes impossible without copying entities into CPU
  lists and sorting them by hand.
- **Hard-edged aliasing under zoom, rotation, and fractional HiDPI.** Non-integer
  display scales (`1.25×`, `1.5×`), smooth camera zoom, and rotated shapes or
  pixel art show jagged edges and shimmering texels.
- **Always-resizable windows.** Small fixed-aspect games cannot ask the desktop
  or tiling window manager to float them at their requested size.

After this spec, a Midnight program controls **the view** cleanly from top-level
setup and render-system headers while keeping simulation bit-exact and GPU
render systems zero-transfer:

```ruby
WHITE = Color.hex("#ffffff")
WORLD = 0
HUD   = 10

resource Cam
  x: Float = 160.0
  y: Float = 100.0
  prev_x: Float = 160.0
  prev_y: Float = 100.0
  zoom: Float = 1.5
end

def sim_cam -> Camera2D
  Camera2D(x: Cam.x, y: Cam.y, zoom: Cam.zoom)
end

def render_cam -> Camera2D
  Camera2D(
    x: Math.lerp(Cam.prev_x, Cam.x, Time.alpha),
    y: Math.lerp(Cam.prev_y, Cam.y, Time.alpha),
    zoom: Cam.zoom
  )
end

system aim
  cam = sim_cam
  on MousePressed do |click|
    wx = cam.world_x(click.x, click.y)
    wy = cam.world_y(click.x, click.y)
    spawn Marker(wx, wy)
  end
end

render system draw_world, layer: WORLD, camera: render_cam
  every Tree do |t|
    Draw.image(t.x - 8, t.y - 16, TREE, 2, WHITE, z: t.y)
  end
  every Car do |c|
    rx = Math.lerp(c.prev_x, c.x, Time.alpha)
    ry = Math.lerp(c.prev_y, c.y, Time.alpha)
    rh = Math.lerp_angle(c.prev_heading, c.heading, Time.alpha)
    Draw.image(rx - CAR.width, ry - CAR.height, CAR, 2, c.tint, angle: rh, z: ry)
  end
end

render system draw_hud, layer: HUD, filter: Filter::Crisp
  Draw.text(8, 8, "SCORE #{Score.points}", 24, WHITE)
end

Window.background = Color.hex("#22582c")
View.expand(320, 200)
View.filter = Filter::Pixel
Window.open("Drift", 640, 400, resizable: false)
World.run
```

Five orthogonal pieces fit together as one design:

1. **Optional fixed window size (`resizable: false`).** `Window.open` accepts an
   optional trailing `resizable: Bool` (default `true`), and `Window.resizable?`
   reports it. When `false`, the runtime omits `SDL_WINDOW_RESIZABLE`, causing
   Wayland (`xdg_toplevel` `min_size == max_size`), X11 (`WM_NORMAL_HINTS`), and
   macOS (`NSWindow`) desktops—including tiling window managers—to float the
   window at its requested size while still handling compositor overrides and
   HiDPI gracefully.
2. **Logical view scaling (`View` resource) and unified `Mouse` space.**
   `View.fit(w, h)`, `View.integer(w, h)` (physical-pixel integer multiples with
   integer physical-pixel centering and fractional `fit` fallback below `1×`),
   `View.expand(w, h)` (aspect-preserving, zero bars, `(0, 0)` at top left), and
   `View.reset` (window-native default) define how the logical view maps onto
   the framebuffer. `View.letterbox` (`Color`, default black) colors bars
   separately from `Window.background`. `View.width`, `View.height`, and
   `View.scale` expose the active logical geometry. `Mouse.x`, `Mouse.y`,
   `MousePressed.x/y`, and `MouseReleased.x/y` map automatically into logical
   `View` space (unclamped in letterbox bars), and `Mouse.inside?` checks active
   `View` bounds.
3. **First-class 2D camera (`Camera2D`).** Built-in plain value struct
   `Camera2D(x: Float = 0.0, y: Float = 0.0, zoom: Float = 1.0, angle: Float =
   0.0)` with center anchor, `zoom > 1.0` magnification, clockwise radians in
   y-down space, and exact 64-bit `world_x`/`world_y` and `view_x`/`view_y`
   coordinate conversions. Attached via `camera: EXPR` on render systems (which
   runs on the CPU in 64-bit Midnight and may read `Time.alpha`), so 144 Hz
   camera interpolation is explicit, HUD systems omit `camera:` by default, and
   `gpu render system`s write untouched world-space VRAM draws.
4. **Coarse layers (`layer:`) and per-draw sorting (`z:`).** Render systems
   accept optional CPU-evaluated `layer: Int` (default `0`, ascending, ties
   broken by source order), keeping `MnDraw` at 32 bytes and GPU spans resident
   in VRAM. Every `Draw.*` statement in a CPU `render system` accepts optional
   trailing `z: Float` (stored as `Float32`, ascending, stably sorted within its
   layer by emission order using a 4-pass stable LSD radix sort over an opt-in
   sidecar key array), giving instant Y-sorting (`z: e.y`) and composite
   multi-part grouping (`z: foot_y`) while keeping split loops parallel and
   unsorted GPU spans zero-download.
5. **2D analytic anti-aliasing and premultiplied sprite/text filtering
   (`Filter`).** Built-in enum `Filter` (`Filter::Crisp` default,
   `Filter::Pixel`, `Filter::Smooth`), configured globally via `View.filter` and
   optionally overridden per render system via `filter: EXPR`. Runs in
   `SHAPE_WGSL` at `sampleCount = 1` using direct pixel-space analytic coverage
   (no `fwidth()`, sub-pixel energy-conserving) and register-premultiplied 2×2
   storage-buffer sampling (zero sprite-sheet cell bleeding, zero dark halos,
   decoupled 1-pixel outer silhouette AA), with `Filter::Crisp` remaining 100%
   bit-identical to Midnight 0.17.

### How this serves the principles

- **Agents write, people review.** Render-system headers (`layer:`, `camera:`,
  `filter:`, `when:`) put the entire frame structure at the top of each system
  in plain sight, with zero hidden global camera state, zero unpaired
  `begin`/`end` calls that can leak into HUDs, zero new reserved keywords, and
  one obvious way across CPU and GPU render systems.
- **The domain is in the language.** The compiler checks camera/layer/filter
  types and read-only render purity statically, tracks `Time.alpha` reads inside
  `camera:`/`layer:`/`filter:` headers so decoupled `World.run` never skips
  interpolated camera frames, keeps `gpu render system` draws on device with
  zero shader boilerplate, and switches views inside one GPU render pass via
  dynamic uniform offsets and hardware scissor rects.
- **Fast by construction.** `MnDraw` stays strictly 32 bytes; unused layers,
  cameras, sorting, and smoothing add zero bytes and zero extra GPU passes;
  100,000-entity `gpu render system`s keep zero CPU–GPU downloads; CPU `z:`
  sorting runs in linear time ($O(N)$ radix sort) and stays parallel across
  cores in split `every` loops; analytic AA runs at `sampleCount = 1` with no
  4× MSAA VRAM or resolve overhead.
- **Observable and repeatable.** Simulation state, `View.*`, `Mouse.*`,
  `Camera2D` conversions, and `draws` text/JSON (printed in final painter's
  order) remain 100% deterministic across machines, thread counts, and refresh
  rates. Default frames are byte-for-byte identical to Midnight 0.17, JSON stays
  at `format: 3`, `Filter::Crisp` and opaque interiors remain exact (`±0`), and
  smoothed partial-coverage/filtered edges have an explicit, tight `±2` pixel
  bound checked by the CPU reference renderer.
- **Errors teach.** Invalid options, missing commas before or between system
  header clauses, view/layer/camera/filter clauses on simulation systems, `z:`
  in a `gpu render system`, zero/negative camera `zoom` in coordinate
  conversions, and common toolkit aliases (`Camera`, `Camera2d`, `View.size`,
  `Draw.layer`, `Draw.camera`, `smooth:`, `depth:`, `order:`) each produce
  one-line diagnostics naming what to write instead.
- **Grown by building things in it.** Directly eliminates the manual scaling
  workarounds in `examples/catch.12am` and `examples/drift.12am`, makes top-down
  Y-sorting and smooth camera tracking first-class, and lays the exact render
  foundation for visual quality (gradients, linear/HDR lighting, 2D tree in the
  wind) and 3D (`Camera3D` + 2D HUD overlay).

Two tensions are weighed and answered: adding `View`, `Camera2D`, `Filter`,
system header clauses, and `z:` grows `docs/language.md` and reserves three
built-in type/resource names, and requiring a leading comma before every system
header clause (`system name, when: ...`) updates pre-0.18 `system name when:
...` headers. No new keywords are reserved, `Camera2D` and `Filter` remain plain
values without forcing a window, the uniform `, key: expr` clause syntax matches
`every Position, with: Player` with a one-line parser diagnostic pointing
directly to the leading comma, and `skills/midnight/SKILL.md` stays within its
150-line cap by condensing redundant phrasing.

## Scope

- Optional trailing `resizable: Bool` (default `true`) on `Window.open`,
  read-only `Window.resizable?`, SDL 3 `SDL_WINDOW_RESIZABLE` flag control,
  `MIDNIGHT_WINDOW=info` (`fixed` / JSON `"resizable": false`), and Sway
  tiling-WM verification.
- Built-in resource `View` (`View.fit(w, h)`, `View.integer(w, h)`,
  `View.expand(w, h)`, `View.reset`, writable `View.letterbox: Color`, writable
  `View.filter: Filter`, read-only `View.width: Float`, `View.height: Float`,
  `View.scale: Float`), refused as built in by `MIDNIGHT_DRIVE` `resource View`.
- Logical `View` coordinate mapping for `Mouse.x`, `Mouse.y`, `MousePressed`,
  `MouseReleased`, and `Mouse.inside?` (while `MIDNIGHT_DRIVE` `mouse move X Y`
  and its bounds validation remain in window points).
- Built-in value struct `Camera2D(x: Float = 0.0, y: Float = 0.0, zoom: Float =
  1.0, angle: Float = 0.0)` with 64-bit `world_x(vx, vy)`, `world_y(vx, vy)`,
  `view_x(wx, wy)`, `view_y(wx, wy)`.
- Built-in enum `Filter` (`Crisp`, `Pixel`, `Smooth`).
- System header clauses (`when: Bool` on any system; `layer: Int`,
  `camera: Camera2D`, `filter: Filter` on `render system`, `gpu render system`,
  and `strict gpu render system`), uniformly introduced and separated by commas
  (`system name, when: ...`, matching `every Position, with: Player`), migrating
  existing `when:` tests and `examples/sparks.12am` and renaming the user
  `resource View` in `tests/run/when_gpu_render_stats.12am`.
- Optional trailing `z: Float` on all six `Draw.*` statements in CPU render
  systems (combinable with `angle:` on `Draw.rect` and `Draw.image`), opt-in
  SoA sidecar key storage, split-loop parallel collection, canonicalized
  `FloatFlip` 4-pass stable LSD radix sort, and zero-download interleaving of
  unsorted GPU spans on a sorted layer.
- Spec 0017 (`midnight tidy`) integration for zero-argument `View.reset()`,
  `Window.resizable?()`, and `View.*()` field calls while keeping `Camera2D()`.
- Single-pass WebGPU 2D renderer upgrade in `runtime/midnight_render_2d.c`:
  dynamic uniform buffer offsets (`hasDynamicOffset = true`), exact integer
  physical-pixel `setScissorRect` letterboxing, `View.letterbox` vs.
  `Window.background` fill, analytic pixel-space shape AA, and premultiplied
  2×2 storage-buffer filtering for `Draw.image` and `Draw.text`.
- Updated `draws` text & JSON (`format: 3`), CPU reference renderer
  (`tests/render/mod.rs`), JSON parity tests (`tests/json_lines/mod.rs`),
  `compare_draws` (`tests/suite.rs`), `src/bin/midnight-eval/` parsers,
  `examples/catch.12am`, `examples/drift.12am`, reference `docs/language.md`
  (Midnight `0.18`), `docs/json.md`, `README.md`, `AGENTS.md`,
  `skills/midnight/SKILL.md` (at most 150 lines), `tests/COVERAGE.md`, and
  `Cargo.toml` (`0.18.0`).

## Non-goals

- Custom sub-viewports or arbitrary scissor rectangles (`viewport:`/`clip:` for
  split-screen, minimaps, or UI scroll boxes).
- Built-in `parallax:` layer properties or infinite tile wrapping (write an
  explicit second `Camera2D` with scaled position).
- Built-in camera behaviors (deadzones, lookahead, spring follow, room bounds,
  trauma shake — all written in plain Midnight code over `Camera2D`).
- Per-draw `z:` sorting inside `gpu render system` / `strict gpu render system`
  (rejected with a compile error; unsorted GPU systems still support `layer:`,
  `camera:`, and `filter:` with zero readback).
- Low-resolution offscreen virtual render targets (`viewport`-style coarse
  pixelation) or post-processing passes.
- Hardware 4× MSAA in 2D (deferred to 3D triangle passes).
- Linear-light / HDR compositing (`RGBA16Float` / `RGBA8UnormSrgb`), storage-buffer
  mipmap pyramids for heavy sprite minification ($d > 2$), custom blend modes,
  gradients, lighting, or glow (Spec 0020).
- `stretch` or `crop`/`overscan` scaling modes, programmatic window resizing or
  fullscreen toggles after `Window.open`, built-in `Vec2`, or `Camera3D`.
- Evals runs (no open design question requires an eval spike; existing harness
  parsers and self-tests stay green).

## Design

### Foundational vs. deferrable choices

**Foundational** (locks in user-facing language syntax, coordinate spaces,
semantics, and runtime/JSON contracts that future specs build on):

1. **Three coordinate spaces and truthful `Window.*`.** `Window.width`,
   `Window.height`, `Window.pixel_width`, and `Window.pixel_height` always
   report real OS window sizes. Logical view coordinates live in `View`
   (`[0..View.width, 0..View.height]`), `Mouse.x/y` and `MousePressed`/`Released`
   live in logical `View` space (unclamped in letterbox bars, `Mouse.inside?`
   checks active `View` bounds), and `MIDNIGHT_DRIVE` `mouse move X Y` stays in
   window points.
2. **Physical-pixel integer scaling with integer centering.** `View.integer(w, h)`
   computes whole-number multiples and centering offsets in physical framebuffer
   pixels (falling back to fractional `fit` below `1×`), keeping pixel art crisp
   at every HiDPI scale (`1.0`, `1.25`, `1.5`, `2.0`) and away from floating-point
   tie boundaries.
3. **`View.letterbox` vs. `Window.background`.** `Window.background` fills the
   active logical view; `View.letterbox` fills the outer letterbox/pillarbox bars.
4. **First-class value `Camera2D` and conventions.** `Camera2D(x, y, zoom, angle)`
   is a plain 64-bit `Float` value struct: `(x, y)` is world center, `zoom > 1.0`
   magnifies, `angle` is clockwise camera rotation in radians (y-down), and
   `world_x`/`world_y`/`view_x`/`view_y` convert between logical `View` space and
   world space in exact 64-bit CPU arithmetic.
5. **Uniform system header clauses (`when:`, `layer:`, `camera:`, `filter:`).**
   No new reserved keywords; every clause is introduced by `,` (matching
   `every Position, with: Player` and allowing line wrapping directly after the
   system name); evaluated on CPU in 64-bit read-only Midnight with `Time.alpha`
   allowed on render systems; identical syntax on CPU and GPU render systems.
6. **Ascending per-draw `z:` with stable emission-order tie-breaking and 32-byte
   `MnDraw`.** Per-draw `z:` sorts ascending within its integer `layer:` (ties
   broken by emission order), while `MnDraw` stays 32 bytes via opt-in sidecar
   keys.
7. **3-mode `Filter` (`Crisp`, `Pixel`, `Smooth`) and bounded pixel determinism.**
   `Filter::Crisp` stays 100% bit-exact (`±0` opaque, `±1` translucent);
   smoothed opaque interior pixels stay `±0`, and partial-coverage/filtered edges
   are bounded to `±2` per draw in `RGBA8Unorm` sRGB-byte compositing.
8. **Backward-compatible `draws` text & JSON `format: 3`.** Default frames are
   byte-for-byte identical to Midnight 0.17; all new JSON fields are optional
   additive members.

**Deferrable** (strictly additive in later specs without breaking any program
written to this spec):

- Custom sub-viewports and scissor clipping (`viewport:` / `clip:` for
  split-screen, minimaps, and UI scrolling) — `MnView` already holds pixel
  scissor bounds and viewport centers.
- Per-draw `z:` inside `gpu render system` via portable multi-pass
  reduce-then-scan WGSL LSD radix sort (identical `z:` syntax).
- `Camera3D` attached via the exact same `camera:` render-system clause,
  compositing 3D depth-buffered passes in `midnight_render_3d.c` beneath 2D HUD
  layers.
- Linear/HDR compositing (`RGBA16Float`), storage-buffer per-cell premultiplied
  mip pyramids for heavy minification ($d > 2$), blend modes, gradients,
  lighting, and low-resolution offscreen `viewport` render targets (Spec 0020+).
- Large-world Relative-To-Eye (RTE) subtraction or chunk-origin shifting using
  `Camera2D`'s 64-bit `(x, y)`.
- Built-in `Vec2` coordinate overloads (`cam.to_world(v)` / `cam.to_view(v)`).
- Programmatic window resize, fullscreen toggle, and `stretch`/`crop` modes.

### What this must not preclude

1. **Visual quality & 2D tree in the wind (Spec 0020):**
   - `midnight_render.c` owns the offscreen color texture (`RGBA8Unorm` today)
     and can upgrade to an HDR linear target (`RGBA16Float`) + tonemap/sRGB
     encode pass without changing `View`, `Camera2D`, `Filter`, `Mouse`, or
     `midnight_window.c`. Spec 0019's `RGBA8Unorm` sRGB-byte compositing is
     isolated in `midnight_render.c` and `tests/render/mod.rs` so Spec 0020 can
     introduce linear/HDR compositing (opt-in or as a versioned mode) without
     changing `Filter` or `View`.
   - `midnight_render_2d.c` owns `texels: array<u32>` and `ImageInfo`, so
     per-cell premultiplied mipmaps can be appended at upload time for heavy
     minification (`d > 2`) with zero `.12am` syntax changes.
   - `MnSpan` / `MnFrame` carry per-view/layer metadata that extends cleanly to
     per-layer blend modes (additive glow/light) and post-processing passes.
   - Keeping all viewport scaling and letterboxing inside `midnight_render.c` /
     `midnight_render_2d.c` (never inside `midnight_window.c`'s 1:1 `BLIT_WGSL`)
     preserves clean insertion of an optional low-resolution virtual buffer
     (`viewport` target) later.
2. **3D & 3D tree in the wind (`Camera3D` + 2D HUD):**
   - `Camera2D` reserves `Camera3D` symmetrically.
   - A future `render system draw_tree, layer: 0, camera: cam3d` dispatches to
     `midnight_render_3d.c` (with `Depth32Float` and optional 4× MSAA) before a
     `render system draw_hud, layer: 100` renders crisp 2D overlays in
     `midnight_render_2d.c` over the same offscreen texture.
3. **GPU-side sorting (`z:` in `gpu render system`):**
   - Keeping `z:` as an opt-in SoA sidecar with canonical `mn_sort_key_bits(f32)`
     allows a future spec to enable `z:` in `gpu render system` using a portable
     multi-pass reduce-then-scan WGSL LSD radix sort (no decoupled lookback,
     deadlock-free across Vulkan, Metal, DX12, and `llvmpipe`) with zero syntax
     or semantic changes.
4. **Split-screen, minimaps, and sub-viewports:**
   - Every GPU view slot in `SHAPE_WGSL` already carries `origin_px`, `vp_lo_px`,
     `vp_hi_px`, and a hardware `setScissorRect`, so adding a sub-viewport rect
     to a camera or render system later requires no shader redesign. Because
     `Camera2D.world_x`/`view_x` assume the full `View` center, sub-viewport
     picking leaves clean room for an additive `Viewport` type or rect-scoped
     conversion methods when sub-viewports are added.
5. **Large worlds and floating origin:**
   - `Camera2D.x` and `Camera2D.y` are 64-bit `Float`, enabling future
     camera-relative (RTE) or chunk-origin rebasing before GPU submission without
     changing `Camera2D` fields or `world_x`/`view_x` semantics.
6. **Built-in `Vec2`:**
   - Scalar `world_x`/`world_y` and `view_x`/`view_y` methods do not claim `Vec2`
     or `Point` (preserving `docs/language.md`'s tutorial `struct Vec2` and
     `examples/flock.12am`'s `component Point`), while leaving room for future
     vector overloads.

---

### Built-in names and window capability

Three built-in names are added to `BUILTIN_NAMES` and cannot be declared by a
program (enum variants may still share the spelling, as with `Color` and `Key`):

| Name | Kind | Gives a program a window? |
| --- | --- | --- |
| `View` | Built-in resource | **Yes** (same as `Window`, `Draw`, `Keyboard`, `Mouse`) |
| `Camera2D` | Built-in value `struct` | **No** (same as `Color`, `Image`, `Sheet`, `Key`, `MouseButton`) |
| `Filter` | Built-in `enum` | **No** (same as `Key`, `MouseButton`) |

- A program that uses `Camera2D` or `Filter` alone (for example in math unit
  tests without opening a window) does not link SDL 3 or `wgpu-native`.
- Naming `View` gives the program a window (linking `MN_WINDOW`). Naming `View`
  without calling `Window.open` compiles cleanly (matching `Window.background`
  and `Window.width`; only `Draw.*` and `render system` require `Window.open`).
- When a program has no window open (including a program that does not name
  `Window` or `View`), `Camera2D` coordinate methods use `half_w = 0.0` and
  `half_h = 0.0`, which remain well-defined and deterministic. Whenever a
  program has a window, `world_x`/`world_y`/`view_x`/`view_y` read the live
  `View.width * 0.5` and `View.height * 0.5`.
- `Camera2D(...)` constructors (with constant arguments) and `Filter::*` variants
  are valid constant expressions (for top-level constants and field defaults).
  `Camera2D` methods (`world_x`, `world_y`, `view_x`, `view_y`) and `View.*`
  reads are not constant expressions.

---

### Optional fixed window size (`Window.open` and `Window.resizable?`)

#### Syntax and types

```ruby
Window.open(title, width, height)
Window.open(title, width, height, resizable: false)
```

- `resizable:` is an optional trailing named argument of type `Bool` (default
  `true`). Positional arguments come first (`title: String`, `width: Int`,
  `height: Int`); passing a fourth positional argument or an unknown named
  option is a compile error with a one-line teaching hint (label
  ``write `Window.open(title, width, height, resizable: false)` ``).
- Arguments evaluate strictly left to right: `title`, `width`, `height`, then
  `resizable`.
- `Window` gains one read-only field:

| Member | Type | Meaning |
| --- | --- | --- |
| `Window.resizable?` | `Bool` | Whether the open window asked to be resizable. `false` before a window is opened; set to `resizable` when `Window.open` succeeds; keeps its last value after the window closes (matching `Window.width` and `Window.height`). Read-only; readable everywhere a resource field is, including GPU systems and split loops. |

#### Desktop, headless, and `MIDNIGHT_DRIVE` behavior

- **Shown window (`runtime/midnight_window.c`):** `mn_window_show` takes
  `bool resizable`. When `resizable` is `true`, `SDL_CreateWindow` passes
  `SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY` (unchanged). When
  `resizable` is `false`, `SDL_CreateWindow` passes only
  `SDL_WINDOW_HIGH_PIXEL_DENSITY`.
  - On Wayland, SDL 3 sends `xdg_toplevel_set_min_size` and
    `xdg_toplevel_set_max_size` equal to the requested size, causing tiling
    window managers to auto-float the window at its requested point size.
  - On X11, SDL 3 sets `WM_NORMAL_HINTS` with `min == max`.
  - On macOS, SDL 3 omits `NSWindowStyleMaskResizable`.
  - Fixed size is a desktop hint, not an absolute guarantee: forced tiling,
    fullscreen, small displays, or HiDPI density changes can still change
    `Window.width`, `Window.height`, `Window.pixel_width`, or
    `Window.pixel_height` (emitting `WindowResized` as usual).
- **Headless mode and `MIDNIGHT_DRIVE`:**
  - `Window.open(..., resizable: false)` sets `Window.resizable?` to `false`.
  - `resize W H` and `scale S` remain **allowed** on non-resizable headless
    windows, because `resize` simulates *"as if resized at the desktop"*
    (allowing headless tests to verify graceful letterboxing under forced-tile
    or fullscreen compositor overrides and HiDPI scale changes).
- **`MIDNIGHT_WINDOW=info` text and JSON (`docs/json.md`, `format: 3`):**
  - When `resizable` is `true` (default), the text `info` line is unchanged and
    the JSON `window_opened` object omits `"resizable"` (zero diff for existing
    programs).
  - When `resizable` is `false`, the text `info` line appends `, fixed` (e.g.,
    `midnight: window: 640x400 points, 640x400 pixels, headless, fixed` or
    `..., wayland, mailbox, fixed`) and the JSON `window_opened` object includes
    `"resizable":false` directly after `"driven"`.

---

### Logical view scaling (`View` resource)

`View` is a built-in singleton resource (like `Window` and `Time`):

| Member | Kind / Type | Meaning |
| --- | --- | --- |
| `View.fit(width, height)` | Statement | Sets fixed logical size `width` by `height` (`Int`, `1..=8192`), scaled uniformly to the largest aspect-preserving rectangle fitting the framebuffer, centered, scissored, with `View.letterbox` bars outside. |
| `View.integer(width, height)` | Statement | Sets fixed logical size `width` by `height` (`Int`, `1..=8192`), scaled by the largest whole physical-pixel multiple `k >= 1` fitting the framebuffer, centered on integer physical pixels, scissored, with `View.letterbox` bars outside. Falls back to `View.fit(width, height)` when `Window.pixel_width < width` or `Window.pixel_height < height`. |
| `View.expand(width, height)` | Statement | Guarantees at least `width` by `height` (`Int`, `1..=8192`) visible at uniform scale with zero bars; expands `View.width` (wider window) or `View.height` (taller window) with `(0, 0)` at the top left of the window. |
| `View.reset` | Statement | Restores the default window-native mode (`View.width == Window.width`, `View.height == Window.height`, no bars). Bare zero-argument call (no parentheses). |
| `View.width` | `Float` (read-only) | Active logical view width. `0.0` before a window is opened; keeps its last value after the window closes. |
| `View.height` | `Float` (read-only) | Active logical view height. `0.0` before a window is opened; keeps its last value after the window closes. |
| `View.scale` | `Float` (read-only) | Active uniform physical pixels per logical view unit (`Window.pixel_width / Window.width` in default mode, exact `s` in `fit`/`expand`, integer `k` in `integer`). `0.0` before a window is opened; keeps its last value after the window closes. |
| `View.letterbox` | `Color` (writable) | Color of letterbox/pillarbox bars outside the active view in `fit` and `integer` modes. Starts as `Color(0, 0, 0, 255)`. Its `a` is ignored in pixels (opaque) and printed verbatim in `draws`. |
| `View.filter` | `Filter` (writable) | Default smoothing/filtering mode for render systems that do not specify `filter:`. Starts as `Filter::Crisp`. |

#### Placement, lifecycle, and purity rules

- `View.fit`, `View.integer`, `View.expand`, `View.reset`, `View.letterbox =`,
  and `View.filter =` are allowed at **top level** and in **simulation
  `system`s** (including helper `def`s called from them). As statement-only
  built-ins, `View.fit`/`integer`/`expand`/`reset` follow `Window.open` and
  `Draw.*` in `Mode::Maybe` tail positions (allowed as the final statement of a
  `Void` `def` or `if` branch; rejected where a value is required).
- They are **compile errors** inside `render system`s, `gpu system`s, `gpu
  render system`s, and system header clauses (`when:`, `layer:`, `camera:`,
  `filter:`)—matching `Window.background =`.
- Inside an ordinary simulation `every` loop, assigning `View.letterbox` or
  `View.filter` keeps the loop on one core under Rule 2 (`midnight loops`:
  ``assigns `View.letterbox` at line N`` / ``assigns `View.filter` at line N``,
  matching `Window.background =`), and calling `View.fit`/`View.integer`/
  `View.expand`/`View.reset` (directly or via a helper function) keeps the loop
  on one core under Rule 6 (`Deed::ViewFit`, `Deed::ViewInteger`,
  `Deed::ViewExpand`, `Deed::ViewReset`; `midnight loops`:
  `` `View.fit` at line N ``, matching `Window.open`).
- Calling `View.fit`/`integer`/`expand` with `width` or `height` `< 1` or
  `> 8192` is a runtime error (``View.fit: a width of 0 is less than 1``,
  ``View.integer: a height of 9000 is more than 8192``, matching `Window.open`).
  Arguments evaluate left to right (`width`, then `height`) before checking
  range.
- `View.width`, `View.height`, `View.scale`, `View.letterbox`, and `View.filter`
  are readable everywhere a resource field is—including `render system`s, split
  loops on several cores, system header clauses, and `gpu system` / `gpu render
  system` blocks (via automatic GPU uniform packing).
- **`MIDNIGHT_DRIVE` `resource View`:** Refused as built in
  (``resource: `View` is built in; `resource` reads the program's own resources``),
  matching `Window`, `Time`, `Keyboard`, and `Mouse`.
- **Lifecycle:**
  - Calling `View.fit`/`integer`/`expand`/`reset` while no window is open
    (before `Window.open` or after `WindowClosed`) records the desired scaling
    mode and leaves `View.width`, `View.height`, and `View.scale` unchanged
    (`0.0` before the first open; last open values after a close) until
    `Window.open` succeeds.
  - `Window.open` immediately computes `View.width`, `View.height`,
    `View.scale`, and the active viewport rectangle from the opened window's
    sizes, and snapshots the active `View` state into its initial tick-0 empty
    frame (so `draws` and `capture` before the first tick reflect any `View.*`
    setup written before `Window.open`).
  - Calling `View.fit`/`integer`/`expand`/`reset` while a window is open
    immediately recomputes `View.width`, `View.height`, `View.scale`, and the
    active viewport rectangle from the tick's `Window` sizes
    (`window->width/height/pixel_width/pixel_height`), taking effect on the next
    render pass (`tick` or `render`) and on mouse events at the start of the
    next tick. Closing a window preserves the configured scaling mode,
    `View.letterbox`, and `View.filter` (like `Window.background`) so reopening
    reuses them.

#### Exact viewport geometry (deterministic across all machines)

While a window is open, let `pw = Window.pixel_width`, `ph = Window.pixel_height`,
`ww = Window.width`, `wh = Window.height` (all positive 64-bit integers). The
active physical-pixel viewport rectangle `(vp_x, vp_y, vp_w, vp_h)` (all exact
integers satisfying `0 <= vp_x`, `0 <= vp_y`, `1 <= vp_w`, `1 <= vp_h`,
`vp_x + vp_w <= pw`, `vp_y + vp_h <= ph`) and logical dimensions `(vw, vh, vs)`
are defined by exact arithmetic:

1. **Default (`View.reset`):**
   - `vp_x = 0`, `vp_y = 0`, `vp_w = pw`, `vp_h = ph`
   - `vw = (double)ww`, `vh = (double)wh`, `vs = (double)pw / (double)ww`
2. **`View.fit(W, H)`:**
   - Compare exact 64-bit integer cross-products `pw * H` and `ph * W`:
     - If `pw * H <= ph * W` (width-limited):
       - `vp_w = pw`
       - `vp_h = clamp((2 * H * pw + W) / (2 * W), 1, ph)` (integer half-up rounding)
       - `vs = (double)pw / (double)W`
     - Else (height-limited):
       - `vp_h = ph`
       - `vp_w = clamp((2 * W * ph + H) / (2 * H), 1, pw)`
       - `vs = (double)ph / (double)H`
   - `vp_x = (pw - vp_w) / 2`, `vp_y = (ph - vp_h) / 2` (exact integer division)
   - `vw = (double)W`, `vh = (double)H`
3. **`View.integer(W, H)`:**
   - If `pw >= W && ph >= H`:
     - `k = min(pw / W, ph / H)` (exact integer floor division, `k >= 1`)
     - `vp_w = W * k`, `vp_h = H * k`
     - `vp_x = (pw - vp_w) / 2`, `vp_y = (ph - vp_h) / 2`
     - `vw = (double)W`, `vh = (double)H`, `vs = (double)k`
   - Else (`pw < W || ph < H`): identical to **`View.fit(W, H)`**.
4. **`View.expand(W, H)`:**
   - `vp_x = 0`, `vp_y = 0`, `vp_w = pw`, `vp_h = ph`
   - If `pw * H <= ph * W` (width-limited; taller than `W:H`):
     - `vs = (double)pw / (double)W`
     - `vw = (double)W`, `vh = (double)ph / vs`
   - Else (height-limited; wider than `W:H`):
     - `vs = (double)ph / (double)H`
     - `vw = (double)pw / vs`, `vh = (double)H`

**Pixel-grid exactness for `View.integer(W, H)`:** Because `k`, `vp_x`, and
`vp_y` are exact integers, every physical pixel `(i, j)` inside the viewport
has center `(i - vp_x + 0.5) / k`. The nearest any pixel center can come to an
integer logical coordinate is `0.5 / k` (at least `0.02` even at `k = 25`, over
600× larger than 1 ULP of `f32` at `320`). Every integer-aligned upright rect,
bitmap glyph pixel, and image texel therefore covers an exact `k × k` physical
pixel block with zero cross-GPU tie-break ambiguity across all HiDPI scales
(`1.0`, `1.25`, `1.5`, `2.0`).

---

### `Mouse` coordinate mapping under logical scaling

At the start of each tick (`mn_window_tick_begin`), after `Window` sizes and
`View` viewport geometry are updated for that tick, every pointer position `(mx,
my)` arriving from SDL 3 or `MIDNIGHT_DRIVE` (both in **window points**) is
converted to **logical `View` coordinates** `(vx, vy)` in exact 64-bit `Float`:

- In **default (`View.reset`)** mode:
  ```
  vx = mx
  vy = my
  ```
  (Exact identity—zero change to any existing program.)
- In **`View.fit`**, **`View.integer`**, or **`View.expand`** mode:
  ```
  px = mx * ((double)pw / (double)ww)
  py = my * ((double)ph / (double)wh)
  vx = (px - (double)vp_x) * (vw / (double)vp_w)
  vy = (py - (double)vp_y) * (vh / (double)vp_h)
  ```
- **Applies to:** `Mouse.x`, `Mouse.y`, `MousePressed.x`, `MousePressed.y`,
  `MouseReleased.x`, and `MouseReleased.y`.
- **Letterbox bars:** Coordinates are **not clamped** (a pointer in the left
  pillarbox bar has `vx < 0.0`; in the right bar, `vx >= View.width`).
  `MousePressed` and `MouseReleased` events occurring inside letterbox bars are
  still emitted (so dragging out of the view and releasing never leaves a stuck
  button).
- **`Mouse.inside?`:** `true` if and only if the pointer has not left the window
  and its converted coordinates lie inside the active logical view:
  `0.0 <= vx && vx < View.width && 0.0 <= vy && vy < View.height`. (In default
  mode, this is identically `0 <= mx < Window.width && 0 <= my < Window.height`.)
- **Edge cases:**
  - **Before `Window.open` and after `WindowClosed`:** When no window is open,
    no viewport conversion runs; `Mouse.x` and `Mouse.y` start at `0.0, 0.0`,
    keep their last converted values after `WindowClosed` until a window opens
    again, and `Mouse.inside?` is `false`.
  - **Before first pointer motion after `Window.open`:** Until the first pointer
    move or button event arrives after `Window.open`, `Mouse.x` and `Mouse.y`
    remain `0.0, 0.0` and `Mouse.inside?` is `false` (even when letterbox bars
    are present).
  - **Storage and `blur`/`close` releases:** `input.now.x/y` retains raw window
    points internally; `MousePressed`, `MouseReleased` (including synthetic
    releases emitted by `input_release_all` on `blur` and `close`), and
    `Mouse.x`/`Mouse.y` all convert through the tick's active `View` transform
    at `mn_window_tick_begin`.
  - **`MIDNIGHT_DRIVE` validation:** `mouse move X Y`, `mouse leave`, and
    `mouse down` continue taking and validating **window points** against window
    bounds `[0, Window.width) × [0, Window.height)` (matching desktop SDL events
    1:1) so tests can move and click inside letterbox bars and verify exact
    window-to-view conversion deterministically.
  - **Mid-tick `View` changes:** If a simulation system calls
    `View.fit`/`integer`/`expand`/`reset` during a tick, `Mouse.x`/`Mouse.y`
    keep their tick-start values for the remainder of that tick (matching
    Midnight's invariant that `Mouse` fields never change mid-tick) and use the
    new view at the start of the next tick.

---

### `Camera2D` value struct

`Camera2D` is a built-in plain value `struct`, as if declared:

```ruby
struct Camera2D
  x: Float = 0.0
  y: Float = 0.0
  zoom: Float = 1.0
  angle: Float = 0.0
end
```

- All four fields are 64-bit `Float`. `Camera2D` supports positional and keyword
  construction (following Midnight's struct constructor rule: positional and
  named fields cannot be mixed — `Camera2D()`, `Camera2D(160, 100)`,
  `Camera2D(160, 100, 2.0, 0.1)`, or `Camera2D(x: 160, y: 100, zoom: 2.0,
  angle: 0.1)`), `==`, `!=`, and `to_s` (printing
  `Camera2D(x: 160.0, y: 100.0, zoom: 2.0, angle: 0.1)`, like every struct).
- `Camera2D` may be stored in locals, structs, components, resources, events,
  and lists, passed to functions, and used in split loops (`Run::Cores`). Inside
  a GPU block, `Camera2D` values may be constructed, held in locals, and read
  from constants or resources (narrowed to 32-bit `Float`, like any struct with
  64-bit `Float` fields), while a component containing a `Camera2D` cannot be a
  GPU query term (for the same 64-bit `Float` rule) and `Camera2D`'s coordinate
  conversion methods are CPU-only (see below).
- **Conventions:**
  - `(x, y)` is the world coordinate centered in the active logical `View`
    (`(View.width * 0.5, View.height * 0.5)`).
  - `zoom` is the magnification factor: `1.0` draws 1 world unit per 1 logical
    view unit; `2.0` magnifies 2× (zooms in); `0.5` shrinks 2× (zooms out).
  - `angle` is the clockwise camera rotation in **radians** in Midnight's y-down
    coordinate system (matching `Draw.rect`/`Draw.image` `angle:`): a positive
    camera `angle` rotates the camera clockwise, so the world appears rotated
    counter-clockwise on screen.

#### Coordinate conversion methods (exact 64-bit CPU `Float`)

| Method | Signature | Meaning |
| --- | --- | --- |
| `cam.world_x(vx, vy)` | `(Float, Float) -> Float` | World `x` corresponding to logical `View` point `(vx, vy)` (e.g., `Mouse.x, Mouse.y` or `click.x, click.y`). |
| `cam.world_y(vx, vy)` | `(Float, Float) -> Float` | World `y` corresponding to logical `View` point `(vx, vy)`. |
| `cam.view_x(wx, wy)` | `(Float, Float) -> Float` | Logical `View` `x` corresponding to world point `(wx, wy)` (for placing screen-space HUD markers over world entities). |
| `cam.view_y(wx, wy)` | `(Float, Float) -> Float` | Logical `View` `y` corresponding to world point `(wx, wy)`. |

Let `hx = View.width * 0.5`, `hy = View.height * 0.5` (or `0.0, 0.0` in a
program with no window). When `cam.angle == 0.0`, `c = 1.0, s = 0.0` (avoiding
trig); otherwise `c = mn_cos(cam.angle)` and `s = mn_sin(cam.angle)` using
Midnight's exact 64-bit trigonometry (`runtime/midnight_trig.c`, compiled in
automatically via `Capabilities.ordinary_trig = true` whenever any `Camera2D`
conversion method is called; the C helpers `mn_camera2d_world_x`/`world_y`/
`view_x`/`view_y` live in `runtime/midnight_trig.c` so programs with
`ordinary_trig == false` never reference `mn_cos`/`mn_sin`).

- **View → World (`world_x`, `world_y`):**
  ```
  u = (vx - hx) / cam.zoom
  v = (vy - hy) / cam.zoom
  world_x = cam.x + u * c - v * s
  world_y = cam.y + u * s + v * c
  ```
- **World → View (`view_x`, `view_y`):**
  ```
  dx = wx - cam.x
  dy = wy - cam.y
  u =  dx * c + dy * s
  v = -dx * s + dy * c
  view_x = hx + u * cam.zoom
  view_y = hy + v * cam.zoom
  ```
- **Validation and edge cases:**
  - If `cam.zoom <= 0.0` (including `0.0` on an all-zero-initialized `Camera2D`),
    calling `world_x`, `world_y`, `view_x`, or `view_y` is a **runtime error**:
    ``Camera2D: zoom must be positive, got VALUE`` (matching `rand(0)` and
    catching zero-init `zoom == 0` bugs immediately).
  - If `cam.zoom` is `NaN` or `+Infinity`, or any of `cam.x`, `cam.y`,
    `cam.angle`, or the input coordinates is non-finite (`NaN`, `±Infinity`),
    the method does not panic and returns `NaN`.
  - **Where callable:** Ordinary code, `render system`s, header clauses, and
    split loops on several cores (`Run::Cores`, reading immutable tick-state
    `View.width`/`height` safely). Calling `world_x`/`world_y`/`view_x`/`view_y`
    inside a `gpu system` or `gpu render system` body is a compile error with a
    hint to convert coordinates on the CPU (or use `camera:` on the
    `gpu render system` header).
- **Degenerate `Camera2D` when rendering:** When a render system's `camera:`
  evaluates to a `Camera2D` with `zoom <= 0.0` or any non-finite field (`NaN`,
  `±Infinity`), it is **not** a runtime error (matching `Draw.rect` with
  `width <= 0` or `angle: NaN`): the camera still records in `draws`, and its
  draws cover zero pixels.

---

### `Filter` enum

`Filter` is a built-in `enum`:

```ruby
enum Filter
  Crisp
  Pixel
  Smooth
end
```

Variants are written `Filter::Crisp`, `Filter::Pixel`, and `Filter::Smooth`,
supporting `==`, `!=`, `case` (with exhaustiveness checking), and `to_s`.
All-zero bytes correspond to variant 0 (`Filter::Crisp`), preserving Midnight's
zero-initialization invariant.

| Variant | Shapes (`rect`, `circle`, `line`, `triangle`) | `Draw.image` | `Draw.text` (6×12 bitmap font) | Best for |
| --- | --- | --- | --- | --- |
| `Filter::Crisp` *(default)* | Exact binary pixel-center tests (bit-identical to `0.17`) | Exact nearest texel (`0.17`) | Exact nearest font pixel (`0.17`) | Integer-scaled pixel art, exact regression tests, zero seams on touching polygons |
| `Filter::Pixel` | Pixel-space analytic AA (256 levels, sub-pixel energy-conserving) | Sharp-bilinear / smooth-box pixel-art AA (premultiplied 2×2, per-cell clamped, 1-px outer silhouette AA) | Sharp-bilinear 2×2 bitmap AA (even stems on `1.25×`/`1.5×` HiDPI, crisp at integer scales) | Pixel art under fractional HiDPI, smooth camera pan/zoom, and `angle:` rotation |
| `Filter::Smooth` | Pixel-space analytic AA (256 levels, sub-pixel energy-conserving) | Premultiplied 2×2 bilinear (per-cell clamped, zero dark halos, 1-px outer silhouette AA) | Sharp-bilinear 2×2 bitmap AA (keeps 6×12 glyphs legible) | Geometric/vector scenes and high-resolution/painted sprites |

---

### System header clauses (`when:`, `layer:`, `camera:`, `filter:`)

#### Syntax and grammar

The `system` production in `docs/language.md` becomes:

```
system     = [ "strict" ] [ "gpu" ] [ "render" ] "system" IDENT { "," sys_clause } NL block "end"
sys_clause = ("when" | "layer" | "camera" | "filter") ":" expr
```

Examples:

```ruby
system physics, when: Game.mode == Mode::Playing
render system draw_title, when: Game.mode == Mode::Title
render system draw_world, layer: 0, camera: render_cam, filter: Filter::Pixel
gpu render system draw_particles, layer: 5, camera: render_cam, when: World.count(Particle) > 0
render system draw_hud, layer: 100, filter: Filter::Crisp
```

- **Uniform leading comma:** Every header clause—including `when:`—is introduced
  by `,`, matching `every Position, with: Player` and allowing multi-line system
  headers to wrap directly after the system name.
- **No new keywords:** `layer`, `camera`, and `filter` are recognized
  contextually in system headers only when followed by `:` (just like `with:`
  and `without:` in `every`), so existing variables, fields, and parameters
  named `layer`, `camera`, or `filter` continue to compile unchanged.
- Clauses may appear in **any order**, each at most once per system.
- **Simulation systems** (`system`, `gpu system`, `strict gpu system`) accept
  only `when:`. Writing `layer:`, `camera:`, or `filter:` on a simulation system
  is a compile error (e.g., `` `camera:` can only appear on a `render system` ``).
- **Line continuation** follows Midnight's existing lexer rules: the leading `,`
  and any separating `,` naturally continue the header onto the next line, as do
  binary operators and parentheses inside each clause expression.
- **Parser diagnostics and expression modes:**
  - `when:` parses with `condition()` (preserving `=` → `==` hints); `layer:`,
    `camera:`, and `filter:` parse with `expr()`.
  - Missing comma before the first clause (`system physics when: cond`,
    `render system show camera: c`, `render system show layer: 0`): report
    ``expected `,` before `NAME:` `` / label
    ``write `HEADER NAME, NAME: …` `` (where `HEADER` is the system's header
    prefix such as `system` or `render system`). Existing `if` and `unless`
    header diagnostics update their labels to ``write `HEADER NAME, when: …` ``
    and ``write `HEADER NAME, when: !…` ``.
  - Missing comma between clauses (`render system show, camera: render_cam layer: 0`):
    inside system header clause expressions, `bare_argument()` does not trigger
    when the following tokens are `(when | layer | camera | filter)` followed by
    `:`; instead, the system header parser reports
    ``expected `,` before `layer:` `` / label
    ``separate system header clauses with commas``.
  - Duplicate `when:` keeps its existing message
    (``a system can have only one `when:` guard`` / label
    ``combine conditions with `&&` ``); duplicate `layer:`, `camera:`, or
    `filter:` reports ``a system can have only one `NAME:` clause``.
  - Empty clauses before a newline, `,`, or `end` report
    ``expected a … after `NAME:` ``. A trailing `,` with no following clause
    (including directly after the system name, `system physics,`) is a parse
    error (``expected a system header clause after `,` ``).
  - Missing `:` after clause name (`render system show, camera c`): pinpoint
    diagnostic with the exact ``write `HEADER NAME, camera: …` `` template.
  - Unknown clause (`render system show, depth: 1`, `zoom: 2`, `smooth: true`):
    pinpoint diagnostic with toolkit hints (`layer:`, `camera:`, `filter:`,
    `when:`).

#### Types, purity, and evaluation semantics

| Clause | Required type | Default when omitted |
| --- | --- | --- |
| `when:` | `Bool` | `true` |
| `layer:` | `Int` | `0` |
| `camera:` | `Camera2D` | None (draws in logical `View` space) |
| `filter:` | `Filter` | Current value of `View.filter` |

1. **Always 64-bit CPU, strictly read-only:** Every header clause (even on
   `gpu render system` and `strict gpu render system`) executes on the CPU in
   64-bit ordinary Midnight, under the exact transitive read-only purity rules
   of Spec 0016's `when:` (forbidding mutations, structural ECS ops, `emit`/`on`,
   `rand`, `puts`, `Draw.*`, and direct `return`).
2. **`Time.alpha` permitted on render-system clauses:** Reading `Time.alpha`
   (directly or via a helper `def`) is allowed in `when:`, `layer:`, `camera:`,
   and `filter:` on render systems and sets `Capabilities.render_uses_alpha =
   true` (so decoupled `World.run` never skips 0-tick re-renders when a camera
   interpolates with `Time.alpha`).
3. **Evaluation order, per-system reset, and short-circuiting:** Immediately
   before a render system's turn in source order:
   - Evaluate `when:` first (if present). If `false`, skip the remaining header
     clauses and the entire system body (launching zero GPU passes).
   - Otherwise evaluate any remaining present clauses (`layer:`, `camera:`,
     `filter:`) strictly in **left-to-right source order**.
   - Set the active render state to the system's evaluated clauses, resetting
     any omitted clause to its default (`layer: 0`, no camera, `filter:
     View.filter`) before running the system body, so state never leaks from one
     render system to the next.
   - Tag all spans emitted by the system's body (CPU spans and GPU spans) with
     the evaluated `(layer, camera, filter)` state.
4. **AST & TIR:** `ast::SystemDecl` gains `clauses: Vec<ast::SystemClause>`
   (preserving source order for `when:`, `layer:`, `camera:`, `filter:`), and
   `tir::System` stores each present clause as `Option<tir::Body>` (`guard`,
   `layer`, `camera`, `filter`) plus `clause_order` (matching `guard`'s existing
   `Option<tir::Body>` representation so expressions such as `case` and `if` can
   declare locals). All passes that traverse `system.guard` (`check::finish`
   deferred-call backpatching, `render::check`, `effects::analyze`,
   `tir::visit::program`, `Capabilities::of`, `plan`, `loops`, and `emit`)
   traverse all four header clause bodies.

---

### Layers and per-draw `z:` sorting

#### Coarse layers (`layer: Int`)

- Every draw emitted during a render pass belongs to the integer `layer` of the
  render system that emitted it (default `0`). Layers may be any 64-bit `Int`
  (positive, zero, or negative, e.g. `-10`, `0`, `10`, `100`).
- **Frame painter's order across layers:** At the end of the render pass
  (`window_frame`), layers are ordered strictly **ascending by `layer` value**
  (lower integers behind, higher integers in front).
- Within a single `layer` where **no** draw specifies `z:`, spans stay in exact
  emission order (render systems in source order, statements in source order,
  queries in visiting order)—**zero sorting cost and zero extra memory**.
- Multiple `render system`s and `gpu render system`s across multiple files can
  target the same `layer` value.

#### Optional per-draw `z:` (`Float` → `Float32`, ascending)

Every one of the six `Draw.*` statements accepts an optional trailing named
argument `z: EXPR`:

```ruby
Draw.rect(x, y, width, height, color, z: key)
Draw.rect(x, y, width, height, color, angle: a, z: key)
Draw.circle(x, y, radius, color, z: key)
Draw.line(x1, y1, x2, y2, width, color, z: key)
Draw.triangle(x1, y1, x2, y2, x3, y3, color, z: key)
Draw.text(x, y, text, size, color, z: key)
Draw.image(x, y, image, scale, color, z: key)
Draw.image(x, y, image, scale, color, angle: a, z: key)
```

- `z` has type `Float` (`Int` converts to `Float`), rounded to the nearest
  32-bit `Float` when the statement runs (matching all other draw numbers).
- Named options (`z:` on all six `Draw.*` statements; `angle:` on `Draw.rect`
  and `Draw.image`) must follow all positional arguments, each appearing at most
  once: a positional argument after a named option, a duplicate option (`angle:`
  or `z:` given twice), or `angle:` on `circle`/`line`/`triangle`/`text` is a
  compile error with the shape's signature hint. `Draw.text`'s form checks allow
  trailing `z:`.
- On `Draw.rect` and `Draw.image`, `angle:` and `z:` may be written in either
  order after the five positional arguments. Arguments evaluate strictly **left
  to right in written order** (so a runtime error in an earlier argument stops
  the program before later arguments evaluate, even when `Window.open?` is
  `false`). `tir::StmtKind::Draw` records `angle: Option<Expr>`,
  `z: Option<Expr>`, and `z_before_angle: bool` so C codegen preserves written
  evaluation order.
- **Ascending order + stable tie-breaking:** Within a single `layer`, draws are
  sorted **ascending by `z`** (lower `z` behind, higher `z` on top). Draws in
  that layer that omit `z:` sort as `z = 0.0`. Draws with equal `z` preserve
  their exact emission order (source order of systems, statement order, query
  visiting order)—so:
  - `z: e.y` gives immediate top-down Y-sorting in Midnight's y-down space with
    no sign negation;
  - Emitting a character's shadow, body, and hat in sequence with the same
    `z: foot_y` keeps them atomically grouped as shadow → body → hat while
    interleaving cleanly against trees and other characters by `foot_y`.
- **Special float keys (`-0.0`, `±Infinity`, `NaN`):**
  - `-0.0` and `+0.0` compare equal (tie-broken by emission order), while
    `z: -0.0` preserves its sign bit in `draws` text (`z: -0.0`) and JSON
    (`"z":-0.0`).
  - `-Infinity` sorts before all finite keys; `+Infinity` sorts after all finite
    keys.
  - All `NaN` values (regardless of sign bit or payload) canonicalize to one
    sentinel sorting deterministically **last** (after `+Infinity`, tie-broken
    by emission order). Consistent with `docs/language.md` ("a draw with a NaN
    among its numbers covers no pixels"), a draw with `z: NaN` **covers no
    pixels** while still appearing deterministically in `draws` with `, z: NaN`.
- **Split CPU loops (`Run::Cores`):** `z:` does **not** disqualify an `every`
  from running on several cores (`midnight loops` classifies as `cores`). Inside
  `midnight_loops.c`, each worker piece tracks draws and their 1:1
  `MnPieceKey { float z; uint8_t has_z; }` metadata whenever any draw in that
  piece uses `z:` (lazily backfilling `z = 0.0f, has_z = 0` for earlier draws of
  that piece on the first `z:` draw so draws and keys never desynchronize when a
  loop mixes draws with and without `z:`). `loop_join` replays draws and their
  1:1 keys strictly in ascending piece order `0..pieces-1`, guaranteeing
  identical emission indices and bit-exact sort output across every
  `MIDNIGHT_THREADS` setting (`1..256`, `small`, `reverse`, `jitter`).
- **`gpu render system` restriction:** Writing `z:` on a `Draw.*` inside a
  `gpu render system` or `strict gpu render system` is a compile error:
  `` `z:` can't be used in a `gpu render system` `` / label
  ``order GPU draws with `layer:` on the system header, or sort in a CPU `render system` ``.
- **Toolkit alias hints:** Writing `depth:`, `order:`, `z_index:`, `sort:`, or
  `layer:` as a named option on a `Draw.*` call produces a one-line diagnostic
  pointing to `z:` (or `layer:` on the `render system` header).

#### Runtime data layout and sorting algorithm (32-byte `MnDraw`, zero GPU readback)

1. **`MnDraw` stays strictly 32 bytes.** No fields are added to `MnDraw`;
   `SHAPE_WGSL` vertex input (`2 × Uint32x4`), `_Static_assert`s, and GPU compute
   record stride (`* 8u`) are untouched.
2. **Per-frame view-state table (`MnViewState` on `MnFrame`):**
   - Each frame stores a compact deduplicated array of active `(layer, has_camera,
     Camera2D, filter)` view entries (`MnViewState views[]`), plus the frame's
     resolved `View` geometry (`mode`, `logical_w`, `logical_h`, `vp_x`, `vp_y`,
     `vp_w`, `vp_h`, `view_w`, `view_h`, `scale`, `letterbox`, `default_filter`).
   - Each `DrawSpan` / `MnSpan` stores its `int64_t layer`, `uint32_t view`
     index (into `frame->views`), `uint64_t seq_start` (starting emission
     index), and `bool nan_z` (`true` for spans whose draws have `z: NaN`).
3. **Opt-in CPU sidecar keys (`MnDrawKey`):**
   - Allocated lazily **only** if at least one draw in the frame specifies `z:`.
   - For each CPU draw in a layer that uses `z:`, store `{ float z; uint32_t view;
     uint8_t has_z; }` (and lazily backfill `z = 0.0f, has_z = 0` for earlier CPU
     draws in the same layer).
   - **Canonical key conversion:**
     ```c
     static inline uint32_t mn_sort_key_bits(float z) {
         uint32_t b;
         memcpy(&b, &z, sizeof b);
         if ((b & 0x7fffffffu) > 0x7f800000u) return 0xffffffffu; /* all NaNs canonical last */
         if (b == 0x80000000u) b = 0u;                             /* -0.0 == +0.0 */
         uint32_t mask = (uint32_t)(-(int32_t)(b >> 31)) | 0x80000000u;
         return b ^ mask;
     }
     ```
   - **Stable sort per `z:`-active layer:**
     - Stable insertion sort on `{ uint32_t key; uint32_t idx; }` when `N <= 64`.
     - 4-pass 8-bit stable LSD radix sort (skipping any byte pass where all
       entries fall into one bin) when `N > 64`, initialized with `idx = 0..N-1`
       in exact emission order, followed by a linear gather pass into sorted
       contiguous `MnDraw` spans (coalescing consecutive sorted draws that share
       the same `view` index and `nan_z` state).
     - `MN_DRAW_TEXT` records sort with **zero** string copying (their `(offset,
       len)` stays inside `MnDraw`).
     - Because `mn_sort_key_bits(NaN)` is `0xffffffffu` (strictly greater than
       every non-NaN float including `+Infinity = 0xff800000u`), all `z: NaN`
       draws in a layer sort contiguously at the end of that layer and are
       placed in a dedicated `DrawSpan` with `nan_z = true`. `frame_now()` omits
       `nan_z` spans from `MnFrame.spans` (so the GPU renders zero pixels for
       them), while `window_draws()` still prints them in `draws` with `, z: NaN`,
       and `tests/render/mod.rs` skips any parsed draw with `z: NaN`.
4. **Zero-download interleaving of unsorted GPU spans on a `z:`-sorted layer:**
   - Every draw inside an unsorted GPU span has implicit key `z = 0.0`
     (`key_bits = 0x80000000u`) and contiguous emission indices between the CPU
     draws emitted before and after that GPU block.
   - Therefore, when a `layer` contains both `z:`-sorted CPU draws and one or
     more unsorted GPU spans, the frame builder splits the sorted CPU draw runs
     cleanly around each GPU span's `(key_bits = 0x80000000u, span_seq_start)`
     position:
     1. CPU draws with `z < 0.0`,
     2. CPU draws with `z == 0.0` emitted before `GPU_0`,
     3. `GPU_0` span (bound directly from VRAM—zero download),
     4. CPU draws with `z == 0.0` emitted between `GPU_0` and `GPU_1`,
     5. `GPU_1` span, …,
     6. Remaining CPU draws with `z == 0.0` after the last GPU span, then
        `z > 0.0` and `nan_z`.
   - This produces the exact mathematical stable-sorted order of all CPU and GPU
     draws with **zero GPU-to-CPU readback** and **zero GPU sort passes**.

---

### GPU 2D renderer (`runtime/midnight_render_2d.c`) and exact shader math

#### Single-pass dynamic uniform buffer and scissor clipping

- `midnight_render_2d.c` queries `wgpuDeviceGetLimits` for
  `minUniformBufferOffsetAlignment` (typically `256` bytes, rounded up to a
  multiple of 256 if smaller).
- Bind group layout entry 0 (`u: U`) sets `buffer.hasDynamicOffset = true` with
  `minBindingSize = sizeof(MnUniform2D)` (80 bytes, 16-byte aligned; asserted
  with `_Static_assert(sizeof(MnUniform2D) == 80, ...)`).
- Before opening the render pass in `mn_render_2d_record`, all distinct view
  slots for the frame (plus one dedicated screen-space `Filter::Crisp` slot when
  a letterbox background fill is needed) are packed at `slot * win.uniform_stride`
  into a single growable uniform buffer and uploaded via **one**
  `wgpuQueueWriteBuffer` call.
- **Viewport clear and letterbox bars:**
  - If `(vp_x, vp_y, vp_w, vp_h) == (0, 0, frame->width, frame->height)` or
    `letterbox.rgb == background.rgb`: open the render pass with
    `WGPULoadOp_Clear` using `frame->background` and set scissor to
    `(vp_x, vp_y, vp_w, vp_h)`.
  - Otherwise (bars visible and `letterbox.rgb != background.rgb`): reserve one
    dedicated screen-space `Filter::Crisp` uniform slot in the frame's uniform
    buffer (independent of `frame->views[]`), add `+ 1` to `total` before sizing
    `win.records` (so `win.records_capacity >= 1` even on empty tick-0 or
    GPU-only frames), open the render pass with `WGPULoadOp_Clear` using
    `frame->letterbox`, set scissor to `(vp_x, vp_y, vp_w, vp_h)`, bind
    `win.shapes` (`Crisp`) with that screen-space slot, and emit one synthetic
    `MN_DRAW_RECT` covering `(-1.0f, -1.0f, (float)frame->view_w + 2.0f,
    (float)frame->view_h + 2.0f)` with `color = {bg.r, bg.g, bg.b, 255}` via
    `records_send` **without** incrementing `mn_gpu_uploads`.
- **Switching views inside one render pass:** Whenever a span's `view` index
  differs from the active view, switch `WGPURenderPipeline` (if switching
  between `Crisp` and `Pixel`/`Smooth` pipeline) and call
  `wgpuRenderPassEncoderSetBindGroup(pass, 0, win.shape_group, 1, &dyn_offset)`.
  Hardware scissor remains `(vp_x, vp_y, vp_w, vp_h)` throughout.
- **Chunk-flush state restoration (`records_send`):** Whenever `win.records`
  fills mid-frame and `records_send` ends/submits and reopens `*pass` with
  `WGPULoadOp_Load`, it immediately restores the active pipeline, active dynamic
  uniform offset, and active `wgpuRenderPassEncoderSetScissorRect`.

#### Uniform `struct U` (80 bytes) and camera/viewport transform

```wgsl
struct U {
  inv_px:    vec2<f32>, // draw units per physical pixel: (vw / (vp_w * zoom), vh / (vp_h * zoom))
  fwd_px:    vec2<f32>, // physical pixels per draw unit: ((vp_w * zoom) / vw, (vp_h * zoom) / vh)
  origin_px: vec2<f32>, // screen-space: (vp_x, vp_y); camera-space: viewport center (vp_x + vp_w*0.5, vp_y + vp_h*0.5)
  cam_pos:   vec2<f32>, // (0, 0) for screen-space; (cam.x, cam.y) for camera-space
  cs:        vec2<f32>, // (cos(cam.angle), sin(cam.angle)) via exact u32_sincosf((float)cam.angle); (1, 0) when unrotated
  vp_lo_px:  vec2<f32>, // (vp_x, vp_y)
  vp_hi_px:  vec2<f32>, // (vp_x + vp_w, vp_y + vp_h)
  pixels:    vec2<f32>, // (frame->width, frame->height)
  flags:     u32,       // bit 0: raw_identity (0.17 fast path); bit 1: has_camera; bit 2: rotated; bit 3: degenerate_cam; bits 4..5: filter (0=Crisp, 1=Pixel, 2=Smooth)
  _pad0:     u32,
  _pad1:     u32,
  _pad2:     u32,
};
```

- **CPU uniform construction (`f64` → `f32`, single canonical formula):**
  - If `!has_camera && vp_x == 0 && vp_y == 0 && vp_w == pw && vp_h == ph && vw == (double)ww && vh == (double)wh`:
    set `flags |= 1u` (`raw_identity`), `inv_px = ((float)ww / (float)pw,
    (float)wh / (float)ph)`, `fwd_px = ((float)pw / (float)ww,
    (float)ph / (float)wh)`, `origin_px = (0.0f, 0.0f)`. In `Filter::Crisp`,
    this executes the **exact** Midnight 0.17 arithmetic
    (`mul(v.pos.x, u.inv_px.x)`), guaranteeing zero bit drift on all existing
    programs.
  - Otherwise (logical view and/or camera):
    - Let `zoom = has_camera ? cam.zoom : 1.0`.
    - For `has_camera`, if `cam.zoom <= 0.0` or any of `cam.x`, `cam.y`,
      `cam.zoom`, `cam.angle` is non-finite (including after narrowing `cam.x`,
      `cam.y`, `cam.zoom`, `cam.angle` to `f32`), set `flags |= 8u`
      (`degenerate_cam` — `vs` emits offscreen, covering 0 pixels).
    - Otherwise:
      - `inv_px = ((float)(vw / ((double)vp_w * zoom)), (float)(vh / ((double)vp_h * zoom)))`
      - `fwd_px = ((float)(((double)vp_w * zoom) / vw), (float)(((double)vp_h * zoom) / vh))`
      - Screen-space (`!has_camera`): `origin_px = ((float)vp_x, (float)vp_y)`,
        `cam_pos = (0.0f, 0.0f)`, `cs = (1.0f, 0.0f)`.
      - Camera-space (`has_camera`):
        `origin_px = ((float)((double)vp_x + (double)vp_w * 0.5), (float)((double)vp_y + (double)vp_h * 0.5))`,
        `cam_pos = ((float)cam.x, (float)cam.y)`.
        Convert `a32 = (float)cam.angle`; if `(bits(a32) & 0x7f800000u) == 0u`
        (zero or subnormal), set `cs = (1.0f, 0.0f)` (`rotated = false`);
        otherwise compute `(s, c) = u32_sincosf(a32)` via Midnight's exact
        pure-`u32` algorithm (`docs/trig.md`, shared bit-for-bit between
        `midnight_render_2d.c` and `tests/render/mod.rs` with zero `libm` or
        `midnight_trig.c` dependency) and set `cs = (c, s)` and `flags |= 4u`.
- **Vertex stage `vs`:**
  - If `(u.flags & 8u) != 0u`, emit offscreen `(2.0, 2.0, 0.0, 1.0)`.
  - Compute the shape's draw-space bounding box `[lo, hi]` identically to 0.17.
  - Project its 4 corners `(lo.x, lo.y)`, `(hi.x, lo.y)`, `(lo.x, hi.y)`,
    `(hi.x, hi.y)` through the forward view/camera transform to physical pixels:
    - Screen-space: `p_px = u.origin_px + corner * u.fwd_px`.
    - Camera-space: `d = corner - u.cam_pos`; `rot = (d.x * cs.x + d.y * cs.y,
      -d.x * cs.y + d.y * cs.x)` (skipped when unrotated);
      `p_px = u.origin_px + rot * u.fwd_px`.
  - Take componentwise `min`/`max` over the 4 projected corners, pad by `±1.0`
    pixel (`floor(min_px) - 1.0`, `ceil(max_px) + 1.0`), and clamp strictly to
    `[u.vp_lo_px, u.vp_hi_px]`. Offscreen shapes collapse to zero area.
- **Fragment stage `fs` — `Filter::Crisp` pipeline (`SrcAlpha / OneMinusSrcAlpha`):**
  - Maps `v.pos.xy` to draw-space point `c` using strict unfused `mul`/`add`/
    `sub` (`mn_z` barrier):
    ```wgsl
    if ((u.flags & 1u) != 0u) {
      c = vec2<f32>(mul(v.pos.x, u.inv_px.x), mul(v.pos.y, u.inv_px.y));
    } else if ((u.flags & 2u) == 0u) {
      c = vec2<f32>(mul(sub(v.pos.x, u.origin_px.x), u.inv_px.x),
                    mul(sub(v.pos.y, u.origin_px.y), u.inv_px.y));
    } else {
      let uc = mul(sub(v.pos.x, u.origin_px.x), u.inv_px.x);
      let vc = mul(sub(v.pos.y, u.origin_px.y), u.inv_px.y);
      if ((u.flags & 4u) != 0u) {
        c = vec2<f32>(
          add(u.cam_pos.x, sub(mul(uc, u.cs.x), mul(vc, u.cs.y))),
          add(u.cam_pos.y, add(mul(uc, u.cs.y), mul(vc, u.cs.x)))
        );
      } else {
        c = vec2<f32>(add(u.cam_pos.x, uc), add(u.cam_pos.y, vc));
      }
    }
    ```
  - Then executes all existing 0.17 binary shape, glyph, and texel tests
    verbatim.

#### Smoothed pipeline (`Filter::Pixel` and `Filter::Smooth`, `sampleCount = 1`)

A companion pipeline `win.shapes_smooth` compiles lazily from a second
`@fragment fn fs_smooth(v: V)` entry point in `SHAPE_WGSL` (sharing `vs`,
`struct U`, `u32_sincosf`, and the bind group layout while keeping
`Filter::Crisp`'s `fs` branch-free), using the same `RGBA8Unorm` (`sampleCount
= 1`) offscreen texture and **premultiplied color blend state** (`color: One /
OneMinusSrcAlpha`, `alpha: Zero / One` so frame alpha stays `1.0`). Using
premultiplied output eliminates dark transparent halos on filtered sprites while
producing the exact same `OVER` blend for solid shapes (`vec4(rgb * a, a)`).

All analytic coverage and filtering formulas compute directly from `v.pos.xy`
and `u` (**no `fwidth()`**, avoiding $\sqrt{2}$ diagonal blur inflation and
vendor-divergent 2×2 derivatives) and are mirrored identically in
`tests/render/mod.rs`:

1. **Shared helpers in `fs_smooth`:**
   - Let `p = v.pos.xy` (display pixel center `(i + 0.5, j + 0.5)`).
   - Let `c` be the draw-space point corresponding to `p` (computed in standard
     `f32` using the same inverse transform as `fs`).
   - Let `fwd(pt)` be the forward transform from draw space to physical pixels:
     for screen-space, `u.origin_px + pt * u.fwd_px`; for camera-space,
     `let d = pt - u.cam_pos; let r = select(d, vec2(d.x * u.cs.x + d.y * u.cs.y,
     -d.x * u.cs.y + d.y * u.cs.x), (u.flags & 4u) != 0u); u.origin_px + r * u.fwd_px`.
   - Let `s_px = 0.5 * (u.fwd_px.x + u.fwd_px.y)`.
   - Let `net_cs = vec2(v.cs.x * u.cs.x + v.cs.y * u.cs.y, v.cs.y * u.cs.x -
     v.cs.x * u.cs.y)` be `(cos(shape_angle - cam_angle), sin(shape_angle -
     cam_angle))` (with `v.cs = (1, 0)` when the shape is upright and `u.cs =
     (1, 0)` when the camera is unrotated).
   - **Upright rectangle** (`kind == 1`, or `kind == 9` with zero/subnormal
     `angle`, when camera is unrotated `(u.flags & 4u) == 0u`): exact 2D
     box-filter area in pixel space:
     ```wgsl
     let lo_px = fwd(vec2<f32>(n0, n1));
     let hi_px = fwd(vec2<f32>(n0 + n2, n1 + n3));
     let cx = clamp(min(p.x + 0.5, hi_px.x) - max(p.x - 0.5, lo_px.x), 0.0, 1.0);
     let cy = clamp(min(p.y + 0.5, hi_px.y) - max(p.y - 0.5, lo_px.y), 0.0, 1.0);
     cov = cx * cy;
     ```
     Integer-aligned upright rectangles have `cov ∈ {0.0, 1.0}` (zero blur, zero
     seam between adjacent aligned tiles).
   - **Rotated rectangle** (`kind == 9` with non-zero `angle`, or `kind == 1`
     under a rotated camera): compute `center = vec2(n0 + n2 * 0.5, n1 + n3 *
     0.5)` and draw-space local offset `(dx, dy)` by inverse-rotating `c -
     center` by `v.cs` (identity when `kind == 1` or zero `angle`); compute
     local pixel scales along the rectangle's axes:
     ```wgsl
     let sx = length(vec2<f32>(net_cs.x * u.fwd_px.x, net_cs.y * u.fwd_px.y));
     let sy = length(vec2<f32>(-net_cs.y * u.fwd_px.x, net_cs.x * u.fwd_px.y));
     let lx = dx * sx;
     let ly = dy * sy;
     let hx = (n2 * 0.5) * sx;
     let hy = (n3 * 0.5) * sy;
     let cx = clamp(min(lx + 0.5, hx) - max(lx - 0.5, -hx), 0.0, 1.0);
     let cy = clamp(min(ly + 0.5, hy) - max(ly - 0.5, -hy), 0.0, 1.0);
     cov = cx * cy;
     ```
     Handles both isotropic and slightly anisotropic (`View.fit` rounding /
     fractional HiDPI) pixel scales identically in WGSL and Rust, with
     sub-pixel energy conservation as `hx` or `hy` approaches `0`.
   - **Circle** (`kind == 2`): `center_px = fwd(vec2(n0, n1))`, `r_px = n2 *
     s_px`:
     ```wgsl
     let dist = length(p - center_px);
     let radial = clamp(min(dist + 0.5, r_px) - max(dist - 0.5, -r_px), 0.0, 1.0);
     cov = radial * min(1.0, 2.0 * r_px);
     ```
     For `r_px >= 0.5`, equals `clamp(0.5 + r_px - dist, 0.0, 1.0)`; for
     sub-pixel `r_px < 0.5`, scales $O(r_{\text{px}}^2) \to 0$ cleanly.
   - **Line / capsule** (`kind == 3`): `a_px = fwd(vec2(n0, n1))`,
     `b_px = fwd(vec2(n2, n3))`, `r_px = n4 * 0.5 * s_px`:
     ```wgsl
     let ba = b_px - a_px;
     let pa = p - a_px;
     let l2 = dot(ba, ba);
     let h = select(clamp(dot(pa, ba) / l2, 0.0, 1.0), 0.0, l2 == 0.0);
     let sd = length(pa - ba * h);
     cov = clamp(min(sd + 0.5, r_px) - max(sd - 0.5, -r_px), 0.0, 1.0);
     ```
     Sub-pixel thin lines (`width < 1 px`) fade smoothly in proportion to their
     pixel width instead of popping at 50% opacity.
   - **Triangle** (`kind == 4`): transform vertices `v0, v1, v2` via `fwd()`
     into pixel-local coordinates `q0 = v0 - p, q1 = v1 - p, q2 = v2 - p`; if
     `abs((q1.x - q0.x) * (q2.y - q0.y) - (q1.y - q0.y) * (q2.x - q0.x)) ==
     0.0`, `cov = 0.0`. Otherwise clip the 3-vertex polygon against the 4
     half-planes `x >= -0.5`, `x <= 0.5`, `y >= -0.5`, `y <= 0.5` using
     Sutherland-Hodgman clipping in a fixed-size `array<vec2<f32>, 8>` buffer,
     and sum the shoelace area `clamp(abs(0.5 * sum(a.x * b.y - b.x * a.y)),
     0.0, 1.0)`. Exact `1.0` for interior pixels, exact `0.0` for exterior
     pixels, exact for slivers and sharp corners.
   - Shape output: `if (cov <= 0.0) { discard; }`, `a_eff = color.a * cov`,
     return `vec4<f32>(color.rgb * a_eff, a_eff)`.

2. **Premultiplied 2×2 storage-buffer filtering for `Draw.image` (`kind == 7, 8`):**
   - Starting from draw-space `c`, if `kind == 8` and `(v.b.z & 0x7f800000u) !=
     0u`, inverse-rotate `c` around the upright box center `(n0 + f32(gw) * n2 *
     0.5, n1 + f32(gh) * n2 * 0.5)` by `v.cs` into `(qx, qy)`; otherwise `(qx,
     qy) = c`.
   - Compute exact 1-display-pixel outer silhouette coverage `edge_cov` using
     the upright/rotated rectangle coverage formula over `[n0, n0 + f32(gw) *
     n2] × [n1, n1 + f32(gh) * n2]` (`if (edge_cov <= 0.0) { discard; }`).
   - Compute continuous oriented texel coordinate `t = vec2((qx - n0) / n2,
     (qy - n1) / n2)` over `[0, gw] × [0, gh]`, and exact analytic pixel
     footprint in texel units:
     ```wgsl
     let d = vec2<f32>(
       length(vec2<f32>(net_cs.x * u.inv_px.x, net_cs.y * u.inv_px.y)) / n2,
       length(vec2<f32>(-net_cs.y * u.inv_px.x, net_cs.x * u.inv_px.y)) / n2
     );
     ```
   - Shift to texel centers using **signed** `i32` base coordinates:
     ```wgsl
     let tc = t - vec2<f32>(0.5, 0.5);
     let base = vec2<i32>(floor(tc));
     let f = tc - vec2<f32>(base);
     ```
     - Under **`Filter::Smooth`** (`((u.flags >> 4u) & 3u) == 2u`): `w = f`
       (bilinear).
     - Under **`Filter::Pixel`** (`((u.flags >> 4u) & 3u) == 1u`):
       ```wgsl
       let d_c = min(d, vec2<f32>(1.0, 1.0));
       let u_lin = clamp((f - vec2<f32>(0.5)) / d_c + vec2<f32>(0.5),
                         vec2<f32>(0.0), vec2<f32>(1.0));
       let w = u_lin * u_lin * (vec2<f32>(3.0) - 2.0 * u_lin);
       ```
       (Sharp-bilinear / parabolic smooth-box: flat razor-sharp interiors
       identical to `Filter::Crisp` at integer scale & alignment; smooth
       1-display-pixel transitions across texel edges under fractional HiDPI,
       camera zoom, and rotation.)
   - Fetch the 4 neighboring texels with signed clamping
     `clamp(base.x + dx, 0, i32(gw) - 1)` and `clamp(base.y + dy, 0, i32(gh) -
     1)` before casting to `u32` (zero sprite-sheet frame bleeding), map each
     through `(fx, fy, sw)` and frame `(ox, oy)` into `texels[]`, unpack
     `unpack4x8unorm`, premultiply in registers `vec4(rgb * a, a)`, bilinearly
     blend with `(w.x, w.y)`, multiply by straight tint `k` (`vec4(pm.rgb *
     k.rgb * k.a, pm.a * k.a)`), and scale by `edge_cov`. Discard if resulting
     alpha is `0.0`.

3. **Sharp-bilinear 2×2 filtering for `Draw.text` (`kind == 6`):**
   - Under **both** `Filter::Pixel` and `Filter::Smooth`, from draw-space `c`
     (which already incorporates `View` and any rotated `Camera2D`), compute
     cell-local font-pixel coordinates `t = vec2((c.x - n0) / n2 - f32(c0),
     (c.y - n1) / n2 - f32(r0))` and pixel footprint in font-pixel units:
     ```wgsl
     let d = vec2<f32>(
       length(vec2<f32>(u.cs.x * u.inv_px.x, -u.cs.y * u.inv_px.y)) / n2,
       length(vec2<f32>(u.cs.y * u.inv_px.x, u.cs.x * u.inv_px.y)) / n2
     );
     ```
   - Compute `tc = t - vec2(0.5)`, `base = vec2<i32>(floor(tc))`, `f = tc -
     vec2<f32>(base)`, and sharp-bilinear weights `w` via the `Filter::Pixel`
     formula above.
   - Sample the 4 bit positions `(base.x + dx, base.y + dy)` for `dx, dy ∈
     {0, 1}` as `1.0` if inside `[0, 6) × [0, 12)` and the glyph bit is set,
     else `0.0`; bilinearly combine with `(w.x, w.y)` to obtain `cov`; discard
     if `cov <= 0.0`, else output `vec4(color.rgb * (color.a * cov),
     color.a * cov)`. Each glyph cell renders independently per `GLYPH_KIND`
     quad (and `tests/render/mod.rs` evaluates each glyph cell identically).

4. **Shared-edge conflation behavior (documented explicitly):**
   - Under `Filter::Pixel` and `Filter::Smooth`, two separate touching shapes
     that meet along a fractional or diagonal edge composite via alpha-over
     (`0.5` over `0.5` = `0.75`), allowing up to 25% background bleed along the
     shared seam. Integer-aligned axis-aligned rectangles have zero seam under
     exact box-filter coverage, and `Filter::Crisp` guarantees zero seams on all
     touching triangles and rectangles.

---

### `draws` observability (text & JSON `format: 3`) and determinism bounds

#### Text format (`MIDNIGHT_DRIVE` `draws` and `draws from N`)

- Draws are printed in **final rendered (painter's) order** (ascending `layer`,
  then stably sorted ascending `z:` within `z:`-active layers), with coordinates
  in their **authored space** (world space inside a camera; logical `View` space
  otherwise).
- **Zero diff for default frames:** When a frame uses default unscaled `View`,
  default `Filter::Crisp`, no cameras, only layer `0`, and no `z:`, both `draws`
  and `draws from N` output are **byte-for-byte identical** to Midnight 0.17.
- **Frame header lines (repeated on every `draws from N` page, immediately after
  `  Window.background = Color(...)`):**
  - Whenever logical view scaling is active (`fit`, `integer`, or `expand`):
    - `  View.fit(320, 200)` / `  View.integer(320, 200)` / `  View.expand(320, 200)`
    - `  View.letterbox = Color(4, 4, 10, 255)` (always printed when `fit` or
      `integer` is active; omitted in `expand` and default modes).
  - Whenever `View.filter` is not `Filter::Crisp`:
    - `  View.filter = Filter::Pixel` (or `Filter::Smooth`). When default window
      scaling (`View.reset`) is active and `View.filter` is non-crisp, only this
      `  View.filter = …` line is printed (no `View.window` line).
- **Per-span state lines:**
  - Spans containing zero listed draws (for example a GPU block whose branches
    all emitted `MN_DRAW_NOTHING`) emit no `View.state(...)` line.
  - Each `draws` or `draws from N` page tracks state transitions independently
    starting from the frame's default state `(layer: 0, screen, View.filter)`.
    Before any listed draw whose `(layer, camera, filter)` state differs from
    the current page state, print one compact state line:
    ```
    midnight: drive:   View.state(layer: 0, camera: Camera2D(x: 160.0, y: 100.0, zoom: 1.5, angle: 0.0))
    midnight: drive:   Draw.image(135.5, 44.5, CAR, 2.0, Color(235, 76, 66, 255), angle: 0.0, z: 48.0)
    midnight: drive:   View.state(layer: 10, camera: screen, filter: Filter::Crisp)
    midnight: drive:   Draw.text(8.0, 8.0, "SKIDS 14", 12.0, Color(255, 255, 255, 255))
    ```
  - Rules for `View.state(...)` fields (in fixed canonical order `layer:`,
    `camera:`, `filter:`):
    - `layer:` is always printed when a state line appears.
    - `camera:` prints `Camera2D(x: X, y: Y, zoom: Z, angle: A)` (matching
      `Camera2D.to_s`, 64-bit `Float` text form via `mn_sb_float`) when the span
      has a camera, or `screen` when returning from a camera to screen/view
      space (omitted if no camera is active and the previous page state was also
      screen).
    - `filter:` prints `Filter::Crisp` / `Filter::Pixel` / `Filter::Smooth`
      whenever the span's filter differs from the frame's `View.filter` (or when
      returning from a per-system override back to `View.filter`).
  - `tests/render/mod.rs` resets its active `(layer, camera, filter)` to the
    frame's default state `(0, screen, View.filter)` at each `draws from N:`
    header so concatenated pages never bleed a camera across a page boundary.
- **Per-draw `z:` formatting:** Whenever a draw was written with `z:`, append
  `, z: <f32>` after `Color(...)` (and after `, angle: <f32>` when both `angle:`
  and `z:` were written), formatted by Midnight's shortest-32-bit float rule
  (matching `angle:` from Spec 0014; `z: -0.0` prints as `-0.0` while sorting
  equal to `+0.0`). Draws without `z:` print unchanged.

#### JSON format (`docs/json.md`, `format: 3` preserved)

Per `docs/json.md`'s Stability rules, all new members are optional additive
fields, preserving `format: 3`:

- **`window_opened`:** adds optional `"resizable":false` directly after
  `"driven"` when opened with `resizable: false` (omitted when `true`).
- **`draws` answer** (exact member order:
  `"kind","name","command","line","tick","frame_tick","width","height","background",["view"],["states"],"count","from","draws"`):
  - Optional `"view"` object (present when scaling is non-default or `View.filter`
    is non-crisp), exact key order `"mode",["width","height"],["letterbox"],["filter"]`:
    ```json
    "view":{"mode":"integer","width":320,"height":200,"letterbox":[4,4,10,255],"filter":"Pixel"}
    ```
    (`"mode"` is `"fit"`, `"integer"`, `"expand"`, or `"window"`; `"width"` and
    `"height"` present for `fit`/`integer`/`expand`; `"letterbox"` present for
    `fit`/`integer`; `"filter"` present when not `"Crisp"`. When `"mode"` is
    `"window"`, `"width"`, `"height"`, and `"letterbox"` are omitted and
    `"filter"` is required.)
  - Optional `"states"` array (present when at least one listed draw on **this
    page** uses a non-default `(layer, camera, filter)` state), **per-page**,
    deduplicated, ordered by first appearance among listed draws on that page
    (spans with zero listed draws produce no entry). Each entry has exact key
    order `"layer",["camera"],["filter"]`, where `"camera"` has exact key order
    `"x","y","zoom","angle"` (encoded via `mn_json_float`, so non-finite values
    encode as `"NaN"`, `"Infinity"`, `"-Infinity"`), omitted for screen-space,
    and `"filter"` is omitted when equal to `View.filter`.
  - On each draw object in `"draws"`:
    - Optional `"z"` (`Float32` via `mn_json_float32`, preserving `-0.0` and
      encoding non-finite values as `"NaN"`, `"Infinity"`, `"-Infinity"`) after
      `"angle"` (or `"color"`), present only when `z:` was written.
    - Optional `"state"` (integer index into this page's `"states"`), last,
      present when the draw uses a non-default state (omitted for default state
      `(layer 0, screen, View.filter)`).
- Every `tests/json_lines/mod.rs` round-trip check reconstructs the exact text
  form from JSON (and vice versa), verifying strict key ordering and parity.

#### Bounded pixel determinism (`docs/language.md` and `tests/render/mod.rs`)

- **Exact (unchanged):** Simulation state, `View.*`, `Mouse.*`, `Camera2D`
  conversions, `draws` text/JSON, and every `Filter::Crisp` pixel (`±0` opaque,
  `±1` per translucent draw, 1-ULP edge tie allowance).
- **Smoothed (`Filter::Pixel` / `Filter::Smooth`):**
  - Fully opaque interior pixels (`cov == 1.0`, `a == 255`, and for images
    unblended `w.x ∈ {0, 1} && w.y ∈ {0, 1}`) give **exact (`±0`)** bytes on
    every device and reset that pixel's cumulative tolerance to `0`.
  - Uncovered exterior pixels (`cov == 0.0`) change nothing (`±0`).
  - Partial-coverage analytic edge pixels (`0 < cov < 1`) and filtered image/text
    pixels (`0 < w.x < 1 || 0 < w.y < 1 || 0 < edge_cov < 1`) may differ from
    the reference formula by at most **`±2` per draw** on each of R, G, B (covering
    native GPU `f32` `sqrt`/div/FMA rounding plus premultiplied ROP quantization).
  - `tests/render/mod.rs` mirrors the exact viewport, `Camera2D`, `Filter::Pixel`,
    and `Filter::Smooth` formulas in Rust `f32` (skipping parsed draws with
    `z: NaN`) and verifies every `window_drawn` capture across scales `1`,
    `1.25`, `1.5`, and `2` on both software (`llvmpipe`) and hardware GPUs.

---

### Examples and harness updates

- **`examples/catch.12am`** (+ `.drive`, `.draws`, `.out`): Replace the 28-line
  manual `zoom`/`left`/`top`/`field_rect`/`field_text` helpers and manual
  playfield rectangle with `Window.background = Color(16, 16, 32)`,
  `View.letterbox = Color(4, 4, 10)`, `View.integer(320, 200)`, and
  `Window.open("Catch", 640, 400, resizable: false)`.
- **`examples/drift.12am`** (+ `.drive`, `.draws`, `.out`): Replace the 16-line
  manual `zoom`/`left`/`top` helpers and per-draw `* k` math with
  `View.expand(320, 200)`, `View.filter = Filter::Pixel`, a `Time.alpha`-interpolated
  `Camera2D` following the course/cars, separate layered `render system`s for
  track/skids/cars (`z:`-sorted or layered) and crisp HUD (`, layer: 10, filter:
  Filter::Crisp`), and `Window.open("Drift", 640, 400)`.
- **`examples/sparks.12am`**: Update its six `when:` system headers to `, when:`
  (keeping `.drive`, `.out`, `.draws`, and `.stats` unchanged).
- **`examples/flock.12am`**: Kept unchanged as the 100,000-entity zero-download
  GPU canary (verifying `examples/flock.stats` and byte-for-byte legacy parity).
- **`window_drawn` `.out` scale-invariance rule:** Because `window_drawn` runs
  every `tests/run` and `examples` program with `draws` before `capture` at
  scales `1`, `1.25`, `1.5`, and `2` and compares every run's `stdout` against a
  single `.out` file, programs tested by `window_drawn` keep their `stdout` and
  simulation state independent of `View.scale` and fractional `View.expand`
  rounding; tests that print `View.scale`/`View.width`/`Mouse.x` under scale
  changes live in dedicated `.drive` tests without a `draws`+`capture` pair (or
  assert via `resource`/`draws` at explicit `scale` commands).
- **`src/bin/midnight-eval/`**: Update `draws.rs` and `grade.rs` so the harness
  parses the new optional `View.*` / `View.state(...)` lines, `, z: ...`, and
  render-system header clauses (`cargo test --test harness` stays green).

---

### Compiler and runtime architecture touchpoints

- **Frontend (`src/parser.rs`, `src/ast.rs`, `src/source.rs`):**
  - Parse `sys_clauses` (`when:`, `layer:`, `camera:`, `filter:`) on `SystemDecl`
    with uniform leading `,`, source order preserved, `condition()` for `when:`
    vs. `expr()` for other clauses, `bare_argument()` suppression before system
    header clauses, missing-comma-before-first-clause, updated `if`/`unless`
    header labels, missing-comma-between-clauses, empty-clause, and
    trailing-comma diagnostics.
  - Inject synthetic `<built-in>` declarations for `View` (when window-enabled,
    with `letterbox: Color = Color(0, 0, 0, 255)` and `filter: Filter =
    Filter::Crisp`), `Camera2D` (always available like `Color`), and `Filter`
    (always available like `Key`).
- **Checker, `midnight tidy`, & Effects (`src/check.rs`, `src/check/{decls,members,stmts,exprs,render,gpu,effects}.rs`, `src/tir.rs`):**
  - Generalize `Window.open` to accept optional trailing `resizable: Bool` and
    `Draw.*` to accept multiple trailing named options (`angle:`, `z:`),
    recording `angle`, `z`, and `z_before_angle` on `tir::StmtKind::Draw`.
  - Validate `View.fit/integer/expand/reset` (including `Mode::Maybe` tail
    statements in `src/check/stmts.rs`), `View.letterbox`/`View.filter`
    writability, `View.width`/`height`/`scale` read-only rules, `Window.resizable?`,
    `Camera2D` methods (`world_x`/`world_y`/`view_x`/`view_y`), and constant-expression
    rules.
  - **Spec 0017 bare-call & `midnight tidy` integration:** Writing
    `View.reset()`, `Window.resizable?()`, or
    `View.width()`/`height()`/`scale()`/`letterbox()`/`filter()` with empty `()`
    produces the standard zero-argument error and records a `call_parens` edit
    for `midnight tidy` (matching `World.run()`, `Window.open?()`, and resource
    fields). `Camera2D()` is a struct constructor and keeps its parentheses
    (`midnight tidy` leaves it untouched).
  - Enforce render-system-only placement and transitive read-only purity on
    `layer:`, `camera:`, `filter:`, traverse all four `Option<tir::Body>` header
    clauses across `check::finish`, `render::check`, `effects::analyze`,
    `tir::visit::program`, `Capabilities::of` (`render_uses_alpha` and
    `ordinary_trig`), `plan`, `loops`, and `emit`. Keep `z:` loops eligible for
    `Run::Cores`, classify `View.letterbox`/`filter` writes under Rule 2 and
    `View.fit`/`integer`/`expand`/`reset` under Rule 6 (`Deed::View*`), and
    reject `z:` in `gpu render system`.
  - Add toolkit alias diagnostics (`Camera`, `Camera2d`, `View.size`,
    `View.scale_mode`, `Draw.camera`, `Draw.layer`, `smooth:`, `depth:`,
    `order:`, `z_index:`).
- **Codegen (`src/emit.rs`, `src/emit/{stmt,expr}.rs`, `src/emit/gpu/`):**
  - Emit `_Static_assert`s for extended `MnWindow`, new `MnView` (`double width,
    height, scale; MnColor letterbox; uint8_t filter;`), `MnCamera2D`, and
    `MN_FILTER_COUNT == 3`. Exclude `window.view` from `drive_resources()`.
  - For `Camera2D` methods, pass `(window ? R_View.width * 0.5 : 0.0, window ?
    R_View.height * 0.5 : 0.0)` into `mn_camera2d_world_x`/`world_y`/`view_x`/
    `view_y` so non-window programs never reference `MnView` or
    `midnight_window_state.c`.
  - Emit render-system header evaluation (`when:` short-circuit, then `layer:`,
    `camera:`, `filter:` in source order, setting active render state with
    defaults for omitted clauses via `mn_window_render_state` before running the
    system body).
  - Emit `mn_draw_*_z` only when `z:` is written, leaving pre-0.18 generated C
    and WGSL unchanged for programs using none of the new features.
  - Update `src/plan.rs`, `src/loops.rs`, and `src/json.rs`.
- **C Runtime (`runtime/`):**
  - `runtime/midnight_rt.h`: `MnWindow.resizable`, `MnView`, `MnCamera2D`,
    `MnFilter` (`MN_FILTER_COUNT = 3`), `mn_window_open(..., bool resizable,
    MnLoc)`, `mn_view_*`, `mn_camera2d_*`, `mn_window_render_state`,
    `mn_draw_*_z`; update stale `word 7` comment (`Time.alpha`).
  - `runtime/midnight_trig.c`: define `mn_camera2d_world_x`/`world_y`/`view_x`/
    `view_y` using exact 64-bit `mn_cos`/`mn_sin` (so non-trig programs never
    link `mn_cos`/`mn_sin`), and update `AGENTS.md` accordingly.
  - `runtime/midnight_drive.c`: add `"View"` to built-in resource refusals.
  - `runtime/midnight_window.h`/`.c`: `bool resizable` parameter on
    `mn_window_show`, conditionally omitting `SDL_WINDOW_RESIZABLE`.
  - `runtime/midnight_window_state.c`: viewport geometry calculation, `Mouse`
    view-space mapping and edge cases (`!win.open`, pre-motion `(0, 0)`,
    `blur`/`close` `input_release_all()`, window-point `drive_input`),
    `MnViewState` table, layer ordering, opt-in sidecar `z:` 4-pass stable LSD
    radix sort, `DrawSpan.nan_z` split, zero-download GPU span interleaving,
    updated `draws` text/JSON and `window_opened` info.
  - `runtime/midnight_loops.c`: 1:1 paired per-piece `(MnDraw, MnPieceKey)`
    tracking (lazily backfilled on first `z:` draw in a piece), merged in
    ascending piece order inside `loop_join`.
  - `runtime/midnight_render.h` & `runtime/midnight_render_2d.c`: `MnViewState`
    and viewport fields on `MnFrame`/`MnSpan`, 80-byte `MnUniform2D` with
    dynamic uniform buffer offsets (`hasDynamicOffset = true`), `u32_sincosf`
    camera trig, `setScissorRect` letterboxing + dedicated screen-space slot and
    `+ 1` record sizing for synthetic opaque `Window.background` fill (without
    counting in `mn_gpu_uploads`), `Filter::Crisp` `fs` and lazy
    `win.shapes_smooth` (`fs_smooth`, `One / OneMinusSrcAlpha`) with analytic
    shape coverage (Sutherland-Hodgman triangle box area) and premultiplied 2×2
    sprite/text filtering, and full state restoration inside `records_send`.
- **Window & Test Harness (`tests/window/compositor.sh`, `tests/window/test.sh`,
  `tests/render/mod.rs`, `tests/json_lines/mod.rs`, `tests/suite.rs`):**
  - Add `MIDNIGHT_COMPOSITOR_TILE=1` opt-out in `tests/window/compositor.sh`
    (omitting the catch-all `for_window [title=".*"] floating enable, move
    position 0 0` rule) used by the new tiling-vs-fixed Sway test in
    `tests/window/test.sh` without altering existing window tests.
  - Update `tests/render/mod.rs` (per-page state reset, `z: NaN` skip, exact
    viewport/`Camera2D`/`Filter` reference renderer), `tests/json_lines/mod.rs`,
    and `compare_draws` in `tests/suite.rs`.

---

### Implementation slices

1. **Slice 1 — Fixed window size (`resizable: false`) & Sway tiling test.**
   Checker/TIR/tidy/emit for `Window.open(..., resizable: Bool)` and
   `Window.resizable?`; `mn_window_open`/`mn_window_show` `SDL_WINDOW_RESIZABLE`
   control; `MIDNIGHT_WINDOW=info` (`fixed` / JSON `"resizable": false`);
   headless `resize`/`scale` tests; `MIDNIGHT_COMPOSITOR_TILE=1` opt-out and
   Sway compositor test proving resizable windows tile while `resizable: false`
   windows auto-float and ignore `swaymsg resize set`.
2. **Slice 2 — Logical `View` scaling, `View.letterbox`, `Mouse` view mapping &
   `Camera2D` value struct.**
   Built-in `View` resource (`fit`/`integer`/`expand`/`reset`, `width`/`height`/
   `scale`/`letterbox`/`filter`, `midnight tidy` rules, `MIDNIGHT_DRIVE`
   `resource View` refusal, renaming the user `resource View` in
   `tests/run/when_gpu_render_stats.12am`), `Filter` enum, `Camera2D` struct +
   64-bit `world_x`/`world_y`/`view_x`/`view_y` in `midnight_trig.c`
   (`ordinary_trig` and `zoom <= 0` runtime error), exact viewport math &
   `Mouse` inverse mapping (all lifecycle edge cases), `tests/fail` and
   `tests/run` suites (headless `resize` + `scale 1.25/1.5/2` + letterbox `mouse
   move` + `Camera2D` round-trips).
3. **Slice 3 — Uniform system header clauses (`when:`, `layer:`, `camera:`,
   `filter:`) & per-draw `z:` sorting (CPU, split loops, GPU zero-readback).**
   Parser (uniform leading comma across all clauses, `bare_argument()` guard,
   and edge-case diagnostics), migrating existing `when:` headers
   (`examples/sparks.12am`, `tests/*/when_*`,
   `tests/fail/{spawn_nested_parens,call_empty_parens_window_images}`, and
   inline fixtures in `tests/suite.rs`), checker, purity, all four
   `Option<tir::Body>` header traversals (`render_uses_alpha`, `ordinary_trig`,
   `effects`, `plan`, `loops`), TIR `StmtKind::Draw` written-order options,
   C/GPU emit, `MnViewState` table, layer sorting, opt-in sidecar `z:` + 4-pass
   stable LSD radix sort, `DrawSpan.nan_z` split, 1:1 paired split-loop merge
   (`midnight_loops.c`), zero-download GPU span interleaving, updated `draws`
   text & JSON (`format: 3`), `tests/json_lines/mod.rs`, `compare_draws`, and
   `src/bin/midnight-eval/` updates.
4. **Slice 4 — 2D GPU renderer (`SHAPE_WGSL` camera/viewport, dynamic offsets,
   `setScissorRect`, analytic AA & premultiplied 2×2 filtering) + CPU reference
   renderer (`tests/render/mod.rs`).**
   Implement 80-byte `MnUniform2D` dynamic uniform offsets, `records_send` state
   restoration, dedicated-slot letterbox + opaque background fill (zero-CPU-draw
   safe, zero `mn_gpu_uploads` inflation), `u32_sincosf` camera trig,
   `Filter::Crisp` exact camera/viewport path, lazy `win.shapes_smooth`
   (`fs_smooth`, `One / OneMinusSrcAlpha`) with analytic shape coverage
   (Sutherland-Hodgman triangle area) and premultiplied 2×2 `Pixel`/`Smooth`
   image & text filtering; mirror all formulas, per-page state reset, `z: NaN`
   skip, and `±2` smoothed-edge bounds in `tests/render/mod.rs`; verify
   `window_drawn` across scales `1`, `1.25`, `1.5`, `2` and all 4 `(MN_TEXT,
   MN_IMAGES)` bind-group permutations on software (`llvmpipe`) and hardware
   GPUs.
5. **Slice 5 — Examples, benchmarks, documentation, skill & Outcome.**
   Modernize `examples/catch.12am` and `examples/drift.12am` (+ `.drive`/`.draws`/
   `.out`), verify `examples/flock.12am` zero-download stats and pre-0.18
   codegen/output parity, bump version to `0.18.0`, update `docs/language.md`
   (Midnight `0.18`), `docs/json.md`, `README.md`, `AGENTS.md`,
   `skills/midnight/SKILL.md` (`<= 150` lines), `tests/COVERAGE.md`, verify full
   `cargo test`, `nix flake check`, `nix run .#gpu-test`, and
   `nix run .#window-test`, and write this spec's Outcome.

---

## Acceptance Criteria

1. **Optional fixed window size & tiling-WM auto-float:**
   - `Window.open(title, w, h, resizable: false)` compiles, sets
     `Window.resizable? == false`, prints `, fixed` in `MIDNIGHT_WINDOW=info`
     and `"resizable":false` in JSON `window_opened`, and still allows headless
     `resize` and `scale`.
   - Under a real Sway headless compositor with `MIDNIGHT_COMPOSITOR_TILE=1`
     (no catch-all `floating enable` rule), `swaymsg -t get_tree` confirms a
     resizable `320×200` window lands in tiled `nodes` at the output size while
     a `resizable: false` `320×200` window lands in `floating_nodes` at
     `320×200` and keeps its `320×200` geometry after `swaymsg resize set 400
     300`.
2. **Logical `View` scaling across all HiDPI scales:**
   - `View.fit(w, h)`, `View.integer(w, h)`, `View.expand(w, h)`, and
     `View.reset` produce exact documented `View.width`, `View.height`,
     `View.scale`, viewport rectangles, scissor clipping (no bleed into bars),
     and distinct `View.letterbox` vs. `Window.background` fills (including on
     tick-0 empty and GPU-only frames with `Window.background.a = 0`, without
     inflating `MIDNIGHT_GPU=stats` uploads) across window resizes and scales
     `1`, `1.25`, `1.5`, and `2`.
   - `View.integer(320, 200)` scales by exact whole physical pixels (e.g., `k = 3`
     with zero bars at `640×400` points @ `1.5×` HiDPI = `960×600` pixels) and
     falls back cleanly to fractional `fit` when the framebuffer is smaller than
     `320×200` pixels.
3. **Unified `Mouse` view-space mapping:**
   - Under `fit`, `integer`, and `expand`, `Mouse.x`, `Mouse.y`,
     `MousePressed.x/y`, and `MouseReleased.x/y` (including synthetic releases
     on `blur` and `close`) match the exact 64-bit affine inverse of the active
     viewport rectangle; clicks in letterbox bars remain unclamped and still
     emit `MousePressed`/`MouseReleased`, while `Mouse.inside?` is `false` in
     bars and `true` inside `[0, View.width) × [0, View.height)`.
   - Before `Window.open`, before first pointer motion after `Window.open`, and
     after `WindowClosed`, `Mouse.x`/`Mouse.y` avoid `NaN` and preserve the
     documented defaults/last values.
4. **`Camera2D` math, interpolation, and rendering:**
   - `Camera2D(x: ..., y: ..., zoom: ..., angle: ...)` round-trips
     `world_x`/`world_y` and `view_x`/`view_y` identically across CPU platforms
     (using exact 64-bit `mn_cos`/`mn_sin`, linking cleanly in both trig and
     non-trig programs), panics cleanly on `zoom <= 0` in conversion methods,
     and covers zero pixels on `zoom <= 0` or non-finite fields when rendering.
   - A `render system` reading `Time.alpha` in its `camera:` header clause
     sets `render_uses_alpha = true`, renders deterministically at any `render
     ALPHA`, and matches the CPU reference renderer across pan, zoom, and
     non-zero camera rotation for all six `Draw.*` primitives (including rotated
     rects, rotated images, and `Draw.text`).
5. **Coarse `layer:` and per-draw `z:` sorting (CPU, split loops, GPU):**
   - Multiple `render system`s and `gpu render system`s targeting explicit
     `layer:` values render in ascending `layer` order with source-order
     tie-breaking; `when: false` skips evaluating `layer:`, `camera:`, `filter:`,
     and the body; omitted header clauses reset to defaults on every render
     system.
   - Per-draw `z:` sorts ascending within its layer with stable emission-order
     tie-breaking (handling `-0.0 == +0.0` with `-0.0` preserved in `draws`,
     `±Infinity`, `NaN` last and covering no pixels, mixed `z:` and non-`z:`
     draws inside one split `every`, and multi-archetype Y-sorting), yields
     bit-identical `draws` and pixels across `MIDNIGHT_THREADS=1`,
     `MIDNIGHT_THREADS=8,small,reverse,jitter`, and TSan, and passes
     `midnight loops` as `cores` when otherwise independent.
   - `gpu render system` supports `layer:`, `camera:`, and `filter:` with **zero
     CPU–GPU downloads** (`MIDNIGHT_GPU=stats` and `midnight plan`), including
     when an unsorted GPU span shares a `layer:` with `z:`-sorted CPU draws;
     `z:` inside a `gpu render system` produces the documented compile error.
6. **2D analytic AA and premultiplied 2×2 filtering (`Filter`):**
   - `Filter::Crisp` matches the Midnight 0.17 exact pixel rule (`±0` opaque,
     `±1` translucent).
   - `Filter::Pixel` and `Filter::Smooth` pass `window_drawn` against the CPU
     reference renderer in `tests/render/mod.rs` across scales `1`, `1.25`,
     `1.5`, and `2`, and across all 4 `(MN_TEXT, MN_IMAGES)` bind-group
     permutations, on both software (`llvmpipe`) and hardware GPUs within `±0`
     for opaque interiors and `±2` per draw for partial-coverage/filtered edges
     (verified for rects, rotated rects under rotated cameras and anisotropic
     `View.fit`, circles, sub-pixel lines, triangles, rotated/zoomed sheet
     frames with transparent edges verifying zero sheet bleeding and zero dark
     halos, and 6×12 bitmap text including rotated cameras), including across
     `records_send` multi-chunk flushes.
7. **Observability, JSON `format: 3`, and zero regression on pre-0.18 programs:**
   - Every valid pre-0.18 test program (after updating `system NAME when:` to
     `system NAME, when:` and renaming the user `View` resource in
     `tests/run/when_gpu_render_stats.12am`) produces byte-for-byte identical
     `draws` text and JSON output (`format: 3`), unchanged
     `examples/flock.stats`, unchanged `examples/sparks.{out,draws,stats}`, and
     zero extra CPU/GPU memory transfers (`midnight plan`).
   - `MIDNIGHT_DRIVE` `resource View` is refused as built in.
   - `tests/json_lines/mod.rs` verifies exact text/JSON round-trip parity for
     every new `window_opened` and `draws` field (including paginated
     `draws from N` pages, empty GPU spans, non-finite `Camera2D` fields, and
     `"mode":"window"` with non-crisp `View.filter`).
8. **Frontend diagnostics, `midnight tidy`, and compile-time safety:**
   - `tests/fail/` covers every new diagnostic: invalid `Window.open` options,
     `View.*` mutations inside `render system`/`gpu system`/header clauses,
     `Camera2D` methods inside GPU blocks, `Camera2D` in GPU query components,
     missing comma before the first system header clause (including pre-0.18
     `system name when:`), missing comma between clauses,
     duplicate/empty/trailing-comma/unknown clauses, `layer:`/`camera:`/
     `filter:` on simulation systems, `z:` in `gpu render system`, invalid
     `Draw.*` option combinations, and toolkit alias hints.
   - `midnight tidy` fixes empty `()` on `View.reset()`, `Window.resizable?()`,
     and `View.*()` fields while leaving `Camera2D()` untouched.
9. **Examples, documentation, skill, and full verification:**
   - `examples/catch.12am` and `examples/drift.12am` use `View`, `Camera2D`,
     `layer:`, and `Filter` cleanly (removing all manual scaling boilerplate)
     and pass headless `.drive`/`.draws` and compositor checks;
     `examples/sparks.12am` uses `, when:` with unchanged `.out`, `.draws`, and
     `.stats`.
   - `Cargo.toml` is `0.18.0`, `docs/language.md` is Midnight `0.18`,
     `docs/json.md`, `README.md`, `AGENTS.md`, `tests/COVERAGE.md`, and
     `skills/midnight/SKILL.md` (`<= 150` lines) are updated.
   - `cargo test`, `cargo test --test harness`, `cargo clippy --all-targets --
     -D warnings`, `cargo fmt --check`, `nix flake check`, `nix run .#gpu-test`,
     and `nix run .#window-test` all pass.

---

## Outcome

Implemented in Midnight **0.18.0** (JSON `format` stays `3`).

### Verification

- **Fixed window size & tiling-WM auto-float:**
  Added optional trailing `resizable: Bool` on `Window.open`, read-only
  `Window.resizable?` (`midnight tidy` strips `Window.resizable?()`),
  `SDL_WINDOW_RESIZABLE` flag handling in `runtime/midnight_window.c`, `, fixed`
  / `"resizable":false` info & JSON output, `MIDNIGHT_COMPOSITOR_TILE=1` in
  `tests/window/compositor.sh`, and `window_fixed_floats_in_tiling_wm` in
  `tests/window/test.sh`.
- **Logical `View`, `Mouse` view mapping, `Filter`, & `Camera2D`:**
  Added built-in `View` (`fit`, `integer`, `expand`, `reset`, `width`, `height`,
  `scale`, `letterbox`, `filter`), `Filter` (`Crisp`, `Pixel`, `Smooth`), and
  `Camera2D` (with exact 64-bit `world_x`/`world_y`/`view_x`/`view_y` in
  `runtime/midnight_trig.c`, `zoom <= 0` runtime panic, GPU rejection, and
  unified 64-bit affine inverse `Mouse` mapping including unclamped letterbox
  clicks and lifecycle defaults). Refused `MIDNIGHT_DRIVE` `resource View`.
- **Uniform system header clauses & per-draw `z:` sorting:**
  Implemented comma-separated `, when:`, `, layer:`, `, camera:`, and
  `, filter:` system header clauses across parser, checker, purity, TIR,
  `plan`, `loops`, and codegen; migrated existing `when:` headers; added
  optional `z:` across all six `Draw.*` statements (with written-order
  evaluation alongside `angle:`, rejected in `gpu render system`, allowed on
  `Run::Cores` split loops); implemented `MnViewState` interning, stable layer
  and LSD-radix `z:` sorting, lazy split-loop key sidecar in
  `runtime/midnight_loops.c`, `z: NaN` omission, zero-download GPU span
  interleaving, and updated `draws` text & JSON (`format: 3`) with round-trip
  checks in `tests/json_lines/mod.rs` and `src/bin/midnight-eval/draws.rs`.
- **2D GPU renderer & CPU reference renderer:**
  Implemented 80-byte dynamic `MnUniform2D` slots, `u32_sincosf` camera
  projection, letterbox clear + dedicated-slot opaque `Window.background` fill
  (zero upload inflation) + hardware `setScissorRect`, `records_send` state
  restoration on multi-chunk flushes, `Filter::Crisp` exact path, and lazy
  premultiplied `win.shapes_smooth` (`fs_smooth`) with pixel-space analytic
  coverage (including Sutherland-Hodgman triangle area) and premultiplied 2×2
  `Pixel`/`Smooth` image & text filtering. Mirrored all formulas, per-page
  state reset, `z: NaN` omission, and `±0` opaque / `±2` smoothed-edge bounds
  in `tests/render/mod.rs`, adding `view_render_{shapes,text,images,all}` (all
  four `(MN_TEXT, MN_IMAGES)` bind-group permutations) and
  `window_records_flush_restores_state`.
- **Examples, docs, skill, and full verification:**
  Modernized `examples/catch.12am` and `examples/drift.12am` (+ `.draws`),
  kept `examples/flock.stats` and `examples/sparks.{out,draws,stats}` unchanged,
  bumped `Cargo.toml` / `Cargo.lock` to `0.18.0`, updated `docs/language.md`,
  `docs/json.md`, `README.md`, `AGENTS.md`, `skills/midnight/SKILL.md` (150
  lines), and `tests/COVERAGE.md`.
- **Test results:**
  490 compiler unit tests, 154 integration suite tests, 96 eval harness tests,
  `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`,
  `nix flake check` (all 10 checks: `package`, `clippy`, `rustfmt`, `nixfmt`,
  `evals`, `gpu` 14/14 on `llvmpipe` including 400 `window_drawn` captures and
  `window_records_flush_restores_state`, `tsan` 2/2 with 186 programs + pool
  stress, `window` 9/9 + `window_fixed_floats_in_tiling_wm`),
  `nix run .#gpu-test` (14/14 on hardware GPU including 400 `window_drawn`
  captures and `window_records_flush_restores_state`), and
  `nix run .#window-test` (smoke + smoke-debug + 9/9 + tiling-WM auto-float)
  all pass cleanly.

### Differences from the design

- In `fs_smooth` (`runtime/midnight_render_2d.c`) and `tests/render/mod.rs`,
  the 1D box-filter coverage intervals (`clamp(min(x + 0.5, hi) - max(x - 0.5,
  lo), 0.0, 1.0)`) use the algebraically equivalent cancellation-free form
  `clamp(min(0.5, hi - x) + min(0.5, x - lo), 0.0, 1.0)` to avoid 1-ULP
  exponent-boundary cancellation below `1.0`, and opaque `Draw.image` outputs
  (`out.a >= 0.99999`) snap to exact `n / 255.0` in 32-bit float precision
  before hardware blending so tinted opaque sprites remain exact (`±0`) across
  GPU blend units.
- Added an optional compile-time `-DMN_RECORDS_CAP` guard in
  `runtime/midnight_render_2d.c` used only by
  `window_records_flush_restores_state` to exercise multi-chunk `records_send`
  pass reopening deterministically.
