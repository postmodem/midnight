# Test Suites

Detailed specification of Midnight's test suites, fixtures, expected files,
and test modes. See [`development.md`](development.md) for the high-level
overview and [`../tests/COVERAGE.md`](../tests/COVERAGE.md) for the mapping
from the language reference to individual tests.

## Program suites

- `tests/run/NAME.12am` with `NAME.out`: must print exactly that, with status
  0, in release and debug mode.
- `tests/fail/NAME.12am` with `NAME.err`: `midnight check` must print exactly
  those diagnostics. Each program begins with `# expect:` and `# at:`
  comments that state the intent the `.err` is reviewed against.
- `tests/panic/NAME.12am` with `NAME.err`: must compile, then stop with
  status 1 and exactly that run-time error, within ten seconds.
- `tests/plan/NAME.12am` with `NAME.plan`: `midnight plan` must print exactly
  that, with status 0. Each program begins with an `# expect:` comment that
  states the intent the `.plan` is reviewed against.
- `tests/loops/NAME.12am` with `NAME.loops`: `midnight loops` must print
  exactly that, with status 0. Each program begins with an `# expect:`
  comment that states the intent the `.loops` is reviewed against. Every
  reason `midnight loops` can print has a program here.
- `tests/assets/NAME.12am` with `NAME.assets`: `assets_match_expected` runs
  `midnight assets` and requires exactly that output, with status 0;
  `UPDATE_EXPECT=1` rewrites `.assets` files. `assets_writes_its_images`
  requires `--write` (at scales 1 and 3) to write the declared texels with
  identical bytes across runs, and checks each error of `--write` and
  `--scale`.
- `examples/NAME.12am` with `NAME.out`: as `tests/run`.
- Every program above runs with `MIDNIGHT_GPU=off`: GPU systems run their CPU
  implementation, so the suite needs no device and is exact.
- The suite builds with the build cache of `docs/building.md`, in the
  user's cache folder. `build_cache_keeps_the_bytes` builds with a cache of
  its own and requires a release executable to be the same bytes from an
  empty cache, a full one and `MIDNIGHT_CACHE=off`, a second build to
  compile none of the runtime, and two `midnight run`s to keep one
  executable.
- Exact 64-bit trigonometry: `trig64_is_exact_across_modes` compiles
  `tests/runtime/trig64.c` with `runtime/midnight_trig.c` across release,
  debug (ASan/UBSan), software `NO_FMA` (`-march=x86-64` on x86-64,
  `-DMN_TRIG_NO_FMA` elsewhere) and hardware FMA builds, verifying `mn_sin`,
  `mn_cos`, `mn_tan` and `mn_atan2` against known hard-to-round vectors and
  requiring bit-identical output across all four builds. `g32_trig_helpers_are_accurate`
  in `src/emit/tests/gpu.rs` also verifies the C-emitted 32-bit `g32_*` trig
  helpers on the CPU on every `cargo test`.

## Drawing, text, driving, and queries

- Drawing: `draws_match_expected` runs every program of `tests/run` and
  `examples` that has a `NAME.draws` file headless with `MIDNIGHT_GPU=off`
  and its `NAME.drive`, in both build modes, and requires the answers to
  its `draws` commands, with `midnight: drive: ` removed, to be exactly
  that file. `UPDATE_EXPECT=1` rewrites `.draws` files from its release
  run and no other. A `NAME.frames` file holds the other answers.
  `thread_programs` requires the same `draws` answers for every setting.
- The decode table of light: the unit tests of `src/srgb.rs`
  (`the_table_is_the_formula`, `a_table_out_of_order_is_refused`,
  `the_header_holds_every_entry`) hold `docs/srgb.md`'s bits to the
  formula computed at 64 bits, each the nearest float, increasing, and
  the header the driver writes to every entry.
