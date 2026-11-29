# 0015 — Render and renderer decoupling

- **Status:** implemented
- **Depends on:** 0018

## Goal

In Midnight 0.14, simulation and rendering are coupled one-to-one inside
`World.tick`: `Draw.*` statements stand inside ordinary `system` and
`gpu system` blocks alongside state mutations, frames are rendered once per
tick at `Time.dt`, a slow render slows down the simulation, high-refresh
displays show uneven frame cadences without interpolation, and
`runtime/midnight_window.c` mixes SDL 3 windowing, swapchain presentation and
the 2D shape renderer in one file.

After this spec, simulation and rendering are separate phases with a
compiler-enforced boundary and a decoupled runtime renderer:

```ruby
WHITE = Color(255, 255, 255)

component Ball
  x: Float32
  y: Float32
  prev_x: Float32
  prev_y: Float32
  dx: Float32
  dy: Float32
end

system move
  every Ball do |b|
    b.prev_x = b.x
    b.prev_y = b.y
    b.x += b.dx * Time.dt
    b.y += b.dy * Time.dt
    if b.x < 4.0 || b.x > 316.0
      b.dx = -b.dx
      b.x = b.x.clamp(4.0, 316.0)
    end
    if b.y < 4.0 || b.y > 196.0
      b.dy = -b.dy
      b.y = b.y.clamp(4.0, 196.0)
    end
  end
end

render system show
  Draw.rect(0, 190, 320, 10, Color(40, 40, 60))
  every Ball do |b|
    rx = Math.lerp(b.prev_x, b.x, Time.alpha)
    ry = Math.lerp(b.prev_y, b.y, Time.alpha)
    Draw.circle(rx, ry, 4, Color(255, 200, 0))
  end
end

Window.background = Color(16, 16, 32)
Window.open("Balls", 320, 200)
spawn Ball(20, 30, 20, 30, 120, 90)
World.run
```

Five pieces fit together as one design:

1. **First-class render systems.** Programs draw in `render system`,
   `gpu render system` and `strict gpu render system` declarations (with
   `render` reserved alongside `gpu` and `strict`). `Draw.*` statements are
   valid only inside render systems and helper `def`s reachable only from
   them. The compiler enforces transitively that render systems are strictly
   read-only over simulation state: no component writes, no resource writes,
   no `Time.dt` writes, no structural ECS operations, no `emit` or `on`, no
   `rand` or `srand`, no `puts` or `print`, and no lifecycle calls.
2. **Interpolation with `Time.alpha`, `Math.lerp` and `Math.lerp_angle`.**
   Render systems read `Time.alpha` (`Float`), which is in `[0.0, 1.0)`
   during real-time decoupled `World.run` and `1.0` in headless, driven and
   manual `World.tick` runs. Reading `Time.alpha` outside render systems is
   a compile error so display timing can never leak into simulation.
   Endpoint-exact `Math.lerp(a, b, t)` and shortest-arc
   `Math.lerp_angle(from, to, t)` work identically across ordinary 64-bit
   code, split loops, plain GPU systems and strict GPU systems.
3. **Decoupled fixed-timestep `World.run` and lazy headless rendering.**
   While a window is shown and not driven, `World.run` runs a single-threaded
   integer-nanosecond fixed-timestep accumulator loop: simulation systems
   consume exact `Time.dt` quanta (with conservative refresh snapping and a
   spiral-of-death cap), while render systems run at the display's refresh
   rate (preferring `Mailbox` → `Fifo` → `Immediate`, pacing non-blocking
   modes to the display's refresh rate via SDL 3, skipping 0-tick re-renders
   when no render system reads `Time.alpha`, and skipping rendering while the
   window is hidden). In headless mode, ticks run simulation systems only and
   render systems run lazily on demand for `draws`, `capture` or `render`.
4. **Deterministic interpolation inspection in `MIDNIGHT_DRIVE`.** A new
   window drive command `render` / `render ALPHA` (`ALPHA` in `0` to `1`)
   runs render systems at the requested `Time.alpha` so `draws` and `capture`
   can test mid-tick interpolated frames deterministically without a display.
5. **Three-way C runtime split.** `runtime/midnight_window.c` splits into
   `midnight_window.c` (SDL 3 windowing, OS input, `WGPUSurface` and
   swapchain blit), `midnight_render.c` (offscreen frame target, command
   encoder orchestration, capture readback and pass dispatch) and
   `midnight_render_2d.c` (the 2D `SHAPE_WGSL`, font and image pass). Build
   flags decouple accordingly (`-DMN_RENDER` needs only `MIDNIGHT_GPU_FLAGS`
   for headless capture; `-DMN_WINDOW_SHOW` adds SDL 3 via
   `MIDNIGHT_WINDOW_FLAGS`), establishing clean pass boundaries for future
   view/camera, post-processing and 3D renderers.

### How this serves the principles

- **Agents write, people review.** Simulation and rendering are visually
  distinct in the source (`system` vs. `render system`), and there is one
  obvious place to draw. Endpoint-exact `Math.lerp` and shortest-arc
  `Math.lerp_angle` remove two recurring floating-point and branch-cut bugs
  without hiding state.
- **The domain is in the language.** Because the compiler owns the ECS and
  effect summaries, it enforces render-vs-simulation isolation statically
  across arbitrary helper functions, automatically splits pure CPU render
  `every` loops across cores, keeps `gpu system` → `gpu render system` data
  resident in GPU memory with zero transfers, and skips redundant 0-tick
  re-renders when no render system reads `Time.alpha`.
- **Fast by construction.** Headless fast-forward ticks (`tick 1000`) run
  zero render work and trigger zero GPU-to-CPU downloads for CPU render
  systems. Shown heavy frames run multiple simulation ticks per display frame
  rather than slowing simulation down, and `gpu render system` reads GPU
  component buffers directly on the device.
- **Observable and repeatable.** Because render systems cannot write any
  simulation state, a program's simulation output is bit-for-bit identical at
  30 FPS, 60 FPS, 144 FPS, 240 FPS, hidden and headless. `draws` and
  `capture` are pure functions of `(world_state, Time.alpha)`, defaulting to
  `1.0` after each tick and testable at any `ALPHA` in `[0, 1]` via `render
  ALPHA`.
- **Errors teach.** Placing `Draw.*` or `Time.alpha` in simulation code,
  writing simulation state in a render system (directly or through a helper
  function), or writing `render gpu system` / `strict render system` each
  produce a one-line diagnostic that says what to write instead.
- **The syntax is Midnight's own.** Before 1.0, reserving `render` and
  requiring `Draw.*` inside render systems is a clean breaking change that
  leaves one obvious way to structure windowed programs.
- **Grown by building things in it.** Decoupled rendering and a modular C
  renderer boundary are the foundation required by The View (camera, layers,
  logical size, smoothing), visual quality passes, and future 3D rendering.

One principle is worked against, and the design answers it: restricting
`Draw.*` to render systems and reserving `render` break pre-0.15 windowed
programs, and adding `render system`, `Time.alpha`, `Math.lerp` and
`Math.lerp_angle` adds to `docs/language.md`. Before 1.0, eliminating
tick-coupled drawing avoids maintaining two competing drawing models, and
`docs/language.md` and `skills/midnight/SKILL.md` (at most 150 lines) stay
tight by replacing the old tick-coupled drawing rules rather than layering a
second model beside them.

## Scope

- Reserved keyword `render` and system declarations `render system NAME`,
  `gpu render system NAME`, `strict gpu render system NAME`.
- Restricting `Draw.*` statements strictly to render systems (and helper
  `def`s reachable only from render systems), and requiring `Window.open`
  whenever a program declares a render system or draws.
- Compiler-enforced read-only purity for render systems (directly and
  transitively across called `def`s), with zero resource-write exceptions
  (`Window.background` remains writable in top-level and simulation systems
  only).
- Read-only `Time.alpha` (`Float`), readable only inside render systems and
  helper `def`s reachable only from them; in `[0.0, 1.0)` in decoupled
  `World.run` and `1.0` in headless, driven and manual `World.tick` runs.
- Endpoint-exact `Math.lerp(a, b, t)` and shortest-arc
  `Math.lerp_angle(from, to, t)` across ordinary 64-bit code, constants,
  split loops, plain GPU systems and strict GPU systems.
- Single-threaded integer-nanosecond fixed-timestep accumulator loop in
  shown, undriven `World.run`; 1:1 paced tick+render (`Time.alpha = 1.0`) in
  manual `World.tick`; lazy on-demand rendering in headless mode (synchronous
  on shown driven windows).
- Presentation preference `Mailbox` → `Fifo` → `Immediate`, SDL 3
  display-refresh pacing for non-blocking modes, hardened `win.hidden` wake
  on focus gain, pre-encode hidden/size-match checks and non-fatal `Timeout`
  handling.
- Window drive command `render` / `render ALPHA` (`ALPHA` in `0`..`1`) in
  `MIDNIGHT_DRIVE` and sessions (text and JSON `format` 3).
- Three-way C runtime split (`midnight_window.h`/`.c`,
  `midnight_render.h`/`.c`, `midnight_render_2d.c`) and decoupled build flags
  (`-DMN_RENDER` with `MIDNIGHT_GPU_FLAGS` alone; `-DMN_WINDOW_SHOW` adding
  `MIDNIGHT_WINDOW_FLAGS`).
- Updates to `midnight plan`, `midnight loops`, JSON (`format` stays 3),
  `src/bin/midnight-eval/grade.rs`, all existing repo tests/benchmarks, and
  all examples (with `Time.alpha` interpolation added to `examples/drift.12am`
  and `examples/flock.12am`, and `def render` renamed in
  `examples/bounce.12am`).
- The reference becomes Midnight 0.15 and the compiler 0.15.0.

## Non-goals

- Compiler-managed automatic previous-state tracking (`prev(c)` or
  `interpolated component`). Programs store previous values explicitly in
  components or resources.
- Mutable render-only state (`render resource`, `render component`) or
  display-rate cosmetic state.
- `Draw.clear(color)` or writing `Window.background` inside render systems.
- Explicit `World.render` statement for manual loops (manual `World.tick`
  remains 1:1 paced tick+render at `Time.alpha = 1.0`).
- A dedicated render thread or cross-frame pipelined rendering.
- Direct `libwayland-client` linking for `wl_surface.frame` callbacks.
- User-facing VSync or FPS-cap APIs (`Window.vsync`, `MIDNIGHT_WINDOW` cap
  override flags).
- Cameras, layers, logical scaling, fixed window sizes, MSAA/smoothing,
  post-processing, custom pixel shaders or 3D drawing (all served by later
  specs building on this architecture).
- Evals runs (no design question requires an eval spike; existing harness
  parsers and self-tests are updated to stay green).

## Design

### Foundational vs. deferrable choices

Foundational choices fixed by this spec (user-facing forms and runtime
contracts that future specs build on):

1. **System phase syntax and `Draw.*` placement.** `render` is a reserved
   keyword used before `system`: `render system NAME`, `gpu render system
   NAME` and `strict gpu render system NAME`. `Draw.*` is valid only inside
   render systems and functions reachable exclusively from render systems.
