# Midnight

A compiled language for games and simulations, built around entities,
components and systems. The compiler is Rust with no crates; it emits C11
that is built together with a C runtime. For each `every` of a `gpu
system` it also emits a WGSL shader, which the runtime runs through
`wgpu-native`. A GPU block that
runs on the CPU, and an ordinary `every` the compiler finds independent, run
in pieces on several threads, with the output of one. A program with a
window shows it through SDL 3, takes the keyboard and the mouse from it,
and draws its frames, shapes, text and images, on the same device, or runs headless. Any program
can be driven by commands, which let it run a tick at a time and print
its entities and resources between ticks, from a file or, in a session,
from standard input; `midnight session` holds a program in a session
(`src/session.rs`, a holder over a Unix socket) for `midnight drive`.
The compiler and programs write JSON lines when asked. `evals/` measures how well agents work with it
from its documentation and tools alone; its harness is `src/bin/midnight-eval/`, a
second binary of the crate. `README.md` has the overview.

## What defines what

- `docs/principles.md` comes before any spec: a spec says how it serves
  the principles, and a change that works against one says so and why.
- `docs/language.md` is the definition of the language. Where the compiler
  and the reference disagree, one of them has a bug; decide which before
  changing either.
- `docs/json.md` defines the JSON forms: of the compiler's output with
  `--format json`, and of every line a program writes to standard error
  with `MIDNIGHT_FORMAT=json`. Each is made from the same data as its
  text form and says no less.
- `docs/testing.md` defines the test suites, fixtures, expected files,
  thread/GPU/window/session modes, and eval checks.
- `runtime/font.txt` is the definition of every glyph `Draw.text` draws,
  part of the reference's "Text": the compiler makes the font's table from
  it and the reference renderer reads it. Nothing else holds the glyphs.
- `docs/png.md` is the definition of how Midnight reads a PNG file, part of
  the reference's "Images".
- `docs/trig.md` is the definition of Midnight's exact 64-bit and 32-bit
  trigonometry (`Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2`), part of
  the reference.
- `docs/srgb.md` is the definition of the decode table of light (the
  linear light of each sRGB byte) and of the encode rule that lays light
  onto the frame, part of the reference's "Light": the compiler makes
  `midnight_srgb.h` from its table and the reference renderer reads it.
  Nothing else holds the table.
- `skills/midnight/SKILL.md` is the guide for agents that work with
  Midnight, an Agent Skill of at most 150 lines: how to work, pointing
  into the reference for what things mean. A change to the reference or
  the commands that makes it wrong changes it in the same commit.
- `specs/NNNN-name.md` is one spec per change, with a status line, acceptance
  criteria and, once implemented, an Outcome. Work starts from an approved
  spec. A draft spec is not to be implemented.
- The language and the compiler share one version, `0.MINOR.PATCH`, in
  `Cargo.toml` and at the top of the reference. A spec that changes
  the reference raises the minor number. A fix to the compiler or the
  runtime that leaves the reference alone raises the patch number.
- Three files are contracts between stages. Change them deliberately and
  update both sides in the same commit:
  - `src/ast.rs`: parser to checker.
  - `src/tir.rs`: checker to emitter. The typed program is the only thing a
    backend, `midnight plan` or `midnight loops` reads. It carries where
    every `every` runs (`Run`), which `src/check/effects.rs` works out, and
    which runtime parts the program uses (`Capabilities`): the emitter,
    driver and `midnight loops` read those verdicts and decide nothing
    themselves.
  - `runtime/midnight_rt.h`: generated C to runtime. Its comments are
    requirements on the C runtime (`midnight_rt.c` and its companion files).
    Its "GPU systems" section is also the contract for generated shaders,
    and a requirement on `midnight_gpu.c`. Its "Several threads" section is
    the contract for the function of an independent `every`: what a piece is,
    and what code that runs in one may call.
- `runtime/midnight_internal.h` is the internal contract between the C
  runtime's own files (`midnight_rt.c`, `midnight_drive.c`,
  `midnight_gpu_host.c`, `midnight_window_state.c`, `midnight_png.c`,
  `midnight_loops.c`). Generated code never includes it.
- `runtime/midnight_gpu.h` is what the runtime and `midnight_gpu.c` need
  from each other, and what `midnight_render.c`, `midnight_render_2d.c` and
  `midnight_window.c` need of the device. Generated code never includes it.
