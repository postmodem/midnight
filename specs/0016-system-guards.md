# 0016 — System `when:` guards

- **Status:** implemented
- **Depends on:** 0015

## Goal

Games and simulations routinely organize behavior into modes—title screen,
active play, pause, game over, boss phase, or conditional particle passes. In
Midnight 0.15, an ordinary `system` or `render system` can guard itself only by
putting `return unless ...` inside its body, burying activation conditions
below the declaration, while a `gpu system` or `gpu render system` cannot guard
itself outside `every` at all because its body may contain only `every`
statements.

After this spec, any system declaration may carry an optional `when:` guard
clause:

```ruby
enum Mode
  Title
  Playing
  Paused
end

resource Game
  mode: Mode = Mode::Title
end

system handle_input
  if Keyboard.pressed?(Key::Space)
    Game.mode = case Game.mode
      when Mode::Title then Mode::Playing
      when Mode::Playing then Mode::Paused
      when Mode::Paused then Mode::Playing
    end
  end
end

gpu system sim_particles when: Game.mode == Mode::Playing && World.count(Particle) > 0
  every Particle do |p|
    p.x += p.dx * Time.dt
    p.y += p.dy * Time.dt
  end
end

render system draw_title when: Game.mode == Mode::Title
  Draw.text(120, 90, "PRESS SPACE", 2, Color(255, 255, 255))
end

gpu render system draw_particles when: Game.mode != Mode::Title
  every Particle do |p|
    Draw.rect(p.x, p.y, 2, 2, Color(255, 220, 120))
  end
end
```

When a system's `when:` expression evaluates to `false`, the system does not
run on that tick or render pass: its body is skipped completely, including all
GPU compute dispatches, uploads, and downloads.

### How this serves the principles

- **Agents write, people review.** Activation conditions stand at the top of
  each system where a reviewer sees immediately when the system runs. Because
  `when:` is compiler-enforced read-only, a reviewer never has to trace a
  system header for hidden mutations, RNG advances, or spawns. One spelling
  (`when:`) leaves one obvious way to guard a system.
- **The domain is in the language.** The compiler owns system dispatch across
  CPU simulation, GPU simulation, CPU rendering, and GPU rendering. Putting
  `when:` in the system header lets the compiler enforce read-only purity,
  preserve `Time.alpha` render-skip soundness, skip whole GPU dispatches when
  inactive, and keep `midnight plan` and `midnight loops` accurate.
- **Fast by construction.** A skipped `gpu system` or `gpu render system`
  evaluates one CPU predicate and launches zero GPU compute passes, uploads,
  or downloads.
- **Observable and repeatable.** Guards run in 64-bit ordinary Midnight in
  source order with no side effects, no deferred state-transition schedule, and
  no hidden event-cursor resets. Every tick and render pass remains bit-exact.
- **Errors teach.** Missing `:` (`when cond`), using `if:` / `unless:` on a
  system header, non-`Bool` guards, accidental `=` in a guard, `return` in a
  guard, and side-effecting guards all report one-line diagnostics naming what
  to write instead.
- **Grown by building things in it.** Mode-gated simulation and rendering
  (`Title` / `Playing` / `Paused` / `GameOver`) is the first structural pain
  point once games grow beyond a single screen, and pairs directly with Spec
  0015's `render system` and `gpu render system`.

One principle is worked against modestly: `when:` adds a short subsection to
`docs/language.md` and a few lines to `skills/midnight/SKILL.md` (which remains
within its 150-line budget). Because `when` is already a reserved keyword and
the purity rule is identical to Spec 0015's read-only render-system rule, the
added conceptual surface is minimal.

## Scope

- Optional `when: EXPR` clause on all six system declaration forms (`system`,
  `gpu system`, `strict gpu system`, `render system`, `gpu render system`,
  `strict gpu render system`).
- Single `when:` clause per system, requiring a `Bool` expression.
- Compiler-enforced transitive read-only purity on `when:` expressions (the
  same read-only rule as Spec 0015's render systems, minus `Draw.*`), across
  both simulation and render systems.
- CPU 64-bit ordinary Midnight evaluation for `when:` on every system kind,
  including `gpu system`, `strict gpu system`, `gpu render system`, and
  `strict gpu render system`.
- `Time.alpha` allowed in a render system's `when:` (setting
  `program.capabilities.render_uses_alpha = true`) and forbidden in a
  simulation system's `when:`.
- `tir::System.guard: Option<tir::Body>` representation, full integration with
  `tir::visit`, `Capabilities::of`, `deferred_calls`, `effects.rs`, `plan.rs`,
  `loops.rs`, `emit.rs` (including safe `mn_gpu_submit()` placement when a
  guarded GPU system is skipped), and `src/bin/midnight-eval/grade.rs`.
- Updates to `docs/language.md`, `skills/midnight/SKILL.md`, `tests/COVERAGE.md`,
  and an example demonstrating mode-gated simulation and rendering.
- The reference becomes Midnight 0.16 and the compiler 0.16.0.

## Non-goals

- `unless:` guards or multiple `when:` clauses on a system header (use `!`,
  `!=`, and `&&`).
- Grouped system sets or blocks sharing one guard (e.g., `when ... do ... end`
  around multiple systems).
- Lifecycle transition hooks (`on_enter`, `on_exit`, or deferred state-change
  schedules).
- System ordering constraints (`before:`, `after:`) or dynamic enable/disable
  APIs (`World.enable` / `World.disable`).