2. **Compiler-enforced read-only render systems.** Render systems (and every
   function they call) cannot mutate simulation state (components, resources,
   `Time.dt`, structural ECS state, event cursors, RNG, stdout or program
   lifecycle). Simulation output never depends on display refresh rate or
   whether a frame is rendered.
3. **`Time.alpha` contract and interpolation helpers.** `Time.alpha` is a
   read-only `Float` visible only in render systems and functions reachable
   only from them, in `[0.0, 1.0)` during live decoupled `World.run` and
   `1.0` in headless, driven and manual `World.tick` runs. `Math.lerp` and
   `Math.lerp_angle` are exact at `t = 0.0`, `t = 1.0` and `a == b`, across
   CPU 64-bit, GPU 32-bit and `strict gpu`.
4. **Tick-boundary determinism for input and window size.** Desktop events
   are pumped every display frame for OS responsiveness and occlusion/close
   handling, but `Keyboard`, `Mouse`, `Window.width`/`height`/`pixel_width`/
   `pixel_height`/`focused?` and window/input events change only when a
   simulation tick begins.
5. **Three-way C runtime boundary.** Platform windowing/input/swapchain
   (`midnight_window`), offscreen target/pass orchestration/readback
   (`midnight_render`) and pass backends (`midnight_render_2d`) are distinct
   compilation units; rendering and headless `capture` have zero dependency
   on SDL 3 or `WGPUSurface`.
6. **Deterministic `MIDNIGHT_DRIVE` interpolation command.** `render` /
   `render ALPHA` (`0`..`1`) evaluates render systems at `Time.alpha = ALPHA`
   without modifying simulation state; `draws` and `capture` lazily evaluate
   at `1.0` after ticks when `render` has not been issued.

Deferrable choices (additive in later specs without changing any program
written to this spec): opt-in automatic previous-state tracking, isolated
mutable `render resource` state, `Draw.clear(color)`, `World.render`,
cameras/layers/view scaling/MSAA (`0016`), post-processing passes, 3D passes
(`midnight_render_3d.c`), user VSync/FPS-cap knobs, Wayland `wl_surface.frame`
sync, and a pipelined render thread.

---

### Language syntax and grammar

`render` is added to the reserved keywords in `src/lexer.rs` and
`docs/language.md`:

```
break case component def do else elsif emit end enum event every false gpu
if loop next on print puts render require resource return self spawn strict
struct system tag then true unless until when while
```

The system declaration grammar becomes:

```
system = [ "strict" ] [ "gpu" ] [ "render" ] "system" IDENT NL block "end"
```

Valid headers:

| Declaration | Phase | Execution |
| ----------- | ----- | --------- |
| `system name` | simulation | CPU (independent `every` loops split across cores) |
| `gpu system name` | simulation | GPU compute (CPU split fallback) |
| `strict gpu system name` | simulation | Exact 32-bit GPU compute (CPU strict split fallback) |
| `render system name` | render | CPU, read-only (independent `every` loops split across cores) |
| `gpu render system name` | render | GPU compute, read-only (CPU split fallback) |
| `strict gpu render system name` | render | Exact 32-bit GPU compute, read-only (CPU strict split fallback) |

Invalid modifier combinations parse far enough to give one-line teaching
diagnostics:

| Written | Diagnostic message | Label / hint |
| ------- | ------------------ | ------------ |
| `strict system name` | `` `strict` applies to a `gpu system` `` | ``write `strict gpu system name` `` |
| `strict render system name` | `` `strict` applies to a `gpu render system` `` | ``write `strict gpu render system name` `` |
| `render strict system name` | `` `strict` applies to a `gpu render system` `` | ``write `strict gpu render system name` `` |
| `render gpu system name` | `` `gpu` comes before `render` `` | ``write `gpu render system name` `` |
| `render strict gpu system name` | `` `strict gpu` comes before `render` `` | ``write `strict gpu render system name` `` |
| `gpu strict system name` / `gpu strict render system name` | `` `strict` comes before `gpu` `` | ``write `strict gpu system name` `` / ``write `strict gpu render system name` `` |
| `render` as a name (variable, function, field, parameter) | `` `render` is a keyword and can't be used as a name `` | matches `gpu` and `strict` keyword-name diagnostics |
| `render` as a misplaced modifier (e.g. `render def`) | `` `render` can only appear before `system` `` | ``write `render system name` `` |

System names continue to share one namespace with functions and other systems
(a simulation system and a render system may not share a name).

`ast::SystemDecl` and `tir::System` each gain `pub render: bool`.

---

### Render-system rules and static isolation

#### Execution order

Simulation systems run in source order (files in `require` order) during
each tick. Render systems run in source order (files in `require` order)
during each render pass. A render system declared above a simulation system
still runs in the render phase, after simulation systems.

A program that declares any `render system` (ordinary or GPU) **has a
window** (even if its body contains no `Draw.*` yet). In `src/source.rs`
(`with_builtins`), `TokenKind::Kw(Kw::Render)` triggers window built-in
injection alongside `WINDOW_NAMES`, so a file declaring any render system
always has `Window` and the window built-ins in scope. Declaring a render
system (or writing a `Draw.*` statement) without `Window.open` anywhere in
the program is a compile error:

- If a `Draw.*` statement exists and there is no `Window.open`: existing
  diagnostic at the first draw (`nothing opens a window for \`Draw.X\` to draw in`).
- If a render system exists with no `Draw.*` and no `Window.open`: diagnostic
  at the first render system's name:
  ``nothing opens a window for `HEADER NAME` to draw in`` (where `HEADER` is
  `render system`, `gpu render system` or `strict gpu render system`) with
  hint ``open one with `Window.open(title, width, height)` ``.

#### Where `Draw.*` and `Time.alpha` may stand

`Draw.*` (`Draw.rect`, `Draw.circle`, `Draw.line`, `Draw.triangle`,
`Draw.text`, `Draw.image`) and `Time.alpha` are **render-only constructs**:

- Allowed inside a `render system`, `gpu render system` or
  `strict gpu render system` (subject to existing GPU draw rules inside GPU
  render blocks: no `Draw.text`, and draws directly in the outer `every` or a
  branch of it, not in inner loops, nested `every` or called functions).
- Allowed inside a `def` (function or struct/component method) **only when
  every caller path reaches that `def` from a render system** — i.e., calling
  a `def` that directly or transitively draws or reads `Time.alpha` from a
  simulation `system`, a `gpu system`, top-level code, a constant
  initializer or a field default is a compile error.
- A `def` (even if uncalled) that directly or transitively uses **both** a
  render-only construct (`Draw.*` or `Time.alpha`) and a render-forbidden
  effect (mutation, structural ECS op, `emit`/`on`, `rand`/`srand`,
  `puts`/`print`, `clock`/`sleep`/`exit`, or lifecycle call) is a compile
  error, because it can never be called from either simulation or render
  systems. Fixed-point effect summaries handle direct and mutual recursion
  without infinite loops.
- `Time.alpha` in a constant initializer or field default reports
  `"not a constant expression"` from `constant_form()` like `Time.tick`,
  `Time.dt` and `Time.elapsed`. Direct `Draw.*` or `Time.alpha` in a
  simulation `system`, `gpu system` or top-level code is a compile error at
  the statement or expression:

| Mistake | Diagnostic | Label |
| ------- | ---------- | ----- |
| `Draw.X` in simulation `system` / `gpu system` / top-level | `` `Draw.X` can only be used in a `render system` `` | ``move drawing into a `render system` or `gpu render system` `` |
| Calling `def f` (which draws) from sim / top-level | `` `f` draws and can only be called from a `render system` `` | `called from simulation code here` (+ `note:` pointing to the `Draw.*` inside `f` and call chain) |
| `Time.alpha` in simulation `system` / `gpu system` / top-level | `` `Time.alpha` can only be read in a `render system` `` | ``interpolation `Time.alpha` is only available during rendering`` |
| Calling `def f` (which reads `Time.alpha`) from sim / top-level | `` `f` reads `Time.alpha` and can only be called from a `render system` `` | `called from simulation code here` (+ `note:` pointing to `Time.alpha` inside `f`) |
| Assigning `Time.alpha = ...` | ``can't assign to `Time.alpha` `` | `only the runtime sets the interpolation fraction` |

#### Read-only isolation (what a render system may and may not do)

Inside a `render system`, `gpu render system` or `strict gpu render system`,
and transitively inside every `def` it calls:

- **Allowed:**
  - Reading component fields via `every` parameters, `e[C]`, `e.has?(C)`,
    `e.alive?` and `World.count` (within GPU rules for `gpu render system`).
  - Reading constants, resource fields, `Time.tick`, `Time.dt`,
    `Time.elapsed`, `Time.alpha`, `Window.*`, `Keyboard.*` and `Mouse.*`
    (within GPU rules for `gpu render system`: `Keyboard.*`/`Mouse.*`
    queries remain forbidden in GPU systems as in 0.14).
  - Creating and mutating local variables (including local lists: `xs.push`,
    `xs.pop`, `xs.clear`, `xs.delete_at`, `xs[i] = v`).
  - Pure expressions, operators, `Math.*` (including `Math.lerp` and
    `Math.lerp_angle`), string formatting, image/sheet operations, control
    flow (`if`, `unless`, `case`, `while`, `until`, `loop`, `times`, `upto`,
    `downto`, `list.each`, `next`, `break`, `return`).
  - `Draw.*` statements (within GPU rules for `gpu render system`).