- `runtime/midnight_render.h` is what the runtime, `midnight_render.c`,
  `midnight_render_2d.c` and `midnight_window.c` need of the offscreen
  renderer and its 2D pass (`MnSpan`, `MnFrame`, `mn_render_record`,
  `mn_render_target_view`, `mn_render_read`, `mn_render_finish`, and,
  with light, `MnLightTargets` and `mn_render_light_targets`), and
  declares the texels `midnight_images.c` defines.
  `midnight_render.c` and `midnight_render_2d.c` use neither SDL 3 nor
  `WGPUSurface`. Generated code never includes it.
- `runtime/midnight_window.h` is what the runtime and `midnight_window.c`
  need from each other (SDL 3 window, input polling, `WGPUSurface`
  presentation and blit). Generated code never includes it.
- `runtime/midnight_pool.h` is what `midnight_loops.c` and `midnight_pool.c`
  need from each other. Generated code never includes it, and
  `midnight_pool.c` uses nothing of the rest of the runtime.

## Commands

Nothing is installed outside the flake. From the repository root:

```sh
nix develop -c cargo test                  # unit tests and every test program, both build modes; the evals' harness
nix develop -c cargo test --test harness   # the evals' harness alone
nix develop -c cargo clippy --all-targets -- -D warnings
nix develop -c cargo fmt
nix develop -c cargo run -- run FILE.12am  # also: build, check, emit-c; add --debug
nix develop -c cargo run -- tidy FILE.12am # fix mechanical parenthesis slips; add --check or --format json
nix develop -c cargo run -- loops FILE.12am  # where each loop runs, and what keeps one on one core
nix develop -c cargo run -- assets FILE.12am # declared images and sheets; add --write DIR [--scale N]
nix develop -c cargo run -- check --format json FILE.12am  # JSON lines; also build, run, plan, loops, assets, tidy
nix develop -c cargo run -- session start FILE.12am  # then `drive 'tick 3' 'query Ball'`, `session stop`
nix flake check                            # package, clippy, rustfmt, nixfmt, evals' harness, GPU programs on llvmpipe, ThreadSanitizer, windows
nix run .#bench                            # timings against bench/baseline.c
nix run .#bench-cores                      # loops on one thread and on all cores
nix run .#gpu-test                         # GPU programs on this machine's GPU, both build modes
MIDNIGHT_TEST_GPU=software nix develop -c cargo test   # the suite, plus GPU programs on llvmpipe
MIDNIGHT_TEST_GPU=hardware nix develop -c cargo test   # the suite, plus GPU programs on this machine's GPU
MIDNIGHT_TEST_TSAN=1 nix develop -c cargo test         # the suite, plus the pool and the programs under ThreadSanitizer
MIDNIGHT_TEST_FLOAT32=1 nix develop -c cargo test float32  # the text of every finite Float32
nix develop -c bash tests/window/test.sh OUT           # windows inside a compositor of their own, on this machine's GPU
nix run .#window-test                                  # the same with the packaged compiler
nix run .#eval -- run [--tasks A,B] [--models M,N] [--trials K] [--label L]  # agents on the eval tasks, at HEAD
nix run .#eval -- report RESULTS           # also: compare A B; grade TASK FILE; grade --run RESULTS
nix run .#eval -- self-test [TASK...]      # every task's own programs grade as they should
nix run .#eval -- isolation                # haiku tries to leave its directory; the token must reach nothing
```

`nix run .#eval -- run` starts Claude Code sessions: it needs the network
and the account, and costs usage. `evals/README.md` has the details.

Nothing opens a window on the desktop it is run from: a program with a
window runs headless, or inside `tests/window/compositor.sh`, which starts
a sway of its own that shows nothing and has no input devices, and a
session bus of its own. Nothing sends input to the desktop either: that
sway gets a keyboard and a pointer from `tests/window/input.c` while
`window_input` and `input_client_takes_its_commands` run, and from
nothing else, and `input.c` refuses any compositor whose outputs are not
all headless.

Flakes see only files known to git: `git add` a new file before a `nix`
command that needs it.

## Rules

- No crates. The lexer, parser, diagnostics and argument parsing are written
  by hand, and `Cargo.lock` lists one package.
- No `unsafe` in the compiler or the evals' harness.
- `midnight_rt.c` and `midnight_drive.c` are C11 with libc and libm only,
  and define `_POSIX_C_SOURCE` for `clock_gettime`, `nanosleep` and
  `getline` (with which every program reads the commands of
  `MIDNIGHT_DRIVE`). `midnight_trig.c` is C11 with libc and libm only,
  compiled only into programs whose ordinary C code calls `Math.sin`,
  `Math.cos`, `Math.tan`, `Math.atan2` or `Camera2D` coordinate conversions;
  its functions (`mn_sin`, `mn_cos`, `mn_tan`, `mn_atan2`,
  `mn_camera2d_*`) are pure, reentrant and safe in split-loop pieces.
  `midnight_loops.c` and `midnight_pool.c` are compiled
  with `-DMN_THREADS -pthread` only into programs with a loop that can be
  split (a GPU system or an independent `every`), and use POSIX threads,
  thread-local storage and `sigsetjmp`; any other program is built without
  them, has no threads and reads no `MIDNIGHT_THREADS`.
  `midnight_gpu_host.c` is compiled only into programs with a GPU system or
  a window. `midnight_gpu.c` is C11 with libc, libm and `wgpu-native`, and
  is compiled only into programs with a GPU system or a window; a program
  with neither links neither it nor `wgpu-native`.