- Per-tick guard trace output in `MIDNIGHT_DRIVE`, `midnight plan`, `midnight
  loops`, or JSON schema changes (`format` stays `3`).
- Evals runs (no design question requires an eval spike; existing harness
  parsers and self-tests are updated to stay green).

## Design

### Foundational vs. deferrable choices

Foundational choices fixed by this spec (user-facing forms and semantic
contracts that future specs build on):

1. **Header syntax.** Systems take at most one guard clause directly after the
   system name: `when: EXPR`. `when` is already a reserved keyword. No
   `unless:` or comma-separated multi-guard shorthand is added.
2. **Immediate source-order evaluation.** A system's `when:` guard is evaluated
   immediately before that system's turn in source order (during `World.tick`
   for simulation systems; during the render pass for render systems). A
   resource or component change made by an earlier system in the same tick is
   immediately visible to a later system's `when:` guard.
3. **Transitive read-only purity.** Every `when:` expression (and every `def`
   it calls) is strictly read-only across all six system kinds, using the same
   purity boundary as Spec 0015 render systems except that `Draw.*` is also
   forbidden in `when:`.
4. **Always ordinary 64-bit CPU evaluation.** Even on `gpu system`, `strict gpu
   system`, `gpu render system`, and `strict gpu render system`, `when:` runs
   on the CPU in 64-bit ordinary Midnight before any GPU dispatch. A skipped
   GPU system launches zero GPU passes, uploads, or downloads.
5. **No special event-cursor magic.** When a simulation system is skipped by
   `when:`, its `on` statements are simply not reached; pending events follow
   Midnight's standard two-tick lifetime unchanged.

Deferrable choices (additive in later specs without changing any program
written to this spec): grouping multiple systems under a shared guard or
namespace/module, transition helpers once tagged enums exist, optional guard
diagnostics or profiling counters in `MIDNIGHT_GPU=stats` / `MIDNIGHT_DRIVE`,
and static dead-guard warnings in a future idiom checker (`midnight tidy`).

---

### Syntax, grammar, and parser diagnostics

The system declaration grammar in `docs/language.md` becomes:

```
system = [ "strict" ] [ "gpu" ] [ "render" ] "system" IDENT [ "when" ":" expr ] NL block "end"
```

Valid headers:

```ruby
system move when: Game.playing
gpu system sim when: Game.mode == Mode::Playing && World.count(Particle) > 0
strict gpu system physics when: Game.active
render system draw_hud when: Game.mode == Mode::Playing
gpu render system draw_stars when: Window.focused? && !Game.in_menu
strict gpu render system draw_sim when: Game.mode == Mode::Playing
```

Parsing rules in `src/parser.rs` (`system()`):

- After parsing the system `IDENT` (and rejecting `(` with the existing `"a
  system takes no parameters"` diagnostic):
  - If the next token is `Kw::When`:
    - Consume `when` (recording `when_span`).
    - If the next token is not `T::Colon`, report ``expected `:` after `when` ``
      at `when_span` with label ``write `HEADER NAME when: …` `` (where
      `HEADER` is the system's modifier prefix + `system`, e.g., `system`,
      `gpu system`, `strict gpu system`, `render system`, `gpu render system`,
      `strict gpu render system`; invalid `strict` without `gpu` uses `strict
      gpu system` / `strict gpu render system` or falls through to `decls.rs`'s
      existing `strict` diagnostic). Otherwise consume `:` (recording
      `colon_span`).
    - **Before** calling `self.condition()`, if `self.at(T::Newline) ||
      self.at_closer()` (covering bare `when:\n`, `when: end`, or `when:` at
      EOF), report ``expected a condition after `when:` `` at
      `when_span.to(colon_span)` with label ``write a `Bool` expression on the
      same line, or wrap it in parentheses``.
    - Parse the guard expression with `self.condition()?`—which sets
      `self.in_condition = true` so accidental assignment operators (`=`, `+=`,
      etc.) report the existing assignment-in-condition diagnostic hinting
      `==`—and call `self.check_no_do_block(&guard)?` (matching `item()` and
      `simple_kind()`, while stray `do` blocks on member calls continue to be
      rejected by `stray_block()` during checking).
    - **Before** calling `self.header_end("expected a newline")?` (because
      `Kw::When` is in `at_closer()`), if `self.at_kw(Kw::When)`, report
      ``a system can have only one `when:` guard`` at the second `when` token's
      span with label ``combine conditions with `&&` ``.
  - Else if the next token is `Kw::If` or `Kw::Unless`:
    - Report ``system guards use `when:` `` at the `if`/`unless` token's span
      with label ``write `HEADER NAME when: …` `` (or ``write `HEADER NAME
      when: !…` `` for `unless`).
  - Require `self.header_end("expected a newline")?`.
- **Line continuation:** Follows Midnight's existing lexer rules without
  changing `src/lexer.rs`: a guard expression may span multiple lines after
  binary operators (`&&`, `||`, `==`, `!=`, etc.), after commas inside calls,
  or inside `(...)`:
  ```ruby
  gpu system sim when: Game.mode == Mode::Playing &&
    World.count(Particle) > 0
  ```
  A newline directly after `when:` does not continue the line (since `:` is
  not in `TokenKind::continues_line()`), so `system foo when:` alone on a line
  is caught cleanly by the empty-condition check above.

`ast::SystemDecl` gains:

```rust
pub guard: Option<Expr>,
```

---

### Semantics and execution order

#### Simulation systems (`system`, `gpu system`, `strict gpu system`)

During each tick, `World.tick` visits simulation systems in source order. For a
system with a `when:` guard:

1. Immediately before the system's body would run, its `when:` expression is
   evaluated on the CPU in 64-bit ordinary Midnight.
2. If the result is `true`, the system's body runs as usual.
3. If the result is `false`, the system's body is skipped completely, and
   execution moves directly to the next simulation system.

Consequences:

- **Immediate visibility:** If system `A` writes `Game.mode = Mode::Playing`, a
  later system `B when: Game.mode == Mode::Playing` in the same tick sees
  `Mode::Playing` and runs in that same tick. If system `B` appears *before*
  `A` in source order, `B` sees the old value on that tick and the new value on
  the next tick.
- **Skipped GPU systems:** When a `gpu system` or `strict gpu system` is
  skipped, none of its GPU blocks execute, no GPU uploads or downloads are
  triggered by its body, and no GPU compute passes are dispatched for it. If an
  earlier unguarded GPU system queued compute passes ahead of a following CPU
  system, those queued passes are still submitted cleanly (see Code generation
  below).
- **Events (`on`):** Skipping a simulation system via `when:` has the exact
  same effect on `on` loops inside that system as `return unless cond` at the
  top of the system body: the `on` statements are not reached on skipped ticks,
  and events continue to follow Midnight's standard two-tick lifetime
  (discarded at the end of the tick after emission). An `on` inside a system
  that resumes on tick `N + 1` still sees events emitted on tick `N`, while
  events emitted on tick `N - 1` or earlier have already been discarded.
- **Runtime errors in `when:`:** If evaluating `when:` triggers a runtime error
  (such as division by zero, out-of-bounds list/sheet indexing, or reading
  `e[C]` on a dead entity or missing component), the program stops immediately
  at the offending expression inside `when:` with the standard runtime error
  diagnostic and exit status 1 (`mn_world.in_tick` is `true`, matching a
  runtime error in the system body).

#### Render systems (`render system`, `gpu render system`, `strict gpu render system`)

During each render pass (`mn_window_render(alpha)`), render systems are visited
in source order. For a render system with a `when:` guard:

1. Immediately before the render system's body would run, its `when:`
   expression is evaluated on the CPU in 64-bit ordinary Midnight with
   `Time.alpha` set to the pass's `alpha`.
2. If `true`, the render system's body runs and emits its draws into the frame.
3. If `false`, the render system's body is skipped completely (emitting zero
   draws and launching zero GPU render compute passes).

Consequences:

- **Lazy headless rendering:** In headless mode (Spec 0015), render systems do
  not run during `tick`, so render-system `when:` guards are also not evaluated
  until `draws`, `capture`, or `render [ALPHA]` triggers a render pass.
- **0-tick render skipping (`render_uses_alpha`):** If any render system's
  `when:` guard (directly or through a called `def`) reads `Time.alpha`,
  `program.capabilities.render_uses_alpha` (and `MnProgram.render_uses_alpha`)
  is set to `true` so decoupled `World.run` never skips 0-tick display frames
  whose guard result depends on `Time.alpha`.
- **Window requirement:** Declaring a `render system` (guarded or unguarded)
  still requires `Window.open` somewhere in the program, even if its `when:`
  guard is statically `false`.
- **Runtime errors in `when:`:** If evaluating a render system's `when:` guard
  triggers a runtime error, the program stops immediately at the offending
  expression inside `when:` with exit status 1 (`mn_world.in_tick` is `true`,
  matching a runtime error in the render system body). In headless mode,
  because render passes are lazy, a failing render-system `when:` guard does
  not trigger during `tick`—only when `draws`, `capture`, or `render [ALPHA]`
  runs a render pass.

---

### Type checking, purity, and `Time.alpha` rules

#### Type and `return` rules

- A `when:` expression must have type `Bool`. Any other type is checked via
  `self.condition(guard_expr, false)`, producing the existing condition
  diagnostic `condition must be \`Bool\`, found \`TYPE\`` (and its truthiness
  hints) at the guard expression's span.
- `return` is forbidden directly inside a `when:` expression (for example,
  inside an `if` or `case` expression branch within `when:`):
  - Diagnostic: `` `return` cannot be used in a `when:` guard ``
  - Label: ``evaluate to a `Bool` expression, or move the logic into a `def` ``
  - Helper `def`s called by `when:` may use `return` normally.

#### Read-only purity (unified with Spec 0015)

A `when:` expression—and transitively every `def` it calls (including operator
methods invoked via `CompoundOp::Method` on local variables inside helpers)—is
checked against the same read-only purity rules as Spec 0015's render systems,
with `Draw.*` additionally forbidden:

- **Allowed in `when:` (and called `def`s):**
  - Reading constants, resource fields, `Time.tick`, `Time.dt`, `Time.elapsed`,
    `Window.*`, `Keyboard.*`, and `Mouse.*`.
  - Reading `Time.alpha` **only** when the guard belongs to a render system
    (`render system`, `gpu render system`, or `strict gpu render system`).
  - `World.count` (O(1) CPU table count; zero GPU transfer).
  - Reading entity/component data (`e.alive?`, `e.has?(C)`, `e[C]`, and
    read-only `every` loops inside helper `def`s or expression blocks).
  - Pure expressions, operators, `Math.*` (including `Math.sin`, `Math.cos`,
    `Math.tan`, `Math.atan2`, `Math.lerp`, `Math.lerp_angle`), strings, lists,
    image/sheet reads, local variables and local-list mutations inside helper
    `def`s or `if`/`case` expression blocks, and control flow (`if`, `unless`,
    `case`, `while`, `until`, `loop`, counting loops, `list.each`, `next`,
    `break`).