- `blend_over_is_no_clause` requires the C of `tests/run/blend_over.12am`
  to be that of the same program with its `blend: Blend::Over` clauses
  removed. `only_gradients_and_light_build_with_their_headers` builds
  `tests/run/taper_frames.12am`, `gradient_frames.12am` and
  `light_view.12am` with a C compiler of its own that records what each
  compile is given: the first with neither `-DMN_GRADIENTS` nor
  `-DMN_LIGHT` and neither header, the second with `-DMN_GRADIENTS` and
  `midnight_strict.h`, the third with `-DMN_LIGHT`, `midnight_strict.h`
  and `midnight_srgb.h`; the strict header must hold exactly the text of
  `s32_div` and `s32_sqrt` that `midnight emit-wgsl` prints for
  `tests/run/strict_div_sqrt.12am`, and the light header the table of
  `docs/srgb.md`.
- Text: `font_file_is_the_font` requires `runtime/font.txt` to have the
  form, the 191 glyphs and the header the reference's "Text" and spec 0011
  give it, and the table the driver writes from it to hold the same bits.
- Images and PNGs: `tests/png/` holds the 176 files of PngSuite with
  `PngSuite.LICENSE` and `expected.txt`; `png_suite_is_read` requires
  `midnight assets --format json` of a program declaring every valid file
  to give those sizes and CRCs, and `check` of each corrupt file to give
  its exact error. `images_are_the_files` requires the bytes of
  `midnight_images.bin` the driver writes to match the texels `midnight
  assets` reports, in order.
- Every program runs with `MIDNIGHT_DRIVE` set to its `NAME.drive` file,
  `capture` lines blanked, or to an empty file, and a program with a
  window with `MIDNIGHT_WINDOW=headless`; the display variables name
  nothing that can be connected to and `XDG_RUNTIME_DIR` is an empty
  directory (`no_display`). A new test that runs a window program outside
  window mode does the same. A driven program runs no tick its commands
  did not let run, so a program that ticks before `Window.open` or after
  its window closes has `tick` lines for those ticks too.
- A run's answers are split by their first line: those of `draws`
  (`NAME.draws`), of `query` and `resource` (`NAME.queries`), and the
  others (`NAME.frames`). `queries_match_expected` runs every program of
  `tests/run` and `examples` with a `NAME.queries` file as
  `draws_match_expected` does, and `UPDATE_EXPECT=1` rewrites them from
  the release run; `thread_programs` requires the same answers for every
  setting, and `gpu_programs` holds them to the program's tolerance.
  `query_errors` has every error of `query` and `resource`, and
  `a_program_without_a_window_is_driven` a windowless program driven.

## JSON

- `tests/json_lines/mod.rs` reads JSON lines strictly (Midnight's own
  escapes, no spaces, no member twice) and writes a program's JSON
  lines back as their text, `query` and `resource` values as their
  leaves. Its unit tests rebuild the text from the JSON and back for
  ellipses, tapered lines, every gradient direction and `blend:` states
  (`draws_ellipses_and_tapered_lines_in_runtime_text`,
  `draws_gradients_in_runtime_text`, `draws_light_states_in_runtime_text`)
  and the leaves of a `Gradient` value
  (`gradient_leaves_match_between_text_and_json`).
- `run_both_forms` runs a program as it is and with
  `MIDNIGHT_FORMAT=json` and requires the same status and standard
  output, and the JSON lines, as text, to be its standard error. It
  runs every program of `tests/run`, `examples` and `tests/panic`
  (`programs_in_json`), every case of `drive` (so `drive_errors`,
  `drive_answers` and `query_errors`), the `.split` programs, and in
  GPU mode the `.stats` and `.frames` programs.
- `fail_programs_in_json` and `plan_and_loops_in_json` hold
  `check`, `plan` and `loops --format json` to every `.err`, `.plan`
  and `.loops` file.
- `tests/json/NAME.12am` with `NAME.json`: exactly what `check`,
  `plan`, `loops` or `assets --format json` prints, as its first line `# json:
  COMMAND` says, or, for `# json: run`, the standard error of a
  headless run with `NAME.drive` and `MIDNIGHT_FORMAT=json`; the first
  line's version is written `VERSION`. `UPDATE_EXPECT=1` rewrites them.