- `midnight_window_state.c` is compiled with `-DMN_WINDOW` only into
  programs with a window (using `clock_nanosleep` on Linux or `nanosleep`
  on macOS for pacing when shown). `midnight_render.c`, `midnight_render_2d.c`
  (C11 with libc, libm and `wgpu-native`), and `midnight_png.c` are compiled, with
  `-DMN_RENDER` and `midnight_gpu.c`, into programs with a window whenever
  `MIDNIGHT_GPU_FLAGS` is set, enabling headless `capture` without SDL 3.
  `midnight_window.c` (C11 with libc, libm, SDL 3 and `wgpu-native`) is
  compiled with `-DMN_WINDOW_SHOW` only when both `MIDNIGHT_GPU_FLAGS` and
  `MIDNIGHT_WINDOW_FLAGS` are set. `midnight_render*.c` and
  `midnight_window.c` are called from the thread that runs the ticks and no
  other. A headless window never starts SDL.
- In a program that draws text, the driver writes `midnight_font.h`, the
  font's table made from `runtime/font.txt`, beside `midnight_render_2d.c`,
  and builds with `-DMN_TEXT` whenever `-DMN_RENDER` is enabled; only
  `midnight_render_2d.c` includes the header, and generated code never does.
  A program that draws no text is built without either, and its C and
  shaders are those it had before text existed.
- In a program that paints gradients (a draw whose color is a
  `Gradient`), the driver writes `midnight_strict.h`, the WGSL of the
  strict `/` and `sqrt` (`s32_div`, `s32_sqrt`) printed from the same IR
  as the shaders of strict GPU systems, beside `midnight_render_2d.c`, and
  builds with `-DMN_GRADIENTS` whenever `-DMN_RENDER` is enabled; only
  `midnight_render_2d.c` includes the header, and generated code never
  does. A program with no gradient is built without either, and its
  generated C and shaders are unchanged.
- In a program with light (a render system whose `blend:` is
  `Blend::Add`), the driver writes `midnight_srgb.h`, the decode table
  made from `docs/srgb.md`, and `midnight_strict.h` beside
  `midnight_render_2d.c`, and builds with `-DMN_LIGHT` whenever
  `-DMN_RENDER` is enabled: the light module, its strict coverage, the
  light target, the copy of the frame and the composite. Only
  `midnight_render_2d.c` includes the headers, and generated code never
  does. A program without light is built without `-DMN_LIGHT` and
  `midnight_srgb.h`, and its generated C and shaders are unchanged.
- In a program that draws images (`Draw.image`), the driver writes
  `midnight_images.bin`, every declaration's RGBA texels in declaration
  order, beside `midnight_images.c`, and builds with `-DMN_IMAGES` and
  `midnight_images.c` whenever `-DMN_RENDER` is enabled; only
  `midnight_images.c` embeds the file, with the C23 `#embed` extension
  under a pragma, and includes nothing of the runtime, and generated code
  never does. A program with no
  `Draw.image` is built without either, and its generated shaders (and C,
  when it declares no image) are unchanged.
- All of them must stay free of anything that makes a program's output
  depend on addresses, hash order of pointers or wall-clock time (apart
  from `clock`, `sleep` and `srand` with no argument). With
  `midnight_gpu.c`, output may depend on the device only as "Determinism"
  in the reference allows. A window's pace waits for the clock and changes
  nothing a program computes; what the desktop does enters only when a
  tick begins, a headless run takes it from its commands alone, and a
  driven one takes its keyboard, mouse and focus from its commands.
- Exactness is for simulation state; slight GPU differences in rendered
  pixels are acceptable when explicitly bounded in the reference. Keep the
  text account of draws exact and never let a program read its own pixels
  back into simulation state.
- Nothing may make a program's output, exit status or run-time error depend
  on the number of threads, on which thread runs a piece, or on the order
  pieces finish in. A loop is split only when the result is exactly the
  one-thread result; the size of a piece and the choice to split depend on
  the loop and its rows, never on the thread count.