- **Forbidden in `when:` (and transitively in any `def` it calls):**
  - Modifying any component (via `every` parameter, `e[C] =`, `e[C].f =`,
    compound assignments, or list mutators on component fields).
  - Modifying any resource field (including `Window.background =`, compound
    assignments, or list mutators on resource fields).
  - Assigning to `Time.dt` or `Time.alpha`.
  - Structural ECS operations: `spawn`, `despawn`, `add`, `remove`.
  - Events: `emit`, `on`.
  - Random numbers: `rand`, `rand(n)`, `srand`.
  - Output, wall-clock, and lifecycle: `puts`, `print`, `clock`, `sleep`,
    `exit`, `World.stop`, `World.tick`, `World.run`, `Window.open`.
  - Drawing: `Draw.*` (even on a `render system`'s `when:` guard).

Example diagnostics (when reached through a helper `def`, the error points to
the offending construct with a `note:` naming the system's `when:` guard and
the call chain, matching Spec 0015 and `src/check/gpu.rs`):

| Mistake | Diagnostic | Label |
| ------- | ---------- | ----- |
| `Game.x = 1` in `when:` | ``a `when:` guard cannot modify resource `Game` `` | `system guards are read-only; move state changes into a system body` |
| `pos.x += 1` / `e[Pos].x = 1` in `when:` | ``a `when:` guard cannot modify component `Pos` `` | `system guards are read-only; move state changes into a system body` |
| `Time.dt = 0.01` in `when:` | ``a `when:` guard cannot modify `Time.dt` `` | `system guards are read-only; move state changes into a system body` |
| `spawn` / `despawn` / `add` / `remove` in `when:` | `` `OP` cannot be used in a `when:` guard `` | `system guards are read-only; make structural changes in a system body` |
| `emit` / `on` in `when:` | `` `OP` cannot be used in a `when:` guard `` | `system guards are read-only; handle events in a system body` |
| `rand` / `srand` in `when:` | `` `OP` cannot be used in a `when:` guard `` | `system guards must not advance random state` |
| `puts` / `print` / `clock` / `sleep` / `exit` / `World.stop` / `World.tick` / `World.run` / `Window.open` in `when:` | `` `OP` cannot be used in a `when:` guard `` | `system guards must be read-only` |
| `Draw.X` in `when:` (any system kind) | `` `Draw.X` cannot be used in a `when:` guard `` | ``move drawing into the body of a `render system` `` |
| Calling `def f` (which draws) from `when:` (any system kind) | `` `f` draws and cannot be called from a `when:` guard `` | ``called from a `when:` guard here`` (+ `note:` pointing to `Draw.*` and call chain) |
| `Time.alpha` in simulation system `when:` | `` `Time.alpha` can only be read in a `render system` `` | ``interpolation `Time.alpha` is only available during rendering`` |
| Calling `def f` (which reads `Time.alpha`) from simulation system `when:` | `` `f` reads `Time.alpha` and can only be called from a `render system` `` | `called from simulation code here` (+ `note:` pointing to `Time.alpha` and call chain) |

#### Interaction with `gpu system` and `strict gpu system`

- `src/check/gpu.rs` checks `system.body` only and **does not** apply GPU
  32-bit / plain-value restrictions to `system.guard`.
- A `gpu system` or `strict gpu system` may freely use 64-bit `Int`/`Float`,
  `String`, `[T]`, `World.count`, `Keyboard.*`, `Mouse.*`, `Window.*`, `e[C]`,
  `e.alive?`, `e.has?`, and helper `def`s in its `when:` guard.
- A helper `def` called from a `gpu system`'s `when:` guard (and not from any
  GPU block body) is checked only as ordinary 64-bit read-only CPU code. If
  the same helper `def` is also called from a GPU block body, the GPU body call
  still enforces GPU rules on that `def` as usual, while the `when:` call runs
  its 64-bit CPU version.

---

### Compiler internals (AST, TIR, checker, emitter, tools)

#### TIR representation (`src/tir.rs`)

`tir::System` gains:

```rust
/// Optional `when:` guard, evaluated on the CPU in 64-bit ordinary Midnight
/// before the system runs. Its block always has a `Bool` tail value.
pub guard: Option<Body>,
```

Storing the guard as `Option<tir::Body>` (rather than a bare `Expr`) handles
hidden `$` locals generated by `case` expressions, local variables declared
inside `if`/`case` expression branches, and reference-count drops cleanly
without touching `system.body.locals` (which for GPU systems holds GPU-only
locals).

Required traversal updates across `src/tir.rs` and `src/check/`:

- **`tir::visit::program`:** Walk `system.guard` (when `Some`) immediately
  before `system.body` for every system.
- **`Capabilities::of` (`src/tir.rs`):**
  - `threads`, `window`, `draws`, `text`, `images`: automatically covered once
    `visit::program` walks `system.guard`.
  - `ordinary_trig`: MUST walk `system.guard` for **every** system, **including
    `system.gpu == true`**, because `when:` always runs in ordinary 64-bit C
    even on a GPU system. (A `gpu system` whose `when:` calls `Math.sin` must
    link `runtime/midnight_trig.c`.)
  - `render_uses_alpha`: MUST include direct and transitive `Time.alpha` reads
    from `system.guard` on render systems (`system.render == true`), alongside
    `system.body`.