- `tests/runtime/lines.c` is the runtime with a main of its own:
  `float32_text_round_trips` checks the `Float32` rule on a sample, or
  on every finite pattern with `MIDNIGHT_TEST_FLOAT32=1`, and
  `lines_no_program_writes_on_demand` the GPU error, window error,
  out-of-memory and buffers lines in both forms, with
  `tests/runtime/pool_line.c` for the pool's own.
- `compiler_messages_in_json`, `format_takes_one_word_on_five_commands`,
  `the_format_variable_takes_one_word` and `run_passes_the_format`
  cover the compiler's messages and the two switches.
- `tidy_fixes_every_rule_and_is_idempotent`, `tidy_token_gluing_boundaries`,
  `tidy_safety_skips_and_check_pipeline`,
  `tidy_multifile_require_symlinks_and_mtime` and
  `tidy_json_contract_and_errors` cover `midnight tidy`, `--check` and
  `--format json`.

## Several threads

- `thread_programs` runs every program of `tests/run`, `tests/panic` and
  `examples` for which `midnight loops` prints a `gpu` or a `cores` line,
  in release and debug, with `MIDNIGHT_THREADS` set to `1`, `4`,
  `3,small`, `7,small,reverse`, `64,small,jitter` and `2,small,awake`.
  Each run must give `NAME.out`, or stop with `NAME.err` having printed
  what the first setting printed. With `small` every piece is one row,
  so the small programs of the suite are split.
- `splits_match_expected` runs every program of `tests/run` that has a
  `NAME.split` file with `MIDNIGHT_THREADS=4,small,info` and requires
  exactly those lines after `midnight: threads: `, one for each loop the
  first time it is split: a loop that is meant to run in pieces and does
  not fails here. `UPDATE_EXPECT=1` rewrites the files.
- A new test program for split loops puts its rows in several tables,
  with enough work to be split at `MIDNIGHT_THREADS=4` where pieces of
  several rows matter, and shows the order of what it queues or emits in
  its output. Its `.out` is what it prints on one thread.
- `pieces_and_threads_follow_the_work` holds the two loops of
  `tests/run/cores_emit.12am` to the pieces and threads their weight and
  rows give: change it together with a weight or with one of the
  numbers in "What several cores cost".
- `only_programs_that_split_read_the_threads_variable` requires an
  unknown word of `MIDNIGHT_THREADS` to be reported by a program with a
  loop that can be split, and by no other.
- `pool_stress` builds `tests/pool/stress.c` with
  `runtime/midnight_pool.c` and runs each of its modes. Run it under
  load when the pool changes: its races need many threads to show.
- With `MIDNIGHT_TEST_TSAN=1`, `tsan_pool_stress` does the same with
  ThreadSanitizer, and `tsan_programs` builds every program
  `thread_programs` runs in release mode with `-fsanitize=thread` and
  runs it with `4,small` and `7,small,reverse`; any report fails. Without
  the variable they do nothing. `checks.tsan` runs both in the build
  sandbox.

## GPU mode