- Code that runs in a piece calls only what "Several threads" in
  `midnight_rt.h` lists. The rules of an independent `every` in the
  reference and that list change together.
- All-zero bytes are a valid value of every type. Generated code and the
  runtime both rely on it.
- Generated C and the runtime are compiled with `-Wall -Wextra -Werror` under
  test, in both build modes. A debug build must finish with no sanitizer
  report and no live string or list buffer.
- Never set `LD_LIBRARY_PATH`. The flake clears `NIX_HARDENING_ENABLE`
  wherever `midnight` invokes the C compiler, so programs are built with the
  flags in the mode table of `docs/building.md` and no others. A program
  with a GPU system adds `MIDNIGHT_GPU_FLAGS`, whose runpaths are how it finds
  `wgpu-native` and the Vulkan loader; a program with a window adds
  `MIDNIGHT_WINDOW_FLAGS` too, for SDL 3. `midnight` removes
  `LD_LIBRARY_PATH` for the C compiler and for the program `run` starts.
  The suite runs programs directly: a shell whose `LD_LIBRARY_PATH` was set
  by something else (some launchers set it to their own ALSA) breaks every
  program linked with SDL 3, so unset it before `cargo test`.
- `midnight` compiles each file of a build into its own object and links
  them. The runtime's objects, and the executables `midnight run` builds,
  are kept in the build cache (`src/cache.rs`, "The build cache" in
  `docs/building.md`), named by a hash of everything that can change their
  bytes: the runtime's text, every flag, the C compiler and the variables
  it reads. Anything new that changes how a file compiles goes into that
  hash. A release executable is the same bytes with the cache, without it
  (`MIDNIGHT_CACHE=off`) and from a cold cache.
- The evals run only when a spec asks a question an eval can answer; no
  spec runs them by default. An idea for an eval starts as a spike, a
  few sessions on a rough task read by hand, and becomes tasks, trials
  and a ledger entry only when the spike shows it can tell something.
  Runs that compare are made with the same models, effort, kit and
  trials, and the spec's Outcome has the `compare`. A task added or
  changed is run once per model on the commit that adds or changes it,
  and the results are committed in the next commit. Results are
  committed; transcripts never are.
- Every eval (a set of tasks and the measure read from them) is
  experimental until `evals/ledger.md` records it useful, and an
  experimental eval decides nothing: it may inform. A spec that runs one
  states before the first run which result would change or inform its
  decision (with none, the runs are a regression check only), which
  measure is read, and what would show the eval useful. Before an eval
  is relied on, it shows it can move: no ceiling, and a worse result
  from a reference or compiler made worse on purpose. Its Outcome says
  what the eval added, not counting fixes to the harness or tasks, and
  adds an entry to the ledger. An experimental eval not shown useful
  after two specs is iterated on, replaced or removed. A worse result is
  not a veto by itself: the evals measure writing, not review or
  correctness beyond the task's checks, and the Outcome says what was
  weighed against it.
- The README's paragraph on the evals names no task and no rule of
  grading: every agent the evals start reads the README.

## Tests

Read [`docs/testing.md`](docs/testing.md) before adding or modifying tests,
or before working on threads, GPU mode, window mode, JSON lines, sessions,
or evals.

- Core suites (`tests/run`, `tests/fail`, `tests/panic`, `tests/plan`,
  `tests/loops`, `tests/json`, `tests/session`, `examples/`) run under
  `MIDNIGHT_GPU=off` with `MIDNIGHT_WINDOW=headless` and empty display
  variables (`no_display`), in both release and debug modes.
- Extra modes are gated by environment variables:
  `MIDNIGHT_TEST_GPU=software|hardware`, `MIDNIGHT_TEST_TSAN=1`,
  `MIDNIGHT_TEST_FLOAT32=1`, and `MIDNIGHT_TEST_WINDOW=1` (only inside
  `tests/window/compositor.sh`).
- `tests/COVERAGE.md` maps the reference to the tests. Every construct,
  diagnostic and run-time error has a test; keep it that way when the
  language changes.
- `UPDATE_EXPECT=1 nix develop -c cargo test` rewrites expected files from
  actual output. Read the diff before committing: an expected file is a
  claim about the language, not a snapshot.

## Style

- Use American spellings (`color`, `center`, `neighbor`, `behavior`,
  `favor`, `-ize`) across docs, code, diagnostics, and tests.
- Keep `README.md` short and readable for people; put flags, environment
  variables, tables, and test details in linked files under `docs/` and
  `bench/`.
- Comments say what the code does. Files describe the software, not how it
  came to be written.
- Diagnostics: one line, lower case, backticks around source names, no
  trailing period; the hint goes in the label after the marker.
- Commit messages: a short subject and at most a line or two.