- **`Checker::check_bodies`, `SystemInfo`, `return_stmt`, & `deferred_calls`
  (`src/check.rs`, `src/check/decls.rs`, `src/check/stmts.rs`):**
  - Add `BodyKind::Guard` to `BodyKind` and `guard: Option<tir::Body>` to
    `SystemInfo`.
  - In `src/check/stmts.rs` (`return_stmt`), check `self.cx.kind ==
    BodyKind::Guard` before matching `self.cx.ret`: report `` `return` cannot
    be used in a `when:` guard `` at `span` with label ``evaluate to a `Bool`
    expression, or move the logic into a `def` ``, probe any returned
    expression, set `self.cx.unreachable = true`, and return `None`.
  - In `src/check/decls.rs` (`check_bodies`), when `decl.guard` is
    `Some(guard_expr)`, check it in `FnCtx::new(BodyKind::Guard)` (`gpu:
    false`) via `self.condition(guard_expr, false)`, wrapping `Some(expr)` into
    `tir::Body { locals: cx.locals, block: tir::Block { stmts: vec![], value:
    Some(Box::new(expr)) } }`.
  - In `Checker::finish()` (`src/check.rs`), walk `system.guard` as well as
    `system.body` in the `self.deferred_calls` fixup loop so calls to
    inferred-return helper `def`s inside `when:` receive their resolved return
    type.