- **Forbidden (compile error at the offending construct; when reached through
  a `def`, error at the construct with a `note:` naming the render system and
  the call chain, matching `src/check/gpu.rs`'s reach notes):**
  - Assigning to any component parameter of an `every` (`pos.x = ...`,
    `pos = ...`, `pos.xs.push(...)`), including compound assignments (`+=`,
    `-=`, etc.).
  - Assigning to `e[C]` or any field/element of `e[C]` (including list
    mutators on a component's list field).
  - Assigning to any resource field (`Score.points = ...`,
    `Score.points += 1`, `Window.background = ...`, `Score.xs.push(...)`).
  - Assigning to `Time.dt`.
  - Structural operations: `spawn`, `despawn`, `add`, `remove`.
  - Events: `emit`, `on`.
  - Random numbers: `rand`, `rand(n)`, `srand` (forbidden in both CPU
    `render system` and `gpu render system` so one rule applies to all render
    systems).
  - Output, wall-clock and lifecycle: `puts`, `print`, `clock`, `sleep`,
    `exit`, `World.stop`, `World.tick`, `World.run`, `Window.open`.

Example diagnostics:

```
error: a `render system` cannot modify component `Position`
  --> game.12am:22:5
   |
22 |     pos.x += 1.0
   |     ^^^^^^^^^^^^ render systems are read-only; move state changes into a `system`

error: a `render system` cannot modify resource `Window`
  --> game.12am:18:3
   |
18 |   Window.background = Color(10, 20, 30)
   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ set `Window.background` at top level or in a `system`

error: `on` cannot be used in a `render system`
  --> game.12am:20:3
   |
20 |   on Hit do |hit|
   |   ^^ handle events in a `system` and store state in components or resources

error: `rand` cannot be used in a `render system`
  --> game.12am:25:9
   |
25 |     r = rand
   |         ^^^^ compute random values in a `system` so rendering stays repeatable
```

For `gpu render system` and `strict gpu render system`:
- Every existing rule of `gpu system` (and `strict gpu system`) also applies:
  body is one or more `every` statements; plain 32-bit values; no strings,
  lists, `Draw.text`, `e[C]`, `has?`, `alive?`, `World.count`, `break`
  leaving outer `every`, `return` in block, or draws in inner loops/nested
  `every`/functions; strict 32-bit rules when `strict`.
- In addition, outer `every` component parameters are read-only (writing one
  gives the render-system read-only error) and `rand` / `rand(n)` are
  forbidden.
- Because a `gpu render system` writes no component columns, every component
  column it touches is read-only (`Column { write: false, overwrite: false }`)
  and does not force 4-byte component alignment widening (`wide` only widens
  components written by a GPU block, unchanged).

**Interaction with `src/check/gpu.rs` and call-graph traversal:**
- Update `src/check/gpu.rs` hints for render systems: `Draw.text` always
  hints ``draw text in a `render system` `` (never an ordinary `system`);
  non-`every` statements in a `gpu render system` hint ``in a `render system` ``.
- Enforce phase rules before (or deduplicated against) GPU-draw rules:
  `Draw.*` in a simulation `gpu system` reports only the phase error
  (`` `Draw.X` can only be used in a `render system` ``), not secondary
  GPU-draw-placement errors. Inside a `gpu render system`, component writes,
  resource writes, `rand` and `srand` report only the render-system
  read-only/purity error, never `gpu.rs`'s simulation write/`srand` hints.
- Both render-only reachability (`Draw.*`, `Time.alpha`) and render-purity
  checking walk all function calls in `tir::Stmt` and `tir::Expr`, including
  `StmtKind::CompoundAssign { op: CompoundOp::Method(func), .. }`.

#### Multi-core splitting in CPU `render system`s

Independent `every` loops inside a CPU `render system` follow the exact rules
of "Several cores" in `docs/language.md`. Because a render system cannot
write components, resources or `Time.dt`, and cannot use `spawn`, `on`,
`rand`, `puts` or `print`, any `every` in a CPU `render system` that uses
plain values (no `String` — including `Draw.text` — and no lists), does not
use `break`/`return` out of the `every`, and does not break rule 7 (reading a
GPU-named component via `e[C]` or nested `every`) is automatically classified
as `cores` and splits across threads with piece-local draw joining in
visiting order.

---

### `Time.alpha`, `Math.lerp` and `Math.lerp_angle`

#### `Time.alpha`

`Time` gains one read-only `Float` field:

| Field | Type | Meaning |
| ----- | ---- | ------- |
| `Time.alpha` | `Float` | Fraction of the current tick interval for rendering: in `[0.0, 1.0)` during live decoupled `World.run`, `1.0` in headless, driven and manual `World.tick` runs, or the value given to `render ALPHA`. Read-only; render systems only. |

- `tir::TimeField` gains `Alpha`.
- In `runtime/midnight_rt.h`, `MnTime` gains `double alpha;` (initialized to
  `1.0`).
- In GPU blocks (`src/emit/gpu/layout.rs`, `runtime/midnight_gpu_host.c`):
  uniform header word 7 (`WORD_ALPHA = 7`, previously unused zero padding in
  the 8-word `HEADER`) carries `(float)mn_time.alpha` (`Ty::F32`). `HEADER`
  stays 8 words (32 bytes), adding zero overhead to GPU simulation blocks.
- In a `strict gpu render system`, `Time.alpha` is passed as
  `(float)mn_time.alpha` in uniform word 7 like `Time.dt` and `Time.elapsed`;
  subnormal flushing applies inside strict arithmetic, comparisons and
  conversions as defined in "Strict GPU systems" in `docs/language.md`.
- `Time.alpha` has weight 0 in `midnight loops` (same as `Time.tick`,
  `Time.dt`, `Time.elapsed`).

#### `Math.lerp(a, b, t)`

Linear interpolation between `a` and `b` by fraction `t`. All three arguments
are `Float` (`Int` converts to `Float`); return type is `Float`. Allowed
everywhere `Math.sqrt` is allowed: ordinary 64-bit code, constant
expressions, split loops on several cores, plain GPU systems and
`strict gpu` systems.

Exact mathematical definition (C++20 P0811R3 `std::lerp`, no FMA):

1. If any of `a`, `b` or `t` is `NaN` (tested via IEEE 754 bits
   `(bitcast<u32>(v) & 0x7fffffffu) > 0x7f800000u` in GPU code), return
   `NaN`.
2. If `(a <= 0.0 && b >= 0.0) || (a >= 0.0 && b <= 0.0)`:
   return `t * b + (1.0 - t) * a`.
3. If `t == 1.0`:
   return `b`.
4. Otherwise let `x = a + t * (b - a)`:
   if `(t > 1.0) == (b > a)` return `(b > x ? b : x)` else return
   `(b < x ? b : x)` (using explicit comparisons rather than hardware
   `min`/`max` so `NaN` produced by `x` — such as
   `Math.lerp(1.0, 1.0, Infinity)` or `Math.lerp(Infinity, Infinity, 0.5)` —
   propagates identically across C, WGSL and strict GPU devices).

Properties guaranteed across ordinary 64-bit C (`-ffp-contract=off`), CPU
32-bit GPU fallback, WGSL 32-bit and `strict gpu` (where every `+`, `-`, `*`
and comparison uses the existing strict `F::arith` / `F::cmp` lowering with
`mn_z` barriers on GPU and `mn_strict_enter()` FTZ on CPU):

- **Exact endpoints:** for all finite `a` and `b`, `Math.lerp(a, b, 0.0) == a`
  and `Math.lerp(a, b, 1.0) == b` (including large-difference pairs such as
  `a = 1e8, b = 1.0` where `a + (b - a) * 1.0` fails in `Float32`).
- **Exact stationary identity:** for all finite `a` and `t`,
  `Math.lerp(a, a, t) == a` (stationary entities never jitter by 1 ULP).
- **Monotonic and bounded:** for finite `a <= b` and `0.0 <= t1 <= t2 <= 1.0`,
  `a <= Math.lerp(a, b, t1) <= Math.lerp(a, b, t2) <= b`.
- **Extrapolation:** values of `t` outside `[0, 1]` extrapolate linearly and
  monotonically.

#### `Math.lerp_angle(from, to, t)`

Shortest-arc linear interpolation between angles `from` and `to` (in radians)
by fraction `t`. All three arguments are `Float` (`Int` converts to `Float`);
return type is `Float`. Allowed everywhere `Math.lerp` is allowed (ordinary
64-bit, constants, split loops, plain GPU and `strict gpu`).

Exact definition (pure arithmetic, no trig calls, no FMA):

1. If `from` or `to` is non-finite (`NaN`, `Infinity`, `-Infinity`, tested
   via IEEE 754 bits `(bitcast<u32>(v) & 0x7fffffffu) < 0x7f800000u` in GPU
   code), or `t` is `NaN` (tested via IEEE 754 bits in GPU code), return
   `NaN`.
2. If `t == 0.0`, return `from`.
3. If `t == 1.0`, return `to`.
4. If `from == to` and `t` is finite, return `from`.
5. Let `tau = 2.0 * PI` (exact 64-bit `6.2831853071795864769` in ordinary
   code; exact 32-bit `6.283185482025146484375f` in GPU code) and `pi = PI`
   (`3.14159265358979323846` / `3.1415927410125732421875f`).
6. Let `delta = to - from`.
7. If `delta > -pi && delta <= pi`, set `diff = delta` (exact fast path with
   full 24-bit `Float32` precision and no modulo). Otherwise compute
   `d = delta % tau` using Midnight's floored floating-point modulo
   (`mn_float_mod` in 64-bit; 32-bit GPU `%` in plain GPU; strict 32-bit `%`
   in `strict gpu`), yielding `d` in `[0, tau]` (or `NaN` on overflow), and
   set `diff = d > pi ? d - tau : d` (in `(-pi, pi]`, breaking exact
   half-turn ties `+pi` / `-pi` consistently to `+pi`).
8. Return `from + diff * t`.

Properties:

- Interpolates smoothly across the `±π` branch cut (`Math.lerp_angle(3.1,
  -3.1, 0.5)` crosses `+π`, never `0.0`).
- Exact at `t == 0.0` (`from`), `t == 1.0` (`to`), and `from == to` (`from`,
  stationary rotated sprites never jitter).
- Bit-identical across every CPU and GPU in ordinary 64-bit and `strict gpu`
  code.
- Weight in `midnight loops` / CPU splitting: `Math.lerp` has weight **4**
  (arithmetic helper); `Math.lerp_angle` has weight **8** (matches `%` /
  `Math` functions).
- Teaching diagnostics for common aliases: `lerp`, `mix`, `lerp_angle`,
  `Math.mix`, `Math.angle_lerp`, `Math.slerp_angle` (when the program
  declares no function by that name) hint `Math.lerp(a, b, t)` or
  `Math.lerp_angle(from, to, t)`.

---

### Runtime execution model: decoupled loop, pacing and headless mode

#### Program structure in `runtime/midnight_rt.h`

`MnProgram` separates simulation systems from render systems and carries the
compiler's `render_uses_alpha` flag:

```c
typedef struct MnProgram {
    const MnComponentInfo *components;
    uint32_t component_count;
    const MnEventInfo *events;
    uint32_t event_count;
    /* Simulation systems, in the order a tick runs them. */
    void (*const *systems)(void);
    uint32_t system_count;
    /* Render systems, in the order a frame runs them. */
    void (*const *render_systems)(void);
    uint32_t render_system_count;
    /* True when any render system (or function it reaches) reads Time.alpha. */
    bool render_uses_alpha;
    void (*drop_globals)(void);
    const char *version;
    const MnResourceInfo *resources;
    uint32_t resource_count;
} MnProgram;
```

In `src/emit.rs`, the `mn_gpu_submit()` lookahead (`next` system is CPU)
applies within each phase separately: within `systems[]` (simulation) and
within `render_systems[]` (render).

#### One simulation tick vs. one render pass

- **One simulation tick (`sim_tick()`):**
  1. Clear per-tick input edges (`mn_window_input_clear()`).
  2. In driven mode, run drive commands until `tick` lets a tick run
     (`mn_drive_tick_begin()`).
  3. Apply pending window resize/close and buffered input events to
     `Window`, `Keyboard`, `Mouse` and built-in events
     (`mn_window_tick_apply()`). When `win.closing` closes the window here,
     clear `win.frame_dirty = false` alongside `list_clear(&drawing.list)`
     and `list_clear(&drawing.frame)`. (When called from undriven
     `World.tick` on a shown window, pace to `Time.dt` and poll SDL events
     first.)
  4. Print deferred GPU stats for the previous tick (`mn_gpu_stats_line()`).
  5. Clear `win.frame_dirty = false`, set `mn_world.in_tick = true`, run
     `program->systems[0..system_count]`, and restore `mn_world.in_tick =
     false`. Clearing `win.frame_dirty` before running simulation systems
     guarantees that a mid-tick `exit` never leaves a stale `frame_dirty`
     flag from an earlier unrendered tick.
  6. If `MN_GPU_SYSTEMS`, call `mn_gpu_tick_end()` (submits any open GPU
     simulation compute pass, waits for GPU compute completion, marks stats
     pending).
  7. Increment `mn_time.tick++` and `mn_time.elapsed += mn_time.dt`.
  8. Discard aged events (`events_discard`, advance `mark`).
  9. If a window is open, mark `win.frame_dirty = true` (a new simulation
     state exists that has not been rendered yet).
  10. When `win.open && win.shown` and the tick was driven
      (`mn_drive_is_active()`), if this is the final tick of `tick` /
      `tick N` (`mn_drive_tick_is_last()`) or `mn_world.stop_requested` is
      set: call `mn_window_render(1.0)` and `mn_window_present(&frame)`
      **before** step 11, so any render-system runtime error happens before
      `tick` answers and the desktop displays the completed frame before
      `ready`.
  11. Answer pending `tick` drive command if finished (`mn_drive_tick_end()`).
  12. When called from undriven manual `World.tick` (`mn_tick`) while
      `win.open && win.shown && !win.hidden`, call `mn_window_render(1.0)`
      and `mn_window_present(&frame)` right after `sim_tick()`.

- **One render pass (`mn_window_render(double alpha)`):**
  1. Guard: only runs while `win.open` is true.
  2. If `MN_GPU`, call `mn_gpu_device_wait()` before overwriting the next
     GPU draw-record slot (ensuring any previous frame's render pass has
     finished reading the previous slot and preventing >1 frame queued on the
     GPU).
  3. Set `mn_time.alpha = alpha` and clear `drawing.list`.
  4. Set `mn_world.in_tick = true`, run
     `program->render_systems[0..render_system_count]`, and restore
     `mn_world.in_tick = false` (defense-in-depth guard alongside static
     checks; render systems cannot call `World.tick`/`World.run`/
     `Window.open`).
  5. Restore `mn_time.alpha = 1.0`.
  6. Snapshot `window_frame()` (records `frame_width`, `frame_height`,
     `frame_point_width`, `frame_point_height`, `frame_background`,
     `frame_tick = mn_time.tick`, increments `frame_number`, swaps
     `drawing.list` ↔ `drawing.frame`, flips `drawing.slot ^= 1u`, clears
     `win.frame_dirty = false`).
  7. GPU compute-to-render handoff: if any `gpu render system` ran in step 4,
     its compute commands remain in `gpu.encoder` (no CPU wait before
     rendering). Neither `mn_window_present()` nor `mn_render_read()` calls
     `mn_gpu_device_wait()` before recording the 2D pass: they rely on step 2
     above for prior-frame completion and on
     `mn_gpu_device_submit_commands()` flushing `gpu.encoder` directly ahead
     of the 2D pass without a CPU stall in between. When a headless
     `render [ALPHA]` drive command completes (or before `mn_gpu_stats_line()`
     prints a tick's stats), call `mn_gpu_device_submit()` so standalone
     headless `render` GPU dispatches are submitted in that tick's stats
     window rather than leaking into the next tick.

#### Mode matrix (`World.run`, `World.tick`, headless, driven, hidden)

| Execution mode | Simulation ticks | Render pass & presentation | `Time.alpha` |
| -------------- | ---------------- | -------------------------- | ------------ |
| **Shown, undriven `World.run`** | Fixed-timestep integer-ns accumulator loop (`0..8` ticks per display frame) | Runs at display refresh rate while visible (skipped on 0-tick frames if `!render_uses_alpha`; skipped while hidden or on 0-tick resize mismatch) | `acc_ns / dt_ns` in `[0.0, 1.0)` |
| **Shown, undriven `World.tick`** | 1 tick, paced to `Time.dt` (when `Time.dt > 0.0`) | 1 render + present if visible (skipped if hidden) | `1.0` |
| **Shown, driven (`MIDNIGHT_DRIVE`)** | Stepped by `tick` / `tick N` commands (unpaced) | Synchronous render + present on the final tick of `tick` / `tick N` before answering `tick` (and on `render [ALPHA]`) | `1.0` (or `ALPHA` on `render ALPHA`) |
| **Headless (`MIDNIGHT_WINDOW=headless`), driven or undriven** | Unpaced; simulation systems only | **Lazy:** render pass does NOT run during `tick`; runs on demand once when `draws`, `capture` or `render [ALPHA]` is called (cached until next tick or `render`) | `1.0` (or `ALPHA` on `render ALPHA`) |
| **No window open** | Unpaced; simulation systems only | None | `1.0` |

#### Fixed-timestep accumulator loop in shown, undriven `World.run`

When `World.run` runs while a window is open, shown, and not driven:

1. **Clock and initialization:** Uses `CLOCK_MONOTONIC` in `int64_t`
   nanoseconds (`last_ns`, `acc_ns`, `next_present_ns`, `bool presented =
   false`). Define `dt_ns_of(dt)` as `dt < 1e9 ? max(1, (int64_t)(dt * 1e9))
   : 10^18`. On every entry to `World.run` (never reusing `World.tick`'s
   `win.due`), initialize `last_ns = now_ns`, `next_present_ns = now_ns`, and
   `acc_ns = (mn_time.dt > 0.0) ? dt_ns_of(mn_time.dt) : 0` so the first
   simulation tick runs immediately on frame 0 (matching 0.14's immediate
   first tick).
2. **Compute `dt_ns`, pace, and handle hidden windows:**
   - Read `dt = mn_time.dt` and compute `dt_ns = (dt > 0.0) ? dt_ns_of(dt) : 0`.
   - If `win.hidden`: skip rendering and surface acquire completely. If
     `dt_ns > 0 && acc_ns < dt_ns`, sleep
     `min(dt_ns - acc_ns, 16_666_667)` ns (flushing `stdout` first, via
     `clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME)` on Linux or
     `nanosleep` on macOS) so `mn_window_poll` still wakes promptly on unhide
     or close even when `Time.dt` is large.
   - Else if the previous loop iteration did not block on a `Fifo` present
     (i.e. present mode is non-blocking `Mailbox`/`Immediate`, **or** `Fifo`
     skipped presenting / timed out so `presented == false`) and
     `render_period_ns > 0`: sleep until `next_present_ns` (advancing
     `next_present_ns` by `render_period_ns` or resetting to `now_ns` when
     behind) **before** polling SDL events, minimizing input-to-photon
     latency and preventing 100% CPU spin on skipped `Fifo` frames.
   - When `Fifo` did present on the previous iteration (`presented == true`),
     VBlank pacing happened in surface acquire/present and no extra sleep is
     needed.
3. **Measure elapsed frame delta and snap:**
   - `raw_ns = now_ns - last_ns` (clamped `>= 0`), `last_ns = now_ns`.
   - When `dt_ns > 0`:
     - **Conservative Glaiel snapping:** if `|raw_ns - dt_ns| <= 200_000`
       (0.2 ms), snap `frame_ns = dt_ns`; else if
       `|raw_ns - dt_ns / 2| <= 200_000`, snap `frame_ns = dt_ns / 2`; else
       `frame_ns = raw_ns`. This eliminates 59.94 Hz vs. 60 Hz phase-wrap
       stutters without distorting 144 Hz, 240 Hz or VRR intervals.
     - **Spiral-of-death delta clamp:**
       `max_frame_ns = max(250_000_000, dt_ns * 8)` (capped at `10^18`),
       `if (frame_ns > max_frame_ns) frame_ns = max_frame_ns;`. Scaling with
       `dt_ns * 8` ensures simulations with large `Time.dt` (such as `0.5` s)
       are never starved by a fixed 250 ms clamp.
     - `acc_ns += frame_ns`.
4. **Poll SDL events (unconditionally, before branching on `dt_ns == 0`):**
   - Call `mn_window_poll(&sizes)` every frame (even on 0-tick frames, when
     `dt_ns == 0`, and while hidden), draining `SDL_PollEvent`, updating
     `win.hidden`, buffering keyboard/mouse/focus events into `input.list[]`,
     recording desktop `sizes` (`win.width`, `win.height`, `win.pixel_width`,
     `win.pixel_height`) and `closed`, updating the display refresh rate on
     `SDL_EVENT_WINDOW_DISPLAY_CHANGED` / `MOVED`, and reconfiguring the
     `WGPUSurface` at most once per frame when pixel size changed (and is
     non-zero).
   - If `sizes.closed` was received and `dt_ns > 0 && acc_ns < dt_ns`,
     advance `acc_ns = dt_ns` so closing the window processes its final
     `WindowClosed` tick immediately rather than waiting for the remainder of
     a tick.
5. **Consume fixed ticks (capped at `MAX_TICKS = 8`):**
   - If `dt_ns == 0` (zero or negative `Time.dt`): run 1 `sim_tick()` (unless
     `mn_world.stop_requested`), then proceed to step 6 with `ticks = 1` and
     `alpha = 1.0` (never divides by zero, never loops infinitely, and still
     polls SDL events every frame).
   - Otherwise:
     - `int ticks = 0;`
     - While `acc_ns >= dt_ns && ticks < 8 && !mn_world.stop_requested`:
       - Run `sim_tick()`.
       - `acc_ns -= dt_ns;`
       - `ticks++;`
       - Re-read `dt = mn_time.dt`; if `!(dt > 0.0)` { `dt_ns = 0;` break; }
         recompute `dt_ns = dt_ns_of(dt)`.
     - If `ticks == 8 && dt_ns > 0 && acc_ns >= dt_ns`: **clear `acc_ns = 0`**
       so a persistently overloaded simulation drops cleanly into smooth slow
       motion instead of pinning at 8 ticks per frame forever.
6. **Render and present (when `win.open && !win.hidden && !mn_world.stop_requested`):**
   - Set `presented = false`.
   - **Pre-render skip guards (checked in `midnight_window_state.c` *before*
     calling `mn_window_render` so skipped frames waste zero CPU or GPU
     render work):** skip both `mn_window_render` and `mn_window_present`
     when:
     - `ticks == 0 && !program->render_uses_alpha && !win.frame_dirty` (0-tick
       frame where nothing can have changed), **or**
     - `win.pixel_width == 0 || win.pixel_height == 0 || win.pixel_width != window->pixel_width || win.pixel_height != window->pixel_height`
       (0-tick interactive drag-resize mismatch before the next tick updates
       `Window` and emits `WindowResized`, waiting at most one `Time.dt`).
   - Otherwise compute `alpha = (dt_ns > 0) ? (double)acc_ns / (double)dt_ns : 1.0`,
     clamped to `[0.0, 1.0)` when `dt_ns > 0` (if rounding yields `>= 1.0`,
     clamp to `nextafter(1.0, 0.0)` so live decoupled frames stay strictly in
     `[0, 1)`).
   - Call `mn_window_render(alpha)` and `presented = mn_window_present(&frame)`
     (returns `false` on hidden, size mismatch, or `Timeout`).
7. **Window closed / non-shown fallback:** If `World.run` is called while no
   window is open, or while headless/driven, it executes the unpaced
   `do { sim_tick(); } while (!mn_world.stop_requested);` loop (where step 10
   of `sim_tick()` handles synchronous render+present on shown driven
   windows).

#### Presentation mode, display refresh rate and hardening

- **Present mode preference (`surface_config` in `runtime/midnight_window.c`):**
  Select the first surface-supported mode in order:
  **`WGPUPresentMode_Mailbox` → `WGPUPresentMode_Fifo` → `WGPUPresentMode_Immediate`**.
  - On Wayland (all drivers and compositors) and Mesa X11, `Mailbox` is
    selected: tear-free via compositor synchronization, never deadlocks when
    hidden on compositors lacking `fifo-v1` or `xdg_wm_base` v6 `suspended`,
    and avoids Wayland `fifo-v1` / `commit-timing-v1` stalls.
  - On macOS Metal and NVIDIA X11 (which do not expose `Mailbox`), `Fifo` is
    selected: tear-free and native to ProMotion and G-Sync, with reliable
    Cocoa `OCCLUDED` / X11 `MINIMIZED` skipping.
- **SDL 3 display refresh query (`mn_window_refresh_ns()`):**
  - Calls `SDL_GetDisplayForWindow(win.window)` and
    `SDL_GetCurrentDisplayMode(display)`.
  - Uses exact rational `refresh_rate_numerator` / `refresh_rate_denominator`
    when both are positive (`(int64_t)den * 1_000_000_000 / num`), otherwise
    `refresh_rate` when `> 0.0f` (`(int64_t)(1e9 / (double)mode->refresh_rate)`),
    otherwise falls back to 60 Hz (`16_666_667` ns).
  - Re-queried whenever `SDL_EVENT_WINDOW_DISPLAY_CHANGED` or
    `SDL_EVENT_WINDOW_MOVED` arrives.
- **Occlusion and timeout hardening:**
  - `mn_window_poll()` sets `win.hidden = false` on
    `SDL_EVENT_WINDOW_FOCUS_GAINED` in addition to `SHOWN`, `RESTORED` and
    `EXPOSED` (guards against Wayland compositors delivering `focused` while
    stale `suspended` remains set).
  - `mn_window_present()` checks `!win.window || win.hidden` and
    `win.config.width == frame->width && win.config.height == frame->height`
    **before** invoking `mn_render_record()`, so skipped frames do zero GPU
    work.
  - `WGPUSurfaceGetCurrentTextureStatus_Timeout` is treated as a non-fatal
    skip-frame (never aborts, never calls `wgpuSurfacePresent`).

---

### Driving and sessions: `render [ALPHA]` and lazy rendering

#### The `render` drive command

A new window command is added to `MIDNIGHT_DRIVE` and sessions (requires an
open window, checked before its argument just like `draws` and `capture`):

| Command | Meaning |
| ------- | ------- |
| `render` | Run the program's render systems at `Time.alpha = 1.0` to build the current frame (and present it when the window is shown). |
| `render ALPHA` | Run the program's render systems at `Time.alpha = ALPHA`, a non-negative decimal number from `0` to `1` with at most eight decimal places: rejects a leading `-` (`words[1][0] == '-'`) before calling `drive_number(words[1], 1, &alpha)` and requires `0.0 <= alpha && alpha <= 1.0`, so `-0`, `-0.0`, `-0.1` and `1.1` are all rejected. |

- **Answer (text):** `midnight: drive: render` or `midnight: drive: render 0.5`
  (the command as written).
- **Answer (JSON, `format` 3):**
  ```json
  {"kind":"answer","name":"render","command":"render 0.5","line":4,"tick":3,"alpha":0.5}
  ```
  (`alpha` is the exact `Float` value: `1.0` for bare `render`.)
- **Errors** (stop a file with status 1; refused in a session):
  - No window open: ``can't `render`: no window is open`` (with the command as
    written, e.g., ``can't `render 0.5`: no window is open``).
  - After `exit` called mid-tick (while `mn_world.in_tick` was true):
    ``can't `render`: the program exited during a tick``.
  - Wrong argument count or value outside `[0, 1]` (including `-0`, `-0.0`,
    negative numbers, or more than 8 decimal places):
    `` `render` takes nothing, or a number from 0 to 1 ``.
- **Effect on `draws` and `capture`:**
  - After `render ALPHA`, `win.frame_dirty` is `false` and `drawing.frame`
    holds the frame rendered at `ALPHA`; subsequent `draws` and `capture`
    inspect that exact frame without re-running render systems.
  - Calling `render 0.0`, `draws`, `render 0.5`, `draws`, `render 1.0`,
    `draws` at the same tick produces three exact frames with zero effect on
    simulation state.
  - Calling `render` before the first tick (`Time.tick == 0`, right after
    `Window.open`) runs render systems against the initial world state at the
    requested `ALPHA`.
- **Default behavior without `render`:**
  - Right after `Window.open` (before any `tick`), `win.frame_dirty` is
    `false` and `drawing.frame` holds the initial empty background frame (so
    `draws` / `capture` before tick 1 still sees 0 draws + background, as in
    0.14).
  - After `tick` / `tick N` in headless mode, `win.frame_dirty` is `true`;
    the first `draws` or `capture` lazily runs `mn_window_render(1.0)`,
    clears `win.frame_dirty`, and answers. A second `draws` or `capture`
    before the next `tick` or `render` reuses the cached frame. If `resize`
    or `scale` is issued between `tick 1` and a lazy `draws`/`capture`
    (`tick 1; resize 400 300; draws`), the lazy render still uses tick 1's
    `Window.width`/`Window.height`, because `resize` and `scale` take effect
    only when the next tick begins.
  - After `tick` / `tick N` on a **shown** driven window, `mn_window_render(1.0)`
    and `mn_window_present(&frame)` run synchronously on the final tick of
    `tick` / `tick N` (before `tick` answers) so the desktop compositor
    displays the updated frame immediately.
  - After `exit` mid-tick (before the tick finished), `win.frame_dirty` was
    cleared at tick start (and in `mn_exit` whenever `mn_world.in_tick` is
    true), so post-exit `draws`/`capture` never invokes render systems on
    half-mutated world state; it inspects the last rendered frame cleanly (or
    the initial empty frame if no frame was rendered before `exit`), and
    explicit post-exit `render` is rejected with
    ``can't `render`: the program exited during a tick``. When `exit` is
    called between ticks at top level (`!mn_world.in_tick`), post-exit
    `render`, `draws` and `capture` all work normally.

---

### Three-way C runtime split and driver flags

`runtime/midnight_window.c` (1,916 lines) is split into three focused
modules with strict dependency boundaries:

```
runtime/midnight_rt.c + runtime/midnight_window_state.c
   (fixed-timestep accumulator loop, input snapshots, drive commands,
    MnFrame construction, render-system dispatch)
        │                                  │
        ▼                                  ▼
runtime/midnight_window.h / .c     runtime/midnight_render.h / .c
  (SDL 3 + WGPUSurface + blit)       (offscreen target + readback + passes)
  • SDL 3 init/window/events         • RGBA8Unorm offscreen target + serial
  • Display refresh rate query       • WGPUCommandEncoder orchestration
  • WGPUSurface acquire/present      • mn_render_read() capture readback
  • BLIT_WGSL (reads render view     • Pass dispatch -> midnight_render_2d.c
    via serial-checked bind group)   • ZERO SDL 3, ZERO WGPUSurface
  • ZERO shape/text/image/2D/3D                 │
                                                ▼
                                     runtime/midnight_render_2d.c
                                       • SHAPE_WGSL, mn_z storage buffer
                                       • MN_TEXT font + glyph expansion
                                       • MN_IMAGES #embed texels + table
                                       • CPU upload + GPU MnGpuRecords pass
                                       • ZERO SDL 3, ZERO WGPUSurface
```

#### Header contracts

- **`runtime/midnight_render.h`** (compiled under `-DMN_RENDER`, never
  included by generated code):
  - Defines `MnSpan`, `MnFrame` (moved from `midnight_window.h`), and:
    - `const char *mn_render_device(struct WGPUSurfaceImpl *surface);`
      — defined in `runtime/midnight_window_state.c` under `#ifdef MN_RENDER`,
      starts the `wgpu-native` device (fitting `surface` when non-NULL;
      called with `NULL` from `mn_render_read` and with `win.surface` from
      `mn_window_show`).
    - `WGPUCommandEncoder mn_render_record(WGPUCommandEncoder encoder, const MnFrame *frame);`
      — ensures the offscreen color texture matches `frame->width × frame->height`
      (incrementing an internal `uint64_t texture_serial` whenever recreated)
      and invokes pass backends (`mn_render_2d_record`) to render `frame`
      into the offscreen texture, returning the active `WGPUCommandEncoder`
      (because 2D record chunking may finish, submit, wait, release and
      replace `encoder` on large frames).
    - `WGPUTextureView mn_render_target_view(uint64_t *serial);`
      — returns the current offscreen texture view and its generation serial
      so `midnight_window.c`'s `BLIT_WGSL` invalidates and rebuilds its
      `blit_group` only when the texture was recreated (removing the sole
      cross-module coupling that previously lived in `frame_texture_drop`).
    - `const char *mn_render_read(const MnFrame *frame, unsigned char *rgba);`
      — starts the device via `mn_render_device(NULL)` if needed, renders
      `frame` via `mn_render_record` if not already held in the offscreen
      texture (without calling `mn_gpu_device_wait()` before recording),
      copies to the readback buffer, submits, waits, maps and writes tightly
      packed RGBA8 bytes.
    - `void mn_render_finish(void);`
      — releases pass backends (`mn_render_2d_finish`), offscreen texture and
      readback buffer.
  - Internal 2D pass contract (declared in `midnight_render.h` or a private
    section of it):
    - `WGPUCommandEncoder mn_render_2d_record(WGPUCommandEncoder encoder, WGPUTextureView target, const MnFrame *frame);`
    - `void mn_render_2d_finish(void);`
- **`runtime/midnight_window.h`** (compiled under `-DMN_WINDOW_SHOW`, never
  included by generated code):
  - Includes `midnight_render.h` and keeps `MnWindowSizes`,
    `mn_window_key`/`button`/`move`/`leave`/`wheel`/`focus`,
    `mn_window_show`, `mn_window_poll`, `mn_window_refresh_ns`,
    `mn_window_is_hidden`, `bool mn_window_present(const MnFrame *frame)`
    (replaces `mn_window_draw`: checks hidden + size match before encoding,
    does not call `mn_gpu_device_wait()` before encoding, calls
    `encoder = mn_render_record(encoder, frame)`, acquires surface texture,
    blits via `mn_render_target_view(&serial)`, submits, presents, and
    returns `true` if presented or `false` if skipped/timed out),
    `mn_window_close`, `mn_window_finish`.

#### Decoupled driver build flags (`src/driver.rs`)

For a program with a window (`capabilities.window == true`):

| `MIDNIGHT_GPU_FLAGS` | `MIDNIGHT_WINDOW_FLAGS` | Flags & files compiled | Capabilities |
| -------------------- | ----------------------- | ---------------------- | ------------ |
| set | set | `-DMN_GPU -DMN_RENDER -DMN_WINDOW_SHOW` + `midnight_gpu.c`, `midnight_png.c`, `midnight_render.c`, `midnight_render_2d.c`, `midnight_window.c` | Shown window + headless `capture` |
| set | unset | `-DMN_GPU -DMN_RENDER` + `midnight_gpu.c`, `midnight_png.c`, `midnight_render.c`, `midnight_render_2d.c` | Headless `capture` works with zero SDL 3; `Window.open` without `headless` fails with `"the program was built without the window flags"` |
| unset | set or unset | None of `-DMN_GPU`, `-DMN_RENDER`, `-DMN_WINDOW_SHOW` (nor `midnight_gpu.c`, `midnight_png.c`, `midnight_render*.c`, `midnight_window.c`) | Headless `draws` works; `capture` and shown windows fail cleanly; GPU systems fall back to CPU |

- `-DMN_TEXT` (`midnight_font.h`) and `-DMN_IMAGES` (`midnight_images.bin`)
  attach to `-DMN_RENDER` (only `midnight_render_2d.c` includes/embeds them).
- Runtime `#ifdef` guards:
  - In `runtime/midnight_gpu_host.c`, replace `#ifdef MN_FRAMES` with
    `#ifdef MN_WINDOW_SHOW` (only builds that can show a window defer adapter
    selection for a `WGPUSurface`).
  - In `runtime/midnight_window_state.c`, guard `window_capture`,
    `mn_render_device` and `mn_render_finish()` with `#ifdef MN_RENDER`, and
    guard `window_show`, `window_pace`, `mn_window_poll`,
    `mn_window_present`, `mn_window_close` and `mn_window_finish()` with
    `#ifdef MN_WINDOW_SHOW`.
- Exact `Message::NoFlags` wording (`src/driver.rs`, `affects: "window"`,
  JSON `format` stays `3`) and `#ifndef MN_RENDER` capture failure:
  - When `window` is true and only `MIDNIGHT_WINDOW_FLAGS` is missing:
    `MIDNIGHT_WINDOW_FLAGS is not set; the window will run only headless`
  - When `window` is true and `MIDNIGHT_GPU_FLAGS` is missing
    (`["MIDNIGHT_GPU_FLAGS"]` or
    `["MIDNIGHT_GPU_FLAGS", "MIDNIGHT_WINDOW_FLAGS"]`):
    `<missing> not set; the window will run only headless, and capture nothing`
  - In `runtime/midnight_window_state.c` under `#ifndef MN_RENDER`:
    `can't capture: the program was built without the GPU flags` (updated in
    `tests/suite.rs` and `docs/building.md`).
- Programs without a window continue to link none of `midnight_window*.c`,
  `midnight_render*.c` or `midnight_png.c`, and programs without GPU systems
  or a window link neither `midnight_gpu*.c` nor `wgpu-native`.

---

### Compiler tools, JSON and eval harness updates

- **`midnight plan` (`src/plan.rs`):**
  - Orders simulation systems in source order, then render systems in source
    order, then `top level` (steady state of one tick + one render frame).
  - `on_gpu` includes every component named as a touched term by any
    `gpu system` OR `gpu render system` (and `src/check/effects.rs`'s
    `gpu_named` includes `gpu render system`s so rule 7 remains sound).
  - A `gpu system` writing component `C` followed by a `gpu render system`
    reading `C` produces **zero** transfer lines (`C` stays on the GPU).
  - A `gpu system` writing `C` followed by a CPU `render system` reading `C`
    produces `download  C  sim -> render draw` (text), and a CPU `system`
    writing `C` followed by a `gpu render system` reading `C` produces
    `upload    C  sim -> render draw`.
  - Text naming of a render stage: `render NAME` (or `strict render NAME`).
  - JSON (`transfer` line, `format` stays `3`): `from` and `to` add optional
    `"render": true` when the stage is a render system (omitted for
    simulation systems):
    `{"system":"show","strict":false,"render":true}`.
- **`midnight loops` (`src/loops.rs`):**
  - Text labels: `render system NAME`, `gpu render system NAME`,
    `strict gpu render system NAME`.
  - `ReasonKind::ReadsGpu` (rule 7) formats as
    ``reads `C`, which the GPU render system `S` uses`` when `S` is a
    `gpu render system` (and ``GPU system `S` `` when `S` is a `gpu system`).
  - JSON (`loop` line, `format` stays `3`): `in` adds optional
    `"render": true` for render systems (omitted for simulation systems):
    `{"system":"show","gpu":true,"strict":false,"render":true}`.
- **`MIDNIGHT_GPU=stats`:**
  - Unchanged line format (`tick N: ...`).
  - In headless mode, because render systems run lazily on demand, ticks
    without `draws`/`capture`/`render` execute only simulation systems and
    count zero render uploads/downloads/submissions/waits. When `draws`,
    `capture` or `render` runs between tick `N` and tick `N+1` (or before
    exit), its render work is counted in tick `N`'s deferred `stats` line,
    consistent with 0.14.
  - In shown, undriven decoupled `World.run`, extra 0-tick render frames
    between ticks fold their render submissions/waits into the next tick's
    `stats` line (documented in `docs/running.md`).
- **Eval harness (`src/bin/midnight-eval/grade.rs`):**
  - Update `declaration()` (source parser) and `is_system_row()` (`midnight
    loops` output parser) to recognize `[strict] [gpu] [render] system NAME`.
- **JSON schema (`docs/json.md`):**
  - `format` stays `3` (all additions are optional members on `transfer`/`loop`
    and a new `answer` command `render`). `tests/json_lines/mod.rs` is updated
    for optional `"render": true` and `render` answers.

---

### What this must not preclude

This design deliberately leaves clean room for all upcoming roadmap work:

1. **The View (camera, layers, logical size, fixed window size,
   MSAA/smoothing):**
   - Camera transforms and logical viewport/letterboxing plug into
     `midnight_render_2d.c`'s uniform buffer and viewport/scissor state
     without changing `midnight_window.c`, the accumulator loop or the
     `render system` model. Because resources are read-only in render
     systems, smooth `Time.alpha` camera tracking in 0016 will either read
     explicit previous/current camera fields into a render-phase view
     statement or apply camera state as a render-pass parameter without
     mutating simulation resources.
   - Layer/sort-key ordering sorts spans before encoding inside
     `midnight_render_2d.c`.
   - MSAA adds a multisampled color texture and resolve target inside
     `midnight_render.c` while `midnight_window.c` continues blitting the
     resolved offscreen `RGBA8Unorm` texture view.
2. **Visual quality (gradients, translucency, lighting/glow, post-processing,
   per-pixel shaders):**
   - `midnight_render.c` can add intermediate color/HDR targets and a
     `midnight_render_post.c` pass between scene passes and swapchain
     blit / capture readback without touching windowing, input or simulation
     ticks.
3. **3D and 3D tree in the wind (meshes, shadows, depth buffer, instanced GPU
   draws):**
   - Future `Draw3D.*` / `Camera3D` / `Light` statements live directly inside
     `render system` and `gpu render system`.
   - `gpu system wind` updates 100k leaf components in VRAM at fixed
     `Time.dt`; `gpu render system draw_leaves` reads those VRAM columns at
     display refresh rate with `Time.alpha` and emits indirect/instanced 3D
     draw records straight into VRAM with zero CPU–GPU transfer.
   - `midnight_render.c` runs shadow-map and 3D color+depth passes
     (`midnight_render_3d.c`) before `midnight_render_2d.c` (with
     `LoadOp_Load` for 2D HUD overlay) on the same `WGPUCommandEncoder`.
4. **Sound (SDL 3 audio):**
   - Fixed-tick simulation systems continue to emit tick-quantized sound
     commands deterministically; the audio mixer consumes them independently
     of display FPS and hidden-window render skipping.
5. **Exact world snapshots, time-travel and rollback:**
   - Strict read-only isolation guarantees simulation state is 100%
     self-contained in ECS tables, resources and events; restoring a snapshot
     immediately restores the exact rendered frame for any `Time.alpha`.
6. **Future opt-in features:**
   - Automatic compiler-tracked `prev` columns, isolated mutable
     `render resource` state (e.g., for GGPO presentation smoothing),
     `Draw.clear(color)`, `World.render`, user VSync/FPS-cap controls,
     Wayland `wl_surface.frame` sync and a pipelined render thread all remain
     strictly additive without invalidating any program written to this spec.

---

### Migration of existing programs, tests and examples

Because `render` is reserved and `Draw.*` is restricted to render systems:

- **Examples (6 files):**
  - `examples/bounce.12am`: rename `def render` → `def draw_board` (non-window
    ASCII simulation; output unchanged).
  - `examples/shapes.12am`, `examples/catch.12am`, `examples/moths.12am`:
    change `system show` → `render system show` (output and `.draws`
    unchanged).
  - `examples/drift.12am`: change `system show` → `render system show`, add
    `prev_x`, `prev_y`, `prev_heading` on `Car` (initialized equal to spawn
    pose, saved at the start of `drive_cars`) and interpolate car position
    with `Math.lerp` and heading with `Math.lerp_angle` using `Time.alpha`.
    In `examples/drift.drive`, keep existing `draws` at `alpha = 1.0` exact
    and add a `render 0.5` + `draws` verification (or a companion test).
  - `examples/flock.12am`: split `gpu system swirl` into `gpu system swirl`
    (adds `prev_x: Float32` and `prev_y: Float32` to `Point`, growing `Point`
    from 16 to 24 bytes, storing `prev_x`, `prev_y` before integrating `x`,
    `y`) and `gpu render system show` (interpolates `prev_x`/`prev_y` →
    `x`/`y` with `Math.lerp(..., Time.alpha)` and draws `Draw.rect`).
    `midnight plan examples/flock.12am` remains empty (zero transfers after
    tick 0); update `examples/flock.stats` for lazy headless rendering (zero
    render dispatches on unobserved ticks 0–2, and one on-demand GPU render
    dispatch when `draws` lazily renders tick 3, reused by `capture` with no
    second render compute dispatch).
- **Benchmarks (4 files):**
  - `bench/draw_frame.12am`, `bench/draw_image.12am`,
    `bench/draw_rotate.12am`, `bench/draw_text.12am`: change drawing
    `system` / `gpu system` to `render system` / `gpu render system`. All 4
    still run `Time.dt = 0.0` with `TICKS.times do World.tick end`, which
    executes 1 tick + 1 render frame per iteration when shown and skips
    rendering when headless (`bench/draws.sh` measures device frame cost as
    before).
- **Tests (~79 `.12am` files + inline Rust test programs in `tests/suite.rs`):**
  - Migrate drawing `system` / `gpu system` declarations to `render system` /
    `gpu render system`.
  - Split the 17 mixed sim+draw test systems into a simulation system + a
    render system.
  - Convert the 9 top-level `Draw.*` tests (which tested draw evaluation
    order, sheet-index panics before `angle`, and draw-before-`Window.open`
    dropping) into render-system tests or `tests/fail` tests as appropriate
    (keeping `tests/panic/draw_image_angle_order.12am` and
    `tests/panic/sheet_index_draw_order.12am` triggering their runtime panic
    inside a `render system` invoked by `render` / `draws`!).
  - Convert the 4 `Draw.*`-inside-`on Event` tests (`draw_places`,
    `draw_window`, `image_order`, `text_places`) so simulation handles `on`
    into a component/resource and a `render system` draws from it; add
    `tests/fail` tests proving `on` is rejected inside `render system`.
  - Update `tests/json/drive_window.12am` to set `Window.background` at top
    level or in a sim system and draw in `render system show`.
  - Update `tests/run/draw_stats.stats`, `tests/run/draw_gpu_stats.stats`,
    `tests/run/draw_gpu_fetch.stats`, `tests/run/image_gpu.stats`,
    `tests/run/image_gpu_unbounded.stats`, `tests/run/text_stats*` and
    `tests/run/image_stats*` to reflect lazy headless rendering (explicitly
    calling `render` / `draws` where render GPU stats are being measured, and
    verifying 0 unnecessary downloads in `draw_stats` when unobserved!).
  - Update `tests/suite.rs` inline programs (`KEEPS_TIME_DRAWING`,
    `window_shown`, `draws_from`, `no_flags` tests for decoupled
    `MIDNIGHT_GPU_FLAGS` vs. `MIDNIGHT_WINDOW_FLAGS`).

---

### Tests

- **Frontend & static isolation (`tests/fail` + `src/check/tests/`):**
  - Every invalid header combination (`strict render system`, `render gpu
    system`, `render strict gpu system`, `gpu strict system`, `gpu strict
    render system`, bare `render` as variable/function name).
  - `Draw.*` directly in simulation `system`, `gpu system` and top-level
    code, and transitively through a helper `def`.
  - `Time.alpha` directly in simulation `system`, `gpu system`, top-level
    code, constant initializer and field default, transitively through a
    helper `def`, and assigning to `Time.alpha`.
  - `render system` without `Window.open` anywhere in the program.
  - Every forbidden effect inside `render system` and transitively inside a
    called `def` (including via `CompoundOp::Method`, e.g., struct `+=`, and
    uncalled `def`s combining a render-only construct with a forbidden
    mutation, including mutually recursive `def`s): component view write
    (`pos.x =`, `pos.x +=`, `pos.xs.push`, `pos.xs.clear`, `pos.xs[0] = v`),
    `e[C] =`, `e[C].f =`, resource field write (`R.f =`, `R.f +=`,
    `R.xs.push`, `R.xs[0] = v`, `Window.background =`), `Time.dt =`, `spawn`,
    `despawn`, `add`, `remove`, `emit`, `on`, `rand`, `rand(n)`, `srand`,
    `puts`, `print`, `clock`, `sleep`, `exit`, `World.stop`, `World.tick`,
    `World.run`, `Window.open`.
  - Every forbidden effect inside `gpu render system` and `strict gpu render
    system` (outer `every` param write, `rand`, `Draw.text`, non-`every` top
    statement, etc.).
  - `Math.lerp` / `Math.lerp_angle` wrong argument counts/types and toolkit
    alias hints (`lerp`, `mix`, `lerp_angle`, `Math.mix`, `Math.angle_lerp`).
- **`Math.lerp` and `Math.lerp_angle` (`tests/run`, `gpu_programs`,
  `thread_programs`):**
  - Exact 64-bit, 32-bit GPU and `strict gpu` tests covering:
    - endpoints `t = 0.0`, `t = -0.0`, `t = 1.0` (including `a = 1e8, b = 1.0`
      in `Float32`);
    - stationary identity `a == b` across fractional `t` (no 1-ULP jitter);
    - monotonicity across `[0, 1]` and extrapolation outside `[0, 1]`;
    - `NaN`, `t = ±Infinity`, `a = ±Infinity`, `b = ±Infinity` (including
      `Math.lerp(1.0, 1.0, Infinity)`, `Math.lerp(Infinity, Infinity, 0.5)`
      and `-0.0` sign parity across ordinary 64-bit, plain GPU and
      `strict gpu`);
    - shortest-arc `Math.lerp_angle` across `+π` / `-π` in both directions,
      small negative deltas (`-0.001f`, verifying full `Float32` precision),
      exact `±π` half-turn tie-break, multi-turn angles, `from == to`, and
      subnormals in `strict gpu`;
    - constant expressions and split loops (`midnight loops` classifies as
      `cores`).
- **Decoupled rendering, lazy headless, `render ALPHA`, `plan` and `loops`:**
  - `tests/run`: CPU `render system` and `gpu render system` / `strict gpu
    render system` programs interpolating position and angle via `Time.alpha`,
    driven with `tick`, `render 0`, `draws`, `render 0.25`, `draws`,
    `render 0.5`, `draws`, `render 1`, `draws`, proving:
    - `draws` after `tick` defaults to `alpha = 1.0`;
    - `render 0.0`, `render 0.5`, `render 1.0` produce exact interpolated
      draws and identical simulation `query` results before and after;
    - `strict gpu render system` produces bit-identical interpolated `draws`
      on CPU, `llvmpipe` and hardware GPU;
    - `Window.open` followed immediately by `render` at tick 0 works for
      both CPU `render system` and `gpu render system` (lazy GPU device
      startup and draw-record allocation before any `tick`);
    - `tick 1; resize 400 300; draws` renders at tick 1's window size before
      `resize` takes effect at tick 2;
    - `exit` mid-tick after an unrendered tick clears `win.frame_dirty` so
      post-exit `draws` never renders half-mutated state and post-exit
      `render` is rejected;
    - a `gpu render system` triggering a runtime error (such as an
      out-of-bounds `SHEET[i]`) during lazy `draws` and during explicit
      `render ALPHA` stops cleanly with status 1 in both file and session
      modes;
    - invalid `render` drive commands (`render -0`, `render -0.0`,
      `render -0.1`, `render 1.1`, `render foo`, `render 0.1 0.2`, `render`
      while no window is open) fail in file mode and are refused cleanly in
      session mode.
  - `tests/run`: lazy headless test verifying `tick 10` runs zero render
    dispatches and zero GPU→CPU downloads until `draws`/`capture`/`render`.
  - `tests/plan`: `gpu system` → `gpu render system` has empty plan;
    `gpu system` → CPU `render system` shows `download ... -> render NAME`;
    CPU `system` → `gpu render system` shows `upload ... -> render NAME`;
    render system declared above sim system still plans after sim.
  - `tests/loops`: `render system`, `gpu render system`, `strict gpu render
    system` labels; CPU `render system` with plain `every` + `Math.lerp` +
    `Draw.*` classifies as `cores`.
  - `tests/json` and `tests/json_lines/mod.rs`: `transfer` and `loop` lines
    with optional `"render": true`, `render [ALPHA]` answers, and round-trip
    equivalence with text.
  - `tests/session`: session calling `render 0.5`, `draws`, `capture`,
    refused `render 2.0`, and `query` unchanged.
- **Runtime split & headless capture without SDL 3 (`tests/suite.rs` +
  `flake.nix` `gpuTestsFor`):**
  - Build and run a headless `capture` test with `MIDNIGHT_GPU_FLAGS` set and
    `MIDNIGHT_WINDOW_FLAGS` **unset**, verifying PNG capture matches the
    reference renderer while `Window.open` without `headless` fails cleanly
    with `"the program was built without the window flags"` and `no_flags`
    warning fires. Register this GPU test in `flake.nix`'s `gpuTestsFor` so
    it runs in `nix flake check` and `nix run .#gpu-test`.
- **Window compositor & live decoupled loop (`tests/window/test.sh`,
  `tests/suite.rs`):**
  - `window_drawn` (all 4 scales) and `window_shown` (including `render 0.5`
    and `examples/drift` / `examples/flock`) pass on `llvmpipe` and hardware
    GPU.
  - `window_keeps_time` passes at 60 Hz, 144 Hz and on the hidden workspace
    (testing both manual `World.tick` AND decoupled `World.run` with
    `Time.alpha` interpolation!).
  - New Rust `#[test]` `window_decoupled_run` in `tests/suite.rs`, added to
    `tests/window/test.sh`'s `--exact` test list (so it runs automatically
    under `tests/window/test.sh`, `nix run .#window-test` and
    `checks.window`): runs a `World.run` program with `Time.dt = 1.0 / 30`
    (30 Hz sim) on a 60 Hz (or 144 Hz) headless sway output for ~1 s,
    verifying that simulation completes ~30 ticks while rendering runs at
    display refresh rate and finishes cleanly on close (and on hidden
    workspace paces simulation at ~30 ticks/s without stalling).
  - `thread_programs`, `tsan_programs`, `gpu_programs`, `midnight-eval`
    harness tests (`cargo test --test harness`), `skill_is_short_and_works`,
    `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, and
    `nix flake check`.

---

### Slices

1. **Frontend, checker and interpolation math.** Add reserved keyword
   `render`, parse `[strict] [gpu] [render] system`, add `System.render`,
   `TimeField::Alpha`, `Capabilities.{render_systems, render_uses_alpha}`,
   `Math.lerp` and `Math.lerp_angle` (ordinary 64-bit, GPU 32-bit, strict
   GPU 32-bit). Enforce `Draw.*` and `Time.alpha` render-only reachability,
   `render system` without `Window.open`, and full transitive read-only
   isolation across `render system` and `gpu render system`. Update
   `src/plan.rs`, `src/loops.rs`, `src/json.rs` and
   `src/bin/midnight-eval/grade.rs`. Add all `tests/fail` diagnostics and
   checker unit tests.
2. **Codegen, headless runtime, lazy rendering and `render [ALPHA]`.** Emit
   `MnProgram.{render_systems, render_system_count, render_uses_alpha}`,
   phase-scoped `mn_gpu_submit()` lookahead, `MnTime.alpha`, GPU uniform
   `WORD_ALPHA = 7`, and `Math.lerp`/`Math.lerp_angle` C & WGSL helpers.
   Implement `sim_tick()`, `mn_window_render(alpha)`, lazy headless rendering
   and the `render [ALPHA]` drive command (text + JSON). Migrate all headless
   tests, benchmarks and examples (`bounce`, `shapes`, `catch`, `moths`,
   `drift`, `flock`), and pass all headless suites (`tests/run`, `tests/fail`,
   `tests/panic`, `tests/plan`, `tests/loops`, `tests/json`, `tests/session`,
   `thread_programs`, `tsan_programs`).
3. **Three-way C runtime split and decoupled `World.run`.** Split
   `runtime/midnight_window.c` into `midnight_render.h`/`.c`,
   `midnight_render_2d.c` and `midnight_window.h`/`.c`; decouple
   `-DMN_RENDER` (`MIDNIGHT_GPU_FLAGS`) from `-DMN_WINDOW_SHOW`
   (`MIDNIGHT_WINDOW_FLAGS`) in `src/driver.rs`, updating `#ifdef MN_FRAMES`
   in `runtime/midnight_gpu_host.c` and `runtime/midnight_window_state.c`.
   Implement the integer-ns fixed-timestep accumulator loop in `World.run`
   (Glaiel snapping, `MAX_TICKS = 8` with accumulator clear, `Mailbox` →
   `Fifo` → `Immediate`, SDL 3 display-refresh pacing, `FOCUS_GAINED` wake,
   pre-render hidden/size-match checks, 0-tick skip when `!render_uses_alpha`,
   non-fatal `Timeout`). Register the headless-without-SDL capture test in
   `flake.nix` (`gpuTestsFor`) and `window_decoupled_run` in
   `tests/window/test.sh` (`--exact` list). Pass headless-without-SDL capture
   test, `window_drawn`, `window_shown`, `window_keeps_time`,
   `window_decoupled_run`, `gpu_programs` on software and hardware GPUs,
   `tests/window/test.sh`, and `nix run .#window-test`.
4. **Docs, benchmarks, skill and Outcome.** Update `docs/language.md`
   (Midnight 0.15), `docs/json.md`, `docs/running.md`, `docs/building.md`,
   `docs/testing.md`, `skills/midnight/SKILL.md` (at most 150 lines),
   `AGENTS.md` (updating the C runtime module list,
   `-DMN_RENDER`/`-DMN_WINDOW_SHOW`, and `#embed`/`midnight_font.h`
   ownership to `midnight_render_2d.c`), `README.md`, `Cargo.toml`
   (`0.15.0`), `tests/COVERAGE.md`, re-measure `bench/draws.sh` if needed,
   verify `nix flake check`, and write the spec's Outcome.

The reference (`docs/language.md`) changes in these places:

- version (`0.15`) and reserved keyword list (`render`);
- "Systems and ticks": `render system`, `gpu render system`,
  `strict gpu render system`, `Time.alpha`, and how `World.run` decouples
  fixed simulation ticks from variable display rendering while `World.tick`
  remains 1:1;
- "The window" and "Without a display": present mode preference, display
  pacing, hidden-window behavior, lazy headless rendering, and the `render` /
  `render ALPHA` drive command;
- "Drawing" and "Draws in a GPU system": `Draw.*` lives strictly in render
  systems and render-only helper `def`s; read-only rules; `Window.background`
  set at top level or in simulation systems; interpolation guidance with
  explicit `prev` state, `Math.lerp` and `Math.lerp_angle`;
- "Built-ins → Numbers": `Math.lerp(a, b, t)` and
  `Math.lerp_angle(from, to, t)` exact definitions and alias hints;
- "GPU systems", "The transfer plan", "Several cores" and "What several cores
  cost": `gpu render system`, `strict gpu render system`, `Time.alpha` in GPU
  blocks, `midnight plan` and `midnight loops` render labels, weights of
  `Math.lerp` (4) and `Math.lerp_angle` (8);
- "Grammar" and "Not in 0.15": updated `system` production; remove
  tick-coupled rendering from "Not in 0.15" and list deferred non-goals
  (automatic `prev` tracking, mutable render-only state, `Draw.clear`,
  `World.render`, VSync/FPS knobs).

## Acceptance criteria

1. Every program of `tests/run`, `tests/plan`, `tests/loops`, `tests/json`,
   `tests/session`, `tests/panic` and `examples` passes in release and debug
   modes, and every `.draws` file matches in text and JSON (`run_both_forms`).
2. Every new compile diagnostic (modifier ordering, `Draw.*` outside render,
   `Time.alpha` outside render, `render system` without `Window.open`, every
   forbidden mutation/effect directly and via a called `def` in both CPU and
   GPU render systems, and `Math.lerp`/`Math.lerp_angle` errors/aliases) has
   a `tests/fail` program.
3. `Math.lerp` and `Math.lerp_angle` pass across ordinary 64-bit, split
   loops, plain GPU and `strict gpu` (zero tolerance on `llvmpipe` and
   hardware GPU), verifying exact endpoints `t = 0.0`/`1.0` (including
   `a = 1e8, b = 1.0` in `Float32`), exact `a == b` stationary identity,
   monotonicity, `±π` shortest-arc wrapping, and `NaN`/non-finite rules.
4. `render` / `render ALPHA` works in `MIDNIGHT_DRIVE` files and sessions
   (text and JSON), produces exact interpolated `draws` and `capture` PNGs at
   arbitrary `ALPHA` in `[0, 1]`, leaves simulation `query` state untouched,
   and refuses invalid arguments cleanly in sessions.
5. Lazy headless rendering runs zero render passes and zero GPU→CPU downloads
   during `tick`s when no frame is requested, and renders once on demand at
   `Time.alpha = 1.0` for `draws`/`capture` (verified by `.stats` tests).
6. `midnight plan` shows empty plans for `gpu system` → `gpu render system`
   (including `examples/flock.12am`), reports `render NAME` transfers for
   mixed CPU/GPU sim-render pairs, and orders render systems after simulation
   systems regardless of source order; `midnight loops` reports `render
   system` / `gpu render system` / `strict gpu render system` and classifies
   independent CPU render `every` loops as `cores`.
7. `runtime/midnight_window.c`, `runtime/midnight_render.c` and
   `runtime/midnight_render_2d.c` compile cleanly with `-Wall -Wextra
   -Werror` in release and debug modes; a windowed program built with
   `MIDNIGHT_GPU_FLAGS` set and `MIDNIGHT_WINDOW_FLAGS` unset links zero SDL
   3 libraries and passes headless `capture` against the reference renderer.
8. `window_drawn` (all 4 scales on software and hardware GPUs),
   `window_shown`, `window_keeps_time` (60 Hz, 144 Hz, hidden workspace) and
   `window_decoupled_run` (fixed sim rate decoupled from display refresh rate
   and hidden-workspace pacing) pass inside `tests/window/test.sh` and
   `nix run .#window-test`.
9. `examples/drift.12am` (CPU `Math.lerp` + `Math.lerp_angle`) and
   `examples/flock.12am` (GPU zero-copy `Math.lerp` on 100,000 points) pass
   in headless suites (`draws`, `stats`) and in `window_drawn` /
   `window_shown` (with `render 0.5` interpolation verified). When launched
   manually outside the test suite in release and debug, both render smoothly
   at native display refresh rate and exit cleanly on close.
10. `thread_programs`, `tsan_programs`, `gpu_programs` (software and hardware
    GPUs), `cargo test --test harness`, `cargo clippy --all-targets -- -D
    warnings`, `cargo fmt --check`, and `nix flake check` all pass.
11. The reference says `0.15`, `midnight --version` prints `midnight 0.15.0`,
    `docs/json.md` stays `format` `3`, `skills/midnight/SKILL.md` is at most
    150 lines and passes `skill_is_short_and_works`, and `tests/COVERAGE.md`
    maps every new construct, diagnostic and rule.
12. A debug build of every program with render systems, interpolation and
    window rendering ends with no sanitizer report and no live buffer,
    headless and inside the window compositor.
13. No test, check or app opens a window on the desktop it is run from.

---

## Outcome

Implemented in Midnight **0.15.0** (JSON `format` stays `3`).

### Verification

- **Render systems, read-only isolation, and `Time.alpha`:**
  Reserved `render`, parsed `[strict] [gpu] [render] system`, added
  `System.render`, `TimeField::Alpha`, and
  `Capabilities.{render_systems, render_uses_alpha}`, and enforced render-only
  reachability (`Draw.*`, `Time.alpha`), `Window.open` presence, and full
  transitive read-only isolation across CPU and GPU render systems (including
  uncalled mixed helpers and mutual recursion). Covered by 17 new
  `tests/fail/` diagnostics, checker unit tests, `tests/plan/render.12am`,
  `tests/loops/render.12am`, `tests/json/render_{plan,loops,run}.12am`, and
  `src/bin/midnight-eval/grade.rs` unit tests.
- **Exact interpolation math (`Math.lerp` and `Math.lerp_angle`):**
  Implemented across ordinary 64-bit C (`-ffp-contract=off`), constant
  expressions, split loops (`cores`), plain 32-bit GPU systems, and
  `strict gpu` systems (`s32_lerp`, `s32_lerp_angle`). Covered by
  `tests/run/math_lerp.12am`, `tests/run/math_lerp_gpu.12am`, and
  `tests/fail/math_lerp.12am` (including toolkit alias hints).
- **Decoupled phases, lazy headless rendering, and `render [ALPHA]`:**
  Split `MnProgram` into simulation and render system tables, added
  phase-scoped `mn_gpu_submit()`, `sim_tick()`, `mn_window_render(alpha)`,
  lazy headless rendering on `draws`/`capture`/`render`, and the
  `render [ALPHA]` drive command (text and JSON `format: 3`). Covered by
  `tests/run/render_alpha.12am`, `tests/run/render_alpha_gpu.12am`,
  `tests/run/render_exit_unrendered.12am`, `tests/run/render_lazy_stats.12am`,
  `tests/panic/render_gpu_error_{draws,render}.12am`,
  `tests/session/render.12am`, `render_post_exit_and_gpu_error_in_session`,
  and migrated tests, benchmarks, and examples (`examples/drift.12am` with
  CPU `Math.lerp` + `Math.lerp_angle`, `examples/flock.12am` with zero-copy
  `gpu system swirl` → `gpu render system show` and empty `midnight plan`).
- **Three-way C runtime split and decoupled `World.run`:**
  Split `runtime/midnight_window.c` into `runtime/midnight_render.h`/`.c`
  (offscreen `RGBA8Unorm` target, serial-tracked view, readback),
  `runtime/midnight_render_2d.c` (2D shapes, `MN_TEXT`, `MN_IMAGES` `#embed`,
  zero SDL 3 / `WGPUSurface`), and `runtime/midnight_window.h`/`.c` (SDL 3,
  `WGPUSurface`, serial-checked blit, `Mailbox` → `Fifo` → `Immediate`,
  display refresh rate query, `FOCUS_GAINED` unhide, pre-render skip checks,
  non-fatal `Timeout`). Decoupled `-DMN_RENDER` (`MIDNIGHT_GPU_FLAGS`) from
  `-DMN_WINDOW_SHOW` (`MIDNIGHT_WINDOW_FLAGS`) in `src/driver.rs`, and
  implemented the integer-nanosecond fixed-timestep accumulator loop in
  `runtime/midnight_window_state.c`. Verified by
  `window_headless_capture_without_sdl` (headless PNG capture matching the
  reference renderer without SDL 3), `window_decoupled_run` (30 Hz simulation
  decoupled from display refresh rate and hidden-workspace pacing), and
  `window_keeps_time` (60 Hz, 144 Hz, and hidden workspace for both manual
  `World.tick` and decoupled `World.run`).
- **Full suite:** 469 compiler unit tests, 5 `midnight-eval` unit tests, 96
  eval harness tests, 140 integration suite tests, `gpu_programs` (238 builds
  of 119 programs), `window_drawn` (200 runs of 25 programs, 272 captures),
  `window_frames` (8 runs of 4 programs, 530 captures),
  `gpu_stats_match_expected` (36 runs of 18 programs), `window_headless_capture_without_sdl`,
  `tsan_programs` and `tsan_pool_stress`, `window_shown`,
  `window_keeps_time`, `window_decoupled_run`, `skill_is_short_and_works`
  (`skills/midnight/SKILL.md` at 147 lines), `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --check`, `nix flake check`, `nix run .#gpu-test`, and
  `nix run .#window-test` all pass cleanly.

### Differences from the design

- In `tests/run/math_lerp_gpu.12am`, the `Math.lerp(-0.0, -0.0, 0.5)` signed-zero
  check is tagged `StrictOnly` alongside the subnormal check: plain WGSL
  allows contracting `(1.0 - t) * a` into `fma(-t, a, a)` on GPU devices
  (yielding `+0.0`), whereas `strict gpu` forbids contraction and preserves
  `-0.0` bit-identically across CPU and GPU devices.
