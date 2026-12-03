# 0004 — Strict GPU systems: the same `Float` bits on every device and on the CPU

- **Status:** implemented
- **Depends on:** 0003
- **Tested on:** x86_64-linux, 2026-11-25

## Goal

A GPU system's `Float` results agree closely between devices, but not to
the last bit ("Determinism" in the reference lists how they may differ).
A simulation that must replay identically on another machine, or whose GPU
run must match its CPU run, cannot use one. After this spec it can say so:

```ruby
strict gpu system gravity
  each Body do |a|
    ax = 0.0
    ay = 0.0
    each Body do |b|
      dx = b.x - a.x
      dy = b.y - a.y
      d2 = dx * dx + dy * dy + SOFTENING
      pull = b.mass / (d2 * Math.sqrt(d2))
      ax += dx * pull
      ay += dy * pull
    end
    a.vx += ax * Time.dt
    a.vy += ay * Time.dt
    a.x += a.vx * Time.dt
    a.y += a.vy * Time.dt
  end
end
```

A strict GPU system gives the same bits on every device it runs on and on
the CPU. It costs more on the GPU; the default stays as it is.

Measurements on three drivers (a discrete GPU, Mesa's RADV on an integrated GPU, and llvmpipe), summarized under "Measured in planning", showed that
this can be done with ordinary shader code.

## Scope

- `strict gpu system`: the declaration, its meaning in the reference, and
  what it may not contain.
- The meaning: `+`, `-` and `*` each rounded on their own, never fused or
  rearranged; `/` and `Math.sqrt` correctly rounded; subnormal numbers
  treated as zero, the same way on every target; comparisons and
  conversions defined to the bit.
- In the shader: an integer barrier on every operand of `+`, `-` and `*`,
  and every other `Float` operation as integer code on the bits.
- On the CPU: the same helpers, and flush-to-zero set while a strict block
  runs.
- A check at start-up that runs strict code on the device and the CPU and
  compares them; a device that fails runs strict blocks on the CPU.
- Tests that hold every strict program to its exact output on every
  device, and a test of `/` and `sqrt` on the device over a large input set
  (every input, for `sqrt`).
- A strict gravity benchmark beside the default one.
- The reference becomes Midnight 0.4 and the compiler 0.4.0.

## Non-goals

- `Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2`, `Math.exp`,
  `Math.log` and `**` with a `Float` result in a strict system. They are a
  compile error there until a later spec gives Midnight its own
  implementations.
- Any change to ordinary code or to GPU systems that are not strict: same
  generated C, same shaders, same results, subnormals kept on the CPU.
- `strict` for ordinary systems, and the same 64-bit results on every
  platform for ordinary code (libm differs between platforms).
- A program-wide or build-flag form of `strict`.
- Integer or fixed-point arithmetic as a route to agreement.
- Verifying Metal, Intel GPUs or other NVIDIA and AMD generations. The
  start-up check covers them at run time; the acceptance criteria cover the
  three devices this machine reaches.
- AArch64. The flush-to-zero code is written for it and untested.

## Design

### The language

**Declaration.** `strict` goes before `gpu system`:

```
system = [ "strict" ] [ "gpu" ] "system" IDENT NL block "end"
```

`strict system name` without `gpu` is a compile error:

```
error: `strict` applies to a `gpu system`
```

with the hint ``write `strict gpu system name` `` in the label. Everything
a GPU system may and may not contain still holds.

**Meaning.** In a strict GPU system, and in a function while one calls it,
`Float` is the 32-bit `Float` of "Arithmetic at 32 bits" with these rules,
which hold on every device and on the CPU:

- **Subnormals count as zero.** An operand of `+`, `-`, `*`, `/`, `%`,
  `Math.sqrt`, a comparison or a conversion whose magnitude is below
  2 ** -126 (about 1.18e-38) is zero with its sign. A result of `+`, `-`,
  `*`, `/` or `Math.sqrt` is rounded to 24 bits first; if it is then below
  2 ** -126 in magnitude, it is zero with its sign. A product whose exact
  value lies just below 2 ** -126 and rounds to it is 2 ** -126. (Only a
  product can do that: a sum below 2 ** -126 is exact, and a quotient or a
  root of normal numbers never lies that close below a power of two.) A
  value that is only copied, stored, passed or returned keeps
  its bits, and so does `-x` and `x.abs`, which change only the sign.
- **`+`, `-` and `*`** are each rounded to nearest, ties to even, on their
  own. They are never combined into one operation with a single rounding,
  and never rearranged: `a * b + b * c` is two products and a sum.
- **`/` and `Math.sqrt`** are correctly rounded, for every operand.
- **`%`** is the formula of "Arithmetic at 32 bits", every step under these
  rules.
- **`x.round(digits)`** is computed as at 32 bits today, every step under
  these rules.
- **Comparisons** are IEEE: with a NaN, `==`, `<`, `<=`, `>` and `>=` are
  false and `!=` is true. `-0.0 == 0.0`, and a subnormal equals zero.
  `min`, `max` and `clamp` follow from them.
- **`n.to_f`** is correctly rounded, ties to even.
- **`to_i`, `floor`, `ceil`, `round`** are as at 32 bits today, with a
  subnormal operand counting as zero.
- **`x ** 2.0`** is `x * x`. Every other `**` with a `Float` result is a
  compile error, as are `Math.sin`, `Math.cos`, `Math.tan`, `Math.atan2`,
  `Math.exp` and `Math.log`:

  ```
  error: `Math.sin` cannot be used in a strict GPU system
  ```

  with the hint `its result differs between devices`. In a
  function, the diagnostic carries the usual note naming the GPU system and
  the call that reaches it.
- **NaN.** Which NaN a result is cannot be seen, as today.

A function called from a strict system and from one that is not means the
strict thing in the first and the ordinary thing in the second, as the
same `def` already computes at 64 bits in ordinary code and at 32 in a GPU
block.

**Determinism** gains a bullet: a strict GPU system gives the same results
on every device and on the CPU, in both build modes. The `Float` rules of
the bullets above it apply to GPU systems that are not strict. "Not in
0.3", now "Not in 0.4", drops "results that are the same to the last bit
on every GPU and on the CPU" and gains "`Math` functions and `**` in a
strict GPU system".

**Without a GPU.** A strict block that runs on the CPU follows the same
rules, subnormals included. Ordinary code and blocks that are not strict
keep subnormals.

**The start-up check.** "Without a GPU" also says: when a program with a
strict GPU system finds a device, it first runs a fixed piece of strict
code on that device and on the CPU. If they differ, every strict block
runs on the CPU, with the same results, and the other GPU systems still
use the device. `MIDNIGHT_GPU=info` prints the outcome.

**`midnight plan`** prints `strict` before a strict system's name where it
names GPU systems. Plans of programs without one do not change.

### The compiler

**Front end.** `SystemDecl` (`src/ast.rs`) gains `strict: bool`; the
parser accepts `strict gpu system`. The checker reports the errors above,
and `src/tir.rs` carries `strict` on the system. Both contract files change
together with their two sides.

**Lowering** (`src/emit/gpu/lower.rs`). A function is lowered once per mode
that calls it, so a function used by both kinds of system becomes two
functions in C and in WGSL. In strict mode:

- **`+`, `-`, `*` on `F32`** stay hardware operations, and each operand is
  wrapped in a new IR node, `Opaque(side, expr)`. WGSL prints it as
  `bitcast<f32>(bitcast<u32>(x) ^ mn_z[side])`, the left operand with word
  0 and the right with word 1. C prints `x`: clang with
  `-ffp-contract=off` neither fuses nor rearranges. Every operand is
  wrapped, literals and loads included. A product feeding a sum passes
  through the xor, so the driver cannot fuse it, and two loads of the same
  value become two values the driver cannot prove equal, so it cannot
  cancel `x - x` or fold `x * 0.0`.
- **Everything else on `F32`** becomes helpers in `helpers.rs`, integer
  code on the bits, printed into both C and WGSL: negation and `abs`
  (the sign bit), the six comparisons, `floor`, `ceil` and `trunc`
  (`to_i`, `round` and `%` already build on them), `to_f` where range
  analysis cannot show that the `Int` is within ±2 ** 24, `/` and `sqrt`.
  Each follows the subnormal rules above.
- **`/` and `sqrt` in WGSL** are integer code on the significands, after
  the special cases (zeros, subnormals as zero, infinities, NaN) and the
  exponent. The hardware result on the significands, as `f32`, is an
  estimate of the 25-bit quotient or root. A first correction comes from
  the exact 64-bit residual (16-bit limbs), converted to float; a second
  from the residual after it, which then fits an `i32`; a last step of one
  either way, and the remainder gives the sticky bit for rounding. There
  is no loop and no fallback. The result is exact whenever the
  estimate is within 2 ** -11 of the true value; WGSL bounds `/` on these
  operands to 2.5 units in the last place, about 2 ** -22, and `sqrt` is
  closer. A device further off is what the start-up check is for.
- **`/` and `sqrt` in C** are the hardware instructions, run with
  flush-to-zero set (see "The runtime"). They give the same bits as the
  helpers; the tests prove it.
- **No constant folding of `F32` arithmetic.** The operands are no longer
  constant expressions in WGSL, so nothing requires it, and Rust's `f32`
  does not flush.

**Shader.** A strict block's module binds one more read-only storage
buffer, `mn_z: array<u32, 2>`, which holds two zeros. It counts against the
device's storage-buffer limit; a block that no longer fits runs on the CPU
under the existing rule.

**C.** Each strict function begins with `#pragma STDC FENV_ACCESS ON`, so
clang does not fold a subnormal product of literals at compile time under
the default floating-point environment. A test with such a product holds
this in both build modes; if clang still folds, the C side wraps literal
operands instead.

### The runtime

**Flush-to-zero on the CPU.** `midnight_rt.h` gains `mn_strict_enter` and
`mn_strict_leave`, which save the floating-point control state, set
flush-to-zero and denormals-are-zero, and restore the saved state. On
x86-64 that is MXCSR bits 15 and 6, through `_mm_getcsr` and `_mm_setcsr`;
on AArch64, FPCR bit 24 (FZ). Generated C calls them around the CPU run of
each strict block. Both are compiler intrinsics, so `midnight_rt.c` stays
C11 with libc and libm.

**The zero buffer.** `midnight_gpu.c` creates `mn_z` once, 8 bytes of
zeros, and binds it to every strict block.

**The start-up check.** The compiler emits one more strict block into every
program with a strict GPU system: a fixed list of expressions over a fixed
table of inputs, chosen to fail where the barrier or the helpers do not
hold. It includes `a * b + c` at cancellation, `a * a + b * b`,
`a * b + b * c`, `x - x` and `x * 0.0` with infinities and NaN,
`x + 0.0` with -0, `/` and `sqrt` at hard cases and for divisors at or
above 2 ** 126, products in the subnormal boundary window, and comparisons
with NaN and subnormals. When the device is opened, the runtime runs it on
the device and on the CPU and compares the bits. A difference marks the
device as failing the check: every strict block runs on the CPU and
`MIDNIGHT_GPU=info` prints `strict blocks run on the CPU: <device> failed
the strict check`. `MIDNIGHT_GPU=strict-cpu` treats the device as failing,
for the tests.

### Measured in planning

16,673 rows per operation, three devices:

- `+`, `-` and `*` alone agree bit for bit on all three GPUs, and with the
  CPU once it flushes subnormals.
- All three GPUs rewrite arithmetic: the discrete GPU and RADV fuse multiply-add
  (choosing different products in `a * a + b * b`), and all three factor
  `a * b + b * c`. An xor with a zero read from a storage buffer at run
  time stopped both on every driver. A zero from a uniform also worked, but
  lavapipe can inline uniforms (Mesa MR 17722); a storage buffer is out of
  reach of that.
- `/` and `sqrt` are up to 2 ULP off on the discrete GPU and RADV, which disagree
  with each other on 15 to 25 % of rows, and both give 0 for divisors at or
  above 2 ** 126. A correction from the hardware result with exact Dekker
  residuals matched the CPU on every row it handled; the integer residual
  above is the same idea without depending on float rounding.
- `Math` functions agree nowhere.

The subnormal boundary: 64 products of two normal numbers whose exact
value lies in [2 ** -126 (1 - 2 ** -25), 2 ** -126), which rounds to
2 ** -126 at 24 bits. The discrete GPU, llvmpipe, RADV and the CPU with
FTZ and DAZ set all give 2 ** -126 with the sign on every row: they flush
after rounding, the rule the language adopts. A product with a subnormal
operand is zero on all four. Intel CPUs were not tried.

On Metal, `wgpu-hal` 27 compiles shaders with `MTLCompileOptions` whose
math mode it never sets, so Metal's default applies, historically fast
math. Not tried; the start-up check decides there.

The cost, slice 1: hand-written
WGSL of `bench/gpu_gravity.12am`'s block in the layout Midnight emits, ms
per tick, fastest of up to 60:

| Device, bodies     | Default | Barriers only | Strict | × default |
| ------------------ | ------- | ------------- | ------ | --------- |
| Discrete GPU, 16,384   | 1.068   | 1.320         | 6.849  | 6.4       |
| Discrete GPU, 4,096    | 0.285   | 0.351         | 1.721  | 6.0       |
| RADV iGPU, 4,096   | 0.869   | 1.963         | 14.470 | 16.7      |
| llvmpipe, 4,096    | 0.421   | 0.689         | 7.375  | 17.5      |

Strict gravity matched the CPU with FTZ and DAZ bit for bit after two
ticks on all three devices, and the strict `/` and `sqrt` matched `divss`
and `sqrtss` on 2 ** 20 rows of edges and random bit patterns on all
three, also with the estimate spoiled by a factor of 1.0005. `/` and
`sqrt` are the cost, about half each; the barriers alone cost 1.24 × on
the discrete GPU. Strict gravity on the discrete GPU is still about 50 times the speed of
the CPU path (355 ms per tick).

### Tests

- `tests/run/strict_*.12am` with `.out` from the CPU path, covering the
  start-up check's list and more: fused and factored shapes, cancellation,
  `x - x` and `x * 0.0` with infinities and NaN, -0, `/` and `sqrt` over
  the whole range, subnormal operands, results and the boundary window,
  comparisons, `min`, `max`, `clamp`, `to_f` of large `Int`s, `%`,
  `round(digits)`, a function called from a strict and a non-strict
  system, and `rand` in a strict system.
- `gpu_programs` holds every program whose GPU systems are all strict to
  its `.out` exactly. Such a program may not have a `# tolerance:` line;
  the test fails if it does.
- A new GPU-mode test, `gpu_strict_div_sqrt`, runs the WGSL of the strict
  `/` and `sqrt` on the device: `sqrt` for every one of the 2 ** 32 bit
  patterns, `/` for 2 ** 28 pairs (random bits, edge values, and quotients
  next to a midpoint). Every result must equal the CPU's `/` and `sqrtf`
  under FTZ and DAZ. Those sizes are
  for `MIDNIGHT_TEST_GPU=hardware`. With `software` (llvmpipe, and so
  `nix flake check`) it takes 2 ** 24 inputs of each, the edge values and
  midpoint cases included.
- `tests/fail`: `strict system`, each `Math` function and `**` in a strict
  system, and one reached through a function.
- `tests/plan`: one program with a strict and a non-strict GPU system.
- A run test with `MIDNIGHT_GPU=strict-cpu` that prints the same `.out`.
- `MIDNIGHT_TEST_GPU=hardware` keeps a `VK_DRIVER_FILES` the caller sets,
  so the suite can run on RADV here.
- `tests/COVERAGE.md` gains the new construct, diagnostics and rules.
- `bench/gpu_gravity_strict.12am`: `gpu_gravity` with `strict`.
  `bench-gpu.sh` runs it on the GPU and the CPU beside the default and
  prints both checksums.

### Slices

1. **Probe the cost.** Hand-written WGSL of strict gravity (barriers,
   integer `/` and `sqrt`, both forms) on the discrete GPU and llvmpipe, timed
   beside the default. If strict gravity is more than ten times the
   default on the discrete GPU, stop and report before going on.
2. Front end: `strict`, diagnostics, `tir`, `plan`.
3. Lowering per mode, `Opaque`, the bit helpers, no folding; C pragma and
   `mn_strict_enter`/`leave`. Strict run tests pass on the CPU path.
4. WGSL `/` and `sqrt`, `mn_z`; `gpu_programs` exact on the three devices;
   `gpu_strict_div_sqrt`.
5. The start-up check and `strict-cpu`.
6. Benchmark, reference 0.4, README, COVERAGE, Outcome.

## Acceptance criteria

All run on x86_64-linux. "The three devices" are the discrete GPU, llvmpipe
and RADV on an integrated GPU (`VK_DRIVER_FILES` set to Mesa's
`radeon_icd.x86_64.json` from the dev shell).

1. `nix flake check` passes, and `nix run .#gpu-test` passes on the
   hardware device.
2. For every program of `tests/` and `examples/` that existed in 0.3.1,
   `midnight emit-c` and the generated shaders are byte for byte what 0.3.1
   gives, and every `.out`, `.err` and `.plan` file is unchanged.
3. Every strict program of `tests/run`, `tests/panic` and `examples` prints
   exactly its expected output on each of the three devices, in release and
   debug, as it is and with `MIDNIGHT_GPU=rows`, and with
   `MIDNIGHT_GPU=off`.
4. `gpu_strict_div_sqrt` passes at full size on the discrete GPU and on RADV,
   and at its software size on llvmpipe.
5. The start-up check passes on each of the three devices (`info` shows no
   strict block on the CPU). With `MIDNIGHT_GPU=strict-cpu`, every strict
   program prints the same output and `info` names the reason.
6. A strict program that multiplies two literals whose product is
   subnormal prints `0.0` (with its sign) in release and debug builds.
7. `bench/gpu_gravity_strict.12am` prints the same checksum on the discrete GPU,
   llvmpipe, RADV and the CPU. The Outcome records its time per tick on
   the discrete GPU and on the CPU beside `gpu_gravity`'s, fastest of 5 on a quiet
   machine.
8. `nix run .#bench-gpu` and `nix run .#bench` show no row of 0.3.1's
   output more than 10 % slower.
9. Every diagnostic listed under "The language" has a `tests/fail`
   program, and `tests/COVERAGE.md` maps the new rules to tests.
10. `ldd` on the release build of `examples/hello.12am` lists what it
    lists on 0.3.1.
11. The reference says 0.4 and `midnight --version` 0.4.0, and every
    command in the README works as written.

## Decisions

- **Per system, as a keyword.** The source says which systems are strict,
  next to `gpu`, and a program can keep a fast default for systems whose
  results only need to agree closely.
- **The CPU path of a strict block flushes subnormals; ordinary code does
  not.** Agreement needs the flush; nothing else should change.
- **Every device is checked at start-up.** The barrier rests on driver
  behavior that no specification promises. Running strict blocks on the
  CPU after a failed check keeps the guarantee, as a GPU system without a
  device already does.
- **`/` and `sqrt` as exact integer code** in the shader: the device's
  division only has to be within 2 ** -11, far looser than any bound WGSL
  allows, which matters on Metal, where it may be worse than the 2 ULP
  seen here.
- **`%` stays the same formula**, now exact because its steps are.
- **Flush after rounding**, because all four targets measured do it.
- **`Math` functions and `**` are compile errors** in a strict system
  until a later spec writes them as helpers, which print to C and WGSL
  alike.

## Outcome

Implemented as specified, with the differences listed under "Differences
from the design". All eleven criteria pass on x86_64-linux: a discrete GPU beside a sixteen-core CPU, RADV on an integrated GPU and
`llvmpipe` from Mesa 26.1.8, `wgpu-native` 27.0.4.0, clang 21.1.8.

### Acceptance criteria

| #  | Result |
| -- | ------ |
| 1  | `nix flake check` passes; `checks.gpu` runs the five GPU tests on `llvmpipe` in the sandbox, `gpu_strict_div_sqrt` at its software size. `nix run .#gpu-test` passes them on the discrete GPU. |
| 2  | Against `cbbf36c` (0.3.1), `midnight emit-c` (release and debug) and `midnight emit-wgsl` print the same bytes for all 381 programs of `tests/run`, `tests/panic`, `tests/plan`, `examples` and `bench` that 0.3.1 has, and none of their `.out`, `.err`, `.plan` or `.stats` files differs. |
| 3  | `gpu_programs` passes on the discrete GPU, on RADV (`VK_DRIVER_FILES` set to `radeon_icd.x86_64.json`) and on `llvmpipe`: every strict program exact, release and debug, as it is, with `rows` and with `strict-cpu`. The suite without a device runs them with `MIDNIGHT_GPU=off`. |
| 4  | `gpu_strict_div_sqrt`: `sqrt` of all 2^32 patterns and `/` of 2^28 pairs plus 1,600 edge pairs, 0 wrong, on the discrete GPU and on RADV; 2^24 of each on `llvmpipe`, 0 wrong. |
| 5  | Every strict program reports `strict check passed` on all three devices; `gpu_programs` requires it. With `strict-cpu` each prints the same output and `info` prints `strict blocks run on the CPU: MIDNIGHT_GPU has strict-cpu`. |
| 6  | `strict_subnormals` prints `0.0` and `-0.0` for `1.0e-30 * 1.0e-10` and its negation, in release and debug, on the CPU and on all three devices. |
| 7  | `bench/gpu_gravity_strict.12am` prints the checksum 1074603.7585074664 on the discrete GPU, RADV, `llvmpipe` and the CPU. Times below. |
| 8  | No row of `nix run .#bench-gpu` is more than 10 % slower than 0.3.1 (largest: 65,536 bodies, 3.671 to 3.734 ms, 1.7 %). In `nix run .#bench`, churn's `remove` came out 10.7 % slower in the first run; over three more runs of each version its best was 57.6 million per second on 0.3.1 and 54.5 million on 0.4.0, with runs from 47.7 to 57.6 million on both. Its generated C is the same; `midnight_rt.c` differs only by code that a program without a GPU system does not compile, and a global. |
| 9  | Each diagnostic has a `tests/fail` program: `strict_system_not_gpu`, `strict_math_*` for the six functions, `strict_pow`, `strict_function_math` and `syntax_strict_reserved`. `tests/COVERAGE.md` maps the rules, including the device tests. |
| 10 | `ldd` on the release build of `examples/hello.12am` lists `libm.so.6`, `libc.so.6` and the loader, as on 0.3.1. |
| 11 | The reference says 0.4 and `midnight --version` prints `midnight 0.4.0`. Every command in the README was run as written, `./move` built into a scratch directory. |

### Measured

`RUNS=5 nix run .#bench-gpu`, fastest of 5, ms per tick, with nothing else
running; 0.3.1 built from `cbbf36c`, run just before in the same session.

| Row | 0.3.1 GPU | 0.4.0 GPU | 0.3.1 CPU | 0.4.0 CPU |
| --- | --------- | --------- | --------- | --------- |
| Gravity, 16,384 bodies | 0.830 | 0.834 | 353.9 | 353.8 |
| Gravity, 16,384 bodies, strict | | 7.188 | | 571.1 |
| Gravity, 65,536 bodies | 3.671 | 3.734 | | |
| Move 1,000,000, data stays | 0.028 | 0.029 | 0.096 | 0.098 |
| Move 1,000,000, read each tick | 0.806 | 0.799 | 0.507 | 0.505 |
| `gpu_block` | 0.0239 | 0.0236 | 0.0 | 0.0 |
| `gpu_blocks8` | 0.0434 | 0.0433 | 0.0003 | 0.0003 |
| `gpu_fallible` | 0.0288 | 0.0288 | 0.0011 | 0.0011 |
| `gpu_read_tables` | 0.1463 | 0.1428 | 0.0038 | 0.0038 |
| `gpu_poke` | 0.0466 | 0.0460 | 0.0979 | 0.0978 |
| `gpu_spawn` | 0.0306 | 0.0307 | 0.0982 | 0.1036 |
| `gpu_despawn` | 0.0343 | 0.0340 | 0.1010 | 0.0996 |
| `gpu_tag` | 0.0598 | 0.0590 | 0.1015 | 0.1016 |
| `gpu_rare_write` | 0.5803 | 0.5802 | 0.2876 | 0.2872 |
| `gpu_overwrite` | 0.0675 | 0.0656 | 0.1612 | 0.1591 |

Strict gravity on the discrete GPU is 8.6 times the default, against 6.4 for the
hand-written WGSL of the cost probe; it is 79 times the speed of the strict
CPU path. Unquiet single runs on the other devices: 224 ms per tick on RADV
and 151 ms on `llvmpipe`.

`nix run .#bench`: `bench.12am` 0.292 against `baseline.c` 0.284 ms per
tick in the first run (0.3.1: 0.284 and 0.284), 0.280 to 0.287 in the three
runs after.

The start-up check, timed as the start of `strict_div_sqrt` with and
without `strict-cpu` (which also skips building the strict block's
pipeline), adds at most 1 ms on the discrete GPU, 6 ms on RADV and 8 ms on
`llvmpipe`.

The check was tried with its barrier removed (`^ mn_z[i]` replaced by
`^ 0u` in the generated shader): all three devices failed it, the discrete GPU and
RADV on `a * b + c` (fused, 2^-46 where the CPU gives 0) and `llvmpipe` on
`a * b + b * c` (factored).

### Differences from the design

- **The check is not a block.** It is the library function `s32_check(a,
  b, c, k)`, built from the same strict operations as lowered code, which
  returns the bits of expression `k` over one row (NaN as `0x7fc00000`).
  `midnight_rt.h` gains `MnGpuCheck` (its shader, the input rows, the
  number of results per row and a C function that runs every row under
  `mn_strict_enter`) and `mn_gpu_check`, which `main` sets before
  `mn_start` in a program with a strict system. Its shader binds three
  buffers: the inputs, the results and `mn_z`. `midnight_gpu.h` gains
  `mn_gpu_device_check` and `mn_gpu_strict_refused`. 39 rows, 14 results
  each; unit tests in `src/emit/gpu/check.rs` show that each row meant to
  catch a rewrite does. `midnight emit-wgsl` prints the check's shader
  after the blocks'.
- **`info` lines.** A device that passes prints `strict check passed`. One
  that fails prints the device and the first difference: `strict blocks
  run on the CPU: <device> failed the strict check (result K of row R is X
  on the device and Y on the CPU)`. Each strict block that then runs on the
  CPU also prints its usual line, with the same reason.
- **The `strict-cpu` run** is a third run of `gpu_programs` for every
  program with a strict system, not a test program of its own.
- **`strict_both_kinds`** has a tolerance: its system that is not strict
  makes a subnormal, which a device may flush.
- **`gpu_driver_finds_its_parts`** puts its stand-in driver in front of a
  `VK_DRIVER_FILES` the caller set, which the loader prefers over
  `VK_ADD_DRIVER_FILES`.
- **The CPU path is 1.6 times slower.** `#pragma STDC FENV_ACCESS ON` costs
  it: strict gravity built without the pragma runs in 354.5 ms per tick,
  the default's time, and gives the same checksum. Left as designed; the
  alternative the design names, wrapping literal operands in C so that
  clang cannot fold a subnormal product, would recover the speed.