- **Render-only & purity passes (Spec 0015):**
  - Check `system.guard` for read-only purity on all systems.
  - Check `Draw.*` forbidden on all `system.guard`s (directly and transitively
    through called `def`s). On simulation systems, direct and transitive
    `Draw.*` inside `system.guard` report only the `when:` guard diagnostic
    (not Spec 0015's simulation-body `Draw.*` diagnostic).
  - Do not record `self.first_draw` in `src/check/stmts.rs` when
    `self.cx.kind == BodyKind::Guard` (or run guard `Draw.*` rejection before
    the `first_draw` check) so `Draw.*` inside `when:` in a program without
    `Window.open` reports `` `Draw.X` cannot be used in a `when:` guard ``
    directly in one step instead of asking for `Window.open`.
  - Check `Time.alpha` forbidden on simulation systems' `system.guard`s
    (directly and transitively), and include render systems' `system.guard`s
    when computing `program.capabilities.render_uses_alpha` (directly and
    transitively).
- **Effects pass (`src/check/effects.rs`):**
  - **Query numbering:** Walk `system.guard` before `system.body` so every
    `World.count` (and any `every` inside an `if`/`case` expression branch) in
    `when:` gets a unique `QueryId`.
  - **`gpu_named`:** Continues to inspect `system.body` of GPU systems only
    (not `system.guard`, which runs on CPU).
  - **Loop splitting (`Run`):** Scan and classify any `every` inside
    `system.guard` as ordinary CPU loops (`analysis.body`), never `Run::Gpu`,
    even when `system.gpu == true`; place the resulting `Run` verdicts into
    `system.guard` alongside `system.body`.
- **Overwrite pass (`src/check/overwrite.rs`):**
  - `overwrite::mark` intentionally skips `system.guard` because read-only
    guards can never write or overwrite a component (`Term::Component.overwritten`
    is always `false` there).

#### Code generation (`src/emit.rs` and `src/emit/names.rs`)

- **`src/emit/names.rs`:** Add `names::guard(name: &str) -> String` returning
  `format!("SG_{}", sanitize(name))` (matching `names::system`'s `S_` and
  avoiding `src/emit/gpu.rs`'s `G_` / `GF_` / `Geq_` / `Gb*` GPU namespace;
  system names never end in `?` or `!`). Update the prefix table in
  `src/emit/names.rs`'s module comment.
- **Guard function emission (`src/emit.rs`):**
  - When `system.guard` is `None`, emit **nothing extra**—generated C
    (`emit-c`, aside from the `"0.16.0"` version string in `MnProgram`) and
    WGSL (`emit-wgsl`) for unguarded systems stay byte-for-byte identical to
    Midnight 0.15.
  - When `system.guard` is `Some(guard)`, emit a static helper function right
    before the system function, pushing `(guard_header.clone(), None)` to
    `protos` and emitting `self.line_directive(guard_span)` (using the guard
    expression's span) ahead of the definition:
    ```c
    static bool SG_move(void) {
        /* emitted by FnCx::new(&mut self, guard, Type::Bool).function(guard) */
    }
    ```
    Using `FnCx` automatically handles hidden `$` locals, string/list
    reference-count cleanup on exit, `mn_gpu_use` / `mn_get_synced`
    (`mn_gpu_row(..., MN_ROW_READ)`) if the guard reads a GPU-named component,
    and `func_used` marking for any helper `def` called only from `when:`.
- **System function emission (`src/emit.rs`):**
  - For a CPU `system` or `render system` with a guard:
    ```c
    static void S_move(void) {
        if (!SG_move()) return;
        /* existing body */
    }
    ```
  - For a `gpu system` or `gpu render system` with a guard:
    ```c
    static void S_sim(void) {
        if (SG_sim()) {
            mn_gpu_run(&Gb0);
            mn_gpu_run(&Gb1);
        }
        mn_gpu_submit(); /* emitted only when next system in the same phase is non-GPU */
    }
    ```
  - **Critical invariant on `mn_gpu_submit()`:** Placing `mn_gpu_submit()`
    *outside* `if (SG_sim())` guarantees that if an earlier GPU system `A`
    queued compute passes, guarded GPU system `B` is skipped (`SG_B() ==
    false`), and CPU system `C` follows in the same phase, `A`'s queued passes
    are still submitted before `C` starts. When no passes were queued,
    `mn_gpu_submit()` is a cheap no-op.
- **`src/emit/gpu.rs` (`gpu::Plan::new`):** Continues to scan `system.body` of
  GPU systems only (not `system.guard`), so components read only in `when:` are
  never spuriously marked GPU-resident or widened to 4-byte alignment.

#### Compiler tools (`midnight plan`, `midnight loops`, JSON, eval harness)

- **`midnight plan` (`src/plan.rs`):**
  - Consistent with `src/plan.rs`'s existing rule (*"Every statement is taken to
    run"*), guarded systems are planned conservatively as though their guards
    evaluate to `true`.
  - Guard walking applies in both phases of Spec 0015's phase-ordered loop
    (simulation systems first, then render systems), preserving each system's
    original `who` index in `program.systems` so guarded render systems resolve
    to `Stage::System { render: true, .. }`.
  - For a CPU `system` or `render system`: walk `system.guard` with the same
    CPU `Walker` immediately before `system.body.block` so any GPU-named
    component read in `when:` is accounted for ahead of `body` (preventing a
    later overwrite in `body` from masking a read in `guard`).
  - For a `gpu system` or `gpu render system`: walk `system.guard` with a CPU
    `Walker`. Only if `walker.uses` is non-empty (meaning the guard reads a
    GPU-named component via `e[C]` or a helper `every`), push a CPU step
    `Step { who, gpu: false, uses: walker.uses }` immediately ahead of that
    system's GPU block steps. When `when:` reads only resources, constants,
    `Time`, input, or `World.count` (the common case), `walker.uses` is empty
    and zero extra steps or transfers are emitted.
  - Output format (text and JSON `format` 3) is unchanged.
- **`midnight loops` (`src/loops.rs`):**
  - Walk `system.guard` with the same `stands_in` (`StandsIn::System { name,
    gpu, strict, render }`) alongside `system.body` so any outer `every` written
    inside an `if`/`case` expression in `when:` is reported under that system's
    declaration label (classified as `cores` or `one core`, never `gpu`;
    `src/loops.rs`'s source-span sort places guard loops ahead of body loops
    automatically). Any `every` in a helper `def` called by `when:` continues to
    appear under `def NAME`.
  - Output format (text and JSON `format` 3) is unchanged.
- **`MIDNIGHT_GPU=stats`:**
  - Unchanged format. When a `gpu system` or `gpu render system` is skipped by
    `when:`, that tick/render records zero GPU dispatches, uploads, or
    downloads for it.
- **JSON schema (`docs/json.md`):**
  - `format` stays `3`; no schema changes are needed.
- **Eval harness (`src/bin/midnight-eval/grade.rs`):**
  - Verify `declaration()` handles trailing `when: ...` on all six system
    header forms (already stops after parsing the system identifier; add unit
    tests covering `system NAME when: ...`, `gpu system NAME when: ...`,
    `strict gpu render system NAME when: ...`).

---

### What this must not preclude

1. **Single-spelling bare calls and `midnight tidy`:**
   - Guard expressions use ordinary Midnight expression syntax, so tightening
     zero-arg call parentheses and adding `midnight tidy` apply uniformly
     inside `when:` expressions with no special cases.
2. **The View (camera, layers, logical scaling) and 3D:**
   - Mode-gated 2D/3D render passes (`render system draw_world when: ...`,
     `gpu render system draw_leaves when: ...`, `render system draw_overlay
     when: ...`) compose cleanly with cameras, layers, and multi-pass 3D
     rendering.
3. **Sound (SDL 3 audio):**
   - Audio simulation systems can use `when:` guards (`system play_music when:
     !Settings.muted`) without special cases; sound emission remains forbidden
     inside `when:` itself because guards are read-only.
4. **Tagged enums and pattern matching:**
   - Once tagged enums exist, `case Game.state` or predicate helpers inside
     `when:` work directly because `tir::System.guard` already supports full
     `Body` lowering (hidden `$` locals and expression blocks).
5. **Grouped system guards, namespaces/modules, and system scheduling:**
   - A future system-set or module-level guard can compose conjunctively
     (`group_guard && system_guard`) with per-system `when:` guards without
     changing any existing program's syntax or semantics.
6. **Exact world snapshots, time-travel, and rollback:**
   - Because `when:` is strictly read-only and deterministic on the CPU,
     restoring a world snapshot restores the exact activation state of every
     system with zero hidden guard state.

---

### Tests and examples

- **Parser & diagnostics (`src/parser/tests.rs`, `tests/fail/`):**
  - Valid `when:` on all six system forms, including multi-line continuation
    after `&&` / `||` and parenthesized multi-line conditions.
  - Invalid forms: missing `:` (`system a when x`), missing expression
    (`system a when:\n`, `system a when: end`), `if:` / `if` / `unless:` /
    `unless` on system header, duplicate `when:` (`system a when: x when: y`),
    accidental `=` inside `when:` (`system a when: Game.x = 1`), `when:` with
    parentheses on system (`system a() when: x`), stray `do` block in `when:`.
- **Type & purity checking (`src/check/tests/`, `tests/fail/`):**
  - Non-`Bool` guard (`Int`, `String`, enum) verifying `condition must be
    \`Bool\`, found \`TYPE\`` and truthiness hints.
  - `return` directly inside an `if`/`case` branch in `when:` (rejected), vs.
    `return` inside a helper `def` called by `when:` (allowed).
  - Every forbidden effect directly in `when:` and transitively through a
    helper `def` (including via `CompoundOp::Method`): resource write (`R.f =`,
    `R.f +=`, `R.xs.push`, `R.xs.pop`, `R.xs.delete_at`, `R.xs.clear`,
    `Window.background =`), component write (`e[C] =`, `e[C].f =`,
    `e[C].xs.push`, `every` view write), `Time.dt =`, `spawn`, `despawn`, `add`,
    `remove`, `emit`, `on`, `rand`, `rand(n)`, `srand`, `puts`, `print`,
    `clock`, `sleep`, `exit`, `World.stop`, `World.tick`, `World.run`,
    `Window.open`, `Draw.*` (on both simulation and render systems, including
    without `Window.open` to confirm `first_draw` does not mask the guard
    error).
  - Allowed local-list mutations (`xs.push`/`pop`/`delete_at`/`clear`) inside
    a helper `def` or `if` block in `when:`.
  - `Time.alpha` in a simulation system's `when:` (direct and via helper `def`,
    rejected) vs. in a render system's `when:` (allowed).
  - `render system show when: false` in a program with no `Window.open` still
    rejected with the missing-window diagnostic.
- **Runtime behavior (`tests/run/`, `tests/panic/`, `gpu_programs`,
  `tsan_programs`, `window_drawn`):**
  - Constant guards (`when: true`, `when: false`) and an empty guarded system
    compiling cleanly with `-Wall -Wextra -Werror` in release and debug modes.
  - Same-tick immediate visibility: system `A` transitions a resource enum;
    system `B when:` after `A` runs in that same tick, while system `C when:`
    before `A` waits until the next tick.
  - Events (`on`) in a skipped system: events emitted while skipped expire
    after two ticks normally and are seen if the system resumes on the next
    tick.
  - Helper `def` called *only* from `when:` (verifies `func_used`, zero
    `-Werror=unused-function` warnings, and clean refcount teardown in
    `--debug` when `when:` allocates temporary strings/lists or evaluates
    `case`), plus a helper `def` called by **both** a `gpu system`'s `when:`
    (64-bit CPU) and its GPU body (32-bit GPU).
  - `gpu system` and `strict gpu system` with `when:`:
    - Guard using CPU-only constructs (`World.count(Particle) > 0`,
      `Keyboard.down?`, `String` comparison, `Math.sin` verifying
      `Capabilities.ordinary_trig`).
    - `MIDNIGHT_GPU=stats` test proving a skipped `gpu system` (and `strict gpu
      system`) performs 0 dispatches/uploads/downloads on skipped ticks and
      runs normally when the guard flips to `true`.
    - Chain test: unguarded `gpu system A` → skipped `gpu system B when: false`
      → CPU `system C` reading `A`'s output, proving `mn_gpu_submit()` still
      flushes `A` before `C` runs.
    - `gpu system` whose `when:` reads a GPU-named component via `e[C]`
      verifying both runtime accuracy and `midnight plan` reporting the `rows`
      download.
  - `render system` and `gpu render system` (and `strict gpu render system`)
    with `when:`:
    - Mode switching between two render systems (`Title` vs. `Playing`) tested
      via `MIDNIGHT_DRIVE` (`draws`, `capture`, `render ALPHA`).
    - `render system ... when: Time.alpha >= 0.5` (and via a helper `def`
      called only from `when:`): unit tests asserting
      `program.capabilities.render_uses_alpha == true` (and `emit-c` emitting
      `true` in `MnProgram`) vs. `false` when no render body or guard reads
      `Time.alpha`, plus headless `MIDNIGHT_DRIVE` tests verifying
      `render 0.25` skips the system and `render 0.75` runs it.
    - Skipped `gpu render system` records zero GPU render dispatches in
      `MIDNIGHT_GPU=stats`.
  - Runtime errors inside `when:` (`tests/panic/`):
    - Dead `e[Health]` read or division by zero in a simulation `when:` (and in
      a multi-line `when:` verifying the reported line number is the failing
      expression's line, not the `system` header line).
    - Failing render-system `when:` in headless mode: does not panic during
      `tick` (lazy headless rendering), and panics at the guard's line with
      status 1 when `draws` or `render` runs.
- **Tools (`tests/plan/`, `tests/loops/`, `tests/harness/`):**
  - `midnight plan` tests: guarded `gpu system` reading only a resource (0
    transfers) vs. guarded `gpu system` reading a GPU component via `e[C]`
    (`rows` download), and guarded `render system` resolving to
    `Stage::System { render: true, .. }`.
  - `midnight loops` test: `every` inside a helper `def` called by `when:`, and
    `every` inside an `if` expression in a `gpu system`'s `when:` classified as
    CPU (`cores` / `one core`), not `gpu`.
  - `midnight-eval` unit tests in `grade.rs` for `declaration()` with `when:`.
- **Byte-for-byte preservation:** Every valid Midnight 0.15 program without
  `when:` emits identical C (`emit-c`, aside from the `"0.16.0"` version string
  in `MnProgram`) and byte-for-byte identical WGSL (`emit-wgsl`) to 0.15.0.
- **Documentation & example:**
  - Document `when:` in `docs/language.md` ("Systems and ticks", "Drawing",
    "GPU systems", "Grammar", and "Not in 0.16"), update
    `skills/midnight/SKILL.md` (staying <= 150 lines), and update
    `tests/COVERAGE.md`.
  - Add or update a compact example (e.g., pause/title mode in a small windowed
    example or a dedicated guarded example) exercising `when:` across
    simulation, GPU, and render systems.

## Acceptance criteria

1. All six system declaration forms accept an optional `when: EXPR` guard
   clause, and invalid guard headers (`when` without `:`, empty `when:`,
   `if:`/`unless:`, duplicate `when:`, accidental `=`, stray `do`, `return` in
   `when:`) produce the specified one-line diagnostics.
2. `when:` requires a `Bool` expression and enforces transitive read-only
   purity (identical to Spec 0015 render systems, plus forbidding `Draw.*`)
   across all six system kinds, reporting call-chain notes for impure helper
   `def`s.
3. `when:` always executes on the CPU in 64-bit ordinary Midnight before its
   system's turn in source order—allowing `World.count`, `Keyboard.*`,
   `Mouse.*`, `Window.*`, strings, lists, `e[C]`, and 64-bit `Math.sin`/`cos`/
   `tan`/`atan2` even on `gpu system` and `strict gpu system`—while a render
   system's `when:` may read `Time.alpha` (setting
   `program.capabilities.render_uses_alpha = true`) and a simulation system's
   `when:` rejects `Time.alpha`.
4. A skipped system of any of the six forms (`system`, `gpu system`, `strict
   gpu system`, `render system`, `gpu render system`, `strict gpu render
   system`) executes none of its body and launches zero GPU dispatches,
   uploads, or downloads (verified via `MIDNIGHT_GPU=stats` on hardware and
   `llvmpipe`), while preserving `mn_gpu_submit()` flushing for any preceding
   GPU system followed by a CPU system.
5. `midnight plan`, `midnight loops`, and `midnight-eval`'s `grade.rs` handle
   guarded systems accurately, and JSON output stays on `format` 3 with all
   existing JSON tests passing.
6. Every valid Midnight 0.15 program without `when:` emits identical C
   (`emit-c`, aside from the `"0.16.0"` version string in `MnProgram`) and
   byte-for-byte identical WGSL (`emit-wgsl`) to 0.15.0.
7. All debug builds of guarded programs (including guards allocating temporary
   strings/lists and `case` expressions) finish with zero sanitizer reports and
   zero leaked buffers.
8. `nix develop -c cargo test`, `nix develop -c cargo clippy --all-targets --
   -D warnings`, `nix develop -c cargo fmt --check`,
   `MIDNIGHT_TEST_GPU=software nix develop -c cargo test`,
   `MIDNIGHT_TEST_GPU=hardware nix develop -c cargo test`,
   `MIDNIGHT_TEST_TSAN=1 nix develop -c cargo test`,
   `nix develop -c bash tests/window/test.sh OUT`, and `nix flake check` all
   pass cleanly.
9. `docs/language.md` (updated to Midnight 0.16), `Cargo.toml` (`0.16.0`),
   `skills/midnight/SKILL.md` (<= 150 lines), and `tests/COVERAGE.md` are
   updated and consistent with the compiler.

---

## Outcome

Implemented in Midnight **0.16.0** (JSON `format` stays `3`).

### Verification

- **Parser, AST, and header diagnostics:**
  Added `guard: Option<Expr>` to `ast::SystemDecl` and parsed `when: EXPR`
  across all six system declaration forms (`system`, `gpu system`, `strict gpu
  system`, `render system`, `gpu render system`, `strict gpu render system`),
  with multi-line continuation and dedicated diagnostics for missing `:`, empty
  `when:`, `if`/`unless` headers, duplicate `when:`, accidental `=`, and stray
  `do` blocks.
- **TIR, type checking, read-only purity, and `Time.alpha`:**
  Added `guard: Option<Body>` to `tir::System`, `BodyKind::Guard`, `return`
  rejection inside `when:`, `deferred_calls` fixups over guards,
  `tir::visit::program` and `Capabilities::of` updates (`ordinary_trig` on all
  system guards including GPU systems, `render_uses_alpha` on render system
  guards), full transitive read-only purity + `Draw.*` rejection (including
  suppressing `first_draw` in `BodyKind::Guard` and checking `Draw.*`
  separately from `Time.alpha` in mixed helpers), and `effects.rs` query
  numbering and CPU loop classification for guards. Covered by unit tests and
  14 new `tests/fail/when_*` programs.
- **Code generation, tools, and example:**
  Added `names::guard` (`SG_*`) and emitted guarded `S_*` functions in
  `src/emit.rs` (keeping `mn_gpu_submit()` outside `if (SG_name())` for guarded
  GPU systems and leaving unguarded systems unchanged), integrated guards into
  `src/plan.rs`, `src/loops.rs`, and `src/bin/midnight-eval/grade.rs`, and
  added `examples/sparks.12am` alongside `tests/run/when_*`,
  `tests/panic/when_*`, `tests/plan/when_guard.12am`, and
  `tests/loops/when_guard.12am`.
- **Full suite:** 474 compiler unit tests, 5 `midnight-eval` unit tests, 96
  eval harness tests, 140 integration suite tests, `gpu_programs` (246 builds
  of 123 programs), `window_drawn` (216 runs of 27 programs, 328 captures),
  `window_frames` (8 runs of 4 programs, 530 captures),
  `gpu_stats_match_expected` (42 runs of 21 programs), `tsan_programs` (177
  programs) and `tsan_pool_stress`, `window_shown`, `window_keeps_time`,
  `window_decoupled_run`, `skill_is_short_and_works`
  (`skills/midnight/SKILL.md` at 150 lines), `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --check`, `nix flake check`, `nix run .#gpu-test`, and
  `nix run .#window-test` all pass cleanly.

### Differences from the design

None.