With `MIDNIGHT_TEST_GPU=software` (llvmpipe) or
`MIDNIGHT_TEST_GPU=hardware` (the machine's GPU), the tests
`gpu_programs`, `gpu_stats_match_plan`, `gpu_stats_match_expected`,
`gpu_driver_finds_its_parts`, `gpu_strict_div_sqrt`, `gpu_strict_trig`,
`window_frames`, `window_drawn`, `text_stats`, `image_stats`, `light_stats`,
`window_records_cap_keeps_oriented_quads`,
`window_records_cap_keeps_continuations`, `window_records_cap_keeps_light`,
`the_limit_of_texels`, `session_capture` and
`window_headless_capture_without_sdl` also run, on release and debug builds.
Without it they do nothing. `checks.gpu` is the software mode in the build
sandbox; `apps.gpu-test` is the hardware mode, on the device the Vulkan
loader finds, which a `VK_DRIVER_FILES` the caller sets chooses, with
`VK_LOADER_DRIVERS_DISABLE='*lvp*'` so that the loader skips `llvmpipe`.

- `gpu_programs` runs every program of `tests/run`, `tests/panic` and
  `examples` that declares a GPU system on the device, as it is, again
  with `MIDNIGHT_GPU=rows`, which makes every row travel alone, and again
  with `MIDNIGHT_THREADS=4,small`.
  Output must match `NAME.out`: exactly, or, when the program has a
  `# tolerance: T` line, each `Float` within `T * max(1, |expected|)` and
  everything else, whole numbers included, exactly. A program whose GPU
  systems are all strict may not have the line. A panic program must
  stop with status 1 and exactly `NAME.err`. A run that finds no device,
  or runs a GPU block on the CPU, fails. A program with a strict GPU
  system must say the device passed the strict check, and runs with
  `MIDNIGHT_GPU=strict-cpu` too, with and without the threads, which must
  give the same output.
  The `draws` answers of a program with a `NAME.draws` file must be
  those: exactly, or, with the line, each number of a shape within the
  bound. A program with a line `# on the CPU: REASON` runs its blocks
  that say so on the CPU for exactly that reason and no other
  (`draw_unfit`, whose block needs more bindings than any device has);
  `window_drawn` and `window_shown` hold it to the line too.
- `gpu_stats_match_plan` runs `tests/run/gpu_transfers.12am` with
  `MIDNIGHT_GPU=stats` and requires every tick but the first and the last
  to make the uploads and downloads `midnight plan` lists, and no row
  up or down: its plan has no `rows` line. The last line also counts what
  the code after the loop transfers. It runs again with
  `MIDNIGHT_THREADS=4,small`.
- `gpu_stats_match_expected` runs every program of `tests/run` and
  `examples` that has a `NAME.stats` file with `MIDNIGHT_GPU=stats` and
  requires exactly those lines, also with `MIDNIGHT_THREADS=4,small`; with
  a `NAME.rows.stats` file, also with `stats,rows`. The counts are the
  same on every device and for every number of threads. Its programs use
  tables of 200,000 rows of 8 bytes where rows are to travel alone:
  smaller arrays always move whole.
- `gpu_driver_finds_its_parts` builds a stand-in Vulkan driver that opens
  another library by name, and requires that library to be found through
  the driver's runpath. A debug build has a `dlopen` of its own in
  `midnight_gpu.c` for this: AddressSanitizer's would make the dynamic
  loader search the executable's runpath, and a driver such as NVIDIA's
  would not start.
- `gpu_strict_div_sqrt` runs the strict `/` and `sqrt` of shaders on the
  device through `tests/device/strict_div_sqrt.c`, and requires the bits
  of the CPU's `/` and `sqrtf` with subnormals flushed: `sqrt` of every
  bit pattern and `/` of 2^28 pairs on hardware, 2^24 of each on
  llvmpipe.
- `gpu_strict_trig` extracts the pure-`u32` `g32_*` trig helpers emitted
  for `sin`, `cos`, `tan` and `atan2` by `midnight emit-wgsl` and runs them
  on the device against the CPU through `tests/device/strict_trig.c`: on
  hardware (`MIDNIGHT_TEST_GPU=hardware`), all 2^32 `Float32` bit patterns
  for `sin`, `cos` and `tan` plus all 49 specials, extremes, subnormals and
  2^24 pairs for `atan2`; on `llvmpipe` (`MIDNIGHT_TEST_GPU=software`), a
  stride-256 sweep (2^24 inputs) plus special and cancellation vectors for
  `sin`, `cos` and `tan`, and all 49 specials plus 2^20 pairs for `atan2`.
  It requires 0 bit differences between GPU and CPU and error at most 0.53
  ULP against the 64-bit reference.
- `window_frames` runs every program of `tests/run` that has a
  `NAME.frames` file headless with all its commands, `capture` included,
  in a directory of its own, and requires `NAME.out`, exactly the answers
  in `NAME.frames`, and each captured file to be a PNG of the size and
  pixels (by CRC-32) its answer gives. The answers are the same on every
  device. `frames_are_the_colors_painted`, which needs no device, holds
  the CRCs in those files to the colors the programs paint: change it
  with them. For `tests/run/taper_frames.12am` (opaque tapered lines and
  ellipses) and `tests/run/gradient_frames.12am` (opaque gradients on
  every shape) it holds them to the reference renderer's pictures of
  their `draws` answers.
- `window_drawn` runs every program of `tests/run` and `examples` whose
  commands have a `draws` on the line before a `capture`, headless, in
  both build modes, as given and again after a `scale` of 1.25, 1.5 and
  2, and requires each such capture to agree with what
  `tests/render/mod.rs`, the reference renderer, makes of that `draws`
  answer: every byte equal, but for a pixel under translucent draws,
  which may differ by one for each of them (two under `Filter::Pixel` and
  `Filter::Smooth`), and one more for each light draw of a layer that
  covers it, counted at the end of the layer. The renderer states
  "Which pixels a shape covers", "Color" (gradients and the dither
  included), "Light", "Which pixels text covers" and
  "Which pixels an image covers" apart from the shaders (including quarter
  turns, rotated `Draw.rect`, `Draw.ellipse` and `Draw.image`, and tapered
  lines), reads the glyphs from `runtime/font.txt`, the decode table from
  `docs/srgb.md` and declared images from the PNGs `midnight assets
  --write` writes (via `check_drawn`), computes a light draw's smoothed
  coverage by the strict steps, sums light in 64 bits and rounds each
  pixel's sum to 32 bits at the layer's end, and has unit tests of its own
  (covering all 8 D4 orientations, the scale-1.5 zero-angle identity,
  non-finite and huge angles, rotated rect/image equality, ellipses and
  tapered lines by hand, their smoothed coverage within a pixel of the
  shape, `a_tapered_line_has_no_seam` on `tests/run/taper_seam.draws`,
  the box and paint of each gradient by hand, equal and clear stops, the
  Bayer matrix, the decode table and the encode rule, the light of a draw,
  light at the end of its layer, strict light coverage against the
  smoothed coverage, and the reading of every new form).
  `rotate_rect_only`, `rotate_rect_text`, `rotate_image_only` and
  `rotate_all` cover all four `(MN_TEXT, MN_IMAGES)` bind-group
  permutations in `window_drawn` and `window_shown`; `gradient_text`,
  `gradient_image`, `gradient_all`, `light_view` (light without
  gradients), `light_text`, `light_image`, `light_all`,
  `light_gradient_text`, `light_gradient_image` and `light_gradient_all`,
  with `gradients` and `light`, cover each of them with `MN_GRADIENTS`,
  `MN_LIGHT` and both. `tests/run/light_rim.12am` draws a full-white
  light circle of radius 1,000 pixels at 2,048 by 2,048 under
  `Filter::Smooth`; its commands end with `scale 1`, so `window_shown`,
  whose output is smaller, leaves it out.
- `window_records_cap_keeps_oriented_quads` (`tests/run/oriented_quads.12am`,
  `-DMN_RECORDS_CAP=4`), `window_records_cap_keeps_continuations`
  (`gradients` and `gradient_records`, caps 4 and 5) and
  `window_records_cap_keeps_light` (`light`, cap 4) build a program so
  that `records_send` sends its records a few at a time, and hold its
  captures to the reference renderer at scales 1 and 1.5 in both build
  modes: no quadrilateral loses a pixel, no chunk ends between a draw and
  its continuation, and the light pass reopens as it was.
- `light_stats` runs `tests/run/light_stats.12am`, whose light systems
  each have a layer of their own, with its captures and
  `MIDNIGHT_GPU=stats`, in both build modes, and requires the `stats`
  lines of the same program with its `blend:` clauses removed; and runs
  `tests/run/light_split.12am`, whose light system lies between two
  systems of one view state, and requires the lines of
  `light_split.captured.stats` (a file only this test reads; the `.stats`
  harness blanks captures), two uploads a rendered tick more than without
  its `blend:`, and every other count equal.
- `text_stats` runs `tests/run/text_stats.12am`, which draws shapes and
  text and captures a frame each tick, on the device with
  `MIDNIGHT_GPU=stats`, in both build modes, and requires the `stats`
  lines of `tests/run/text_stats_shapes.12am`, the same program with no
  `Draw.text`, run the same way: a span of shapes and text counts the
  uploads it counts without its text.
- `image_stats` runs `tests/run/image_stats.12am`, which draws shapes, text
  and images and captures a frame each tick, on the device with
  `MIDNIGHT_GPU=stats`, in both build modes, and requires the `stats` lines
  of `tests/run/image_stats_shapes.12am`, the same program with every
  `Draw.image` removed.
- `the_limit_of_texels` generates a program declaring two 4,096 by 4,096
  pictures (33,554,432 texels, not kept in git), checks that it builds,
  lists its total and draws its last texel on the device, and requires one
  1 by 1 picture more to fail with the texel-limit compile error.
- `window_headless_capture_without_sdl` builds a windowed program with
  `MIDNIGHT_GPU_FLAGS` set and `MIDNIGHT_WINDOW_FLAGS` unset, checks the
  `no_flags` warning, verifies that headless `capture` agrees with the
  reference renderer without linking SDL 3, and checks that opening a shown
  window fails with `"the program was built without the window flags"`.
- The first three and `window_frames` print the device they ran on. In
  GPU mode `UPDATE_EXPECT=1` rewrites `.stats` and `.frames` files and no
  others.
- The dev shell sets `MIDNIGHT_TEST_SOFTWARE_ICD`, the Vulkan driver file
  the software mode passes to programs as `VK_DRIVER_FILES`.

## Window mode

With `MIDNIGHT_TEST_WINDOW=1`, inside `tests/window/compositor.sh` (the
tests fail outside it), `window_shown`, `window_shown_takes_no_resize`,
`window_keeps_time`, `window_decoupled_run`, `window_closes`, `window_resized`,
`window_input`, `input_client_refuses_a_desktop` and
`input_client_takes_its_commands` run, one at a time, in release and debug builds where they build a
program, on the device `MIDNIGHT_TEST_GPU` names or the hardware one.
`tests/window/test.sh` runs the smoke program and then these;
`checks.window` runs it in the build sandbox (sway with pixman,
llvmpipe) and `apps.window-test` on this machine's GPU. The compositor
floats every window at the top left at the size it asks for, and sends
one titled `midnight hidden` to a workspace that is not shown. The tests
act on windows only through `swaymsg` and take pictures with `grim`;
only `tests/window/input.c` types or clicks, as below.

- `tests/window/input.c` is a Wayland client that gives the compositor a
  virtual keyboard and pointer and carries out key, button and wheel
  commands from its standard input. It connects only to the socket whose
  absolute path is its one argument, reads no display variable, and
  stops with status 1, having sent nothing, unless every output of the
  compositor is named `HEADLESS-` and a number. The flake builds it, and
  the dev shell, `checks.window` and `apps.window-test` name it in
  `MIDNIGHT_TEST_INPUT_CLIENT`. While it is connected every window in
  the compositor gets the focus and the pointer, so it runs only for the
  two tests that need it and is stopped after each.
- `window_shown` runs the `.frames` programs whose commands have no
  `resize` or `scale` with a window, the commands from a named pipe: the
  answers and output must be the headless ones, `info` must name
  `wayland`, and a picture of the compositor must hold the last capture's
  pixels. It runs the programs of `window_drawn` with no `resize` or
  `scale` too, each capture held to the reference renderer.
- `window_keeps_time`: 120 ticks in 1.9 to 2.3 seconds with the output at
  60 Hz, at 144 Hz, and with the window on a workspace that is not shown —
  both for manual `World.tick` loops (including a second program drawing ten
  thousand shapes a tick) and for decoupled `World.run` with `Time.alpha`.
  A run whose only miss is taking longer than 2.3 seconds, as it may
  while every check of `nix flake check` runs at once, runs once more
  after all the others and must keep time then.
- `window_decoupled_run`: runs a `World.run` program with `Time.dt = 1.0 / 30`
  on a shown output and on a hidden workspace, verifying that simulation
  ticks keep their fixed 30 Hz rate while visible rendering runs decoupled
  at display refresh rate and exits cleanly on close.
- `window_closes` and `window_resized`: a close and a resize by the
  compositor reach the program as the events.
- `window_input` runs `tests/run/input_events.12am` with a window, not
  driven, at a scale of 1.5, 20 times in each build mode. Once `info`
  says the window has the focus and the pointer, it sends the input of
  the program's `.drive` file one group (up to a `tick`) at a time, each
  once the program has printed what the group before gave: keys and
  buttons through `input.c`, `mouse move` through sway's cursor
  commands, `blur` and `focus` as moves to an empty workspace and back,
  `mouse leave` not at all. The output must be that of the headless run
  of the `.drive` file. The table from `Key` names to evdev codes is in
  the suite, beside the test.
- `input_client_refuses_a_desktop` starts a second sway with the Wayland
  backend inside the compositor, whose output is `WL-1`: `input.c`
  pointed at it must stop with status 1 and its line, and that sway must
  list no virtual device.
- `input_client_takes_its_commands`: `input.c` carries out a command for
  every `Key` and `MouseButton` and turns of the wheel, and stops with
  status 1 at a command it does not know or a number out of range.
- `input_client_needs_an_absolute_socket` runs whenever
  `MIDNIGHT_TEST_INPUT_CLIENT` is set, outside window mode too: with no
  argument, two, a relative path, or a path with no socket, `input.c` must
  stop with status 1 and say why.
- A program that reads the keyboard or the mouse takes its input from its
  `.drive` file in every mode but `window_input`; `drive_errors` holds
  every command error, in the order they are reported.

## Sessions

- `tests/session/NAME.12am` with `NAME.drive`, `NAME.out` and
  `NAME.session`: `session_programs` runs each with `MIDNIGHT_DRIVE=-`
  and the `.drive` file as standard input, in both build modes and both
  forms; standard output must be `NAME.out` and standard error
  `NAME.session` followed by `status N`. Each program begins with an
  `# expect:` comment. `UPDATE_EXPECT=1` rewrites both from the release
  run. A program with refusals ends by its last statement, so that its
  debug build checks its buffers.
- `session_refuses_every_drive_error` sends every case of
  `DRIVE_ERRORS` in a session and requires the refusal, and the output
  and answers of a file without the wrong command; `session_live` holds
  the `ready` lines' counts of bytes to the output; `session_end_of_input`
  the end of input; `session_capture` (GPU mode) a session's captures
  to a file's.
- `session_commands` covers `midnight session` and `midnight drive`,
  each message and the holder, with an `XDG_RUNTIME_DIR` of its own
  (`SessionPlace`, which stops what it started) and the display
  variables of `no_display`. `MIDNIGHT_SESSION_IDLE_SECONDS` and
  `MIDNIGHT_SESSION_START_SECONDS`, which only the holder reads, shorten
  its waits for tests.
- `skill_is_short_and_works` holds `skills/midnight/SKILL.md` to its
  form, and runs every line of its `sh` blocks, which must exit 0, on a
  device (GPU mode, or `llvmpipe` where the dev shell names it).
- Sessions run every program headless; nothing a session test starts
  outlives the test.

## Evals

- There are no tasks under `evals/tasks/` now; "Adding a task" in
  `evals/README.md` says what one is, and `self-test NAME` checks its
  programs. The harness's tests are `tests/harness.rs` and
  `tests/harness/`, their recorded inputs `evals/test/`; `cargo test`
  runs them, and `checks.evals` runs them in the build sandbox with the
  packaged compiler and `midnight-eval`. The package's own check leaves
  them out. The harness reads gradients, ellipses, `end_width:` and
  `blend:` states in `draws` answers and compares them
  (`light_states_are_read_and_compared` among its tests).

## Coverage and updating expectations

- `tests/COVERAGE.md` maps the reference to the tests. Every construct,
  diagnostic and run-time error has a test; keep it that way when the
  language changes.
- `UPDATE_EXPECT=1 nix develop -c cargo test` rewrites expected files from
  actual output. Read the diff before committing: an expected file is a
  claim about the language, not a snapshot.
