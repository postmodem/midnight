# Building programs

How `midnight` turns a `.12am` file into an executable: the C compiler,
the build modes and their flags, and what each kind of program is linked
against. [Running programs](running.md) has the variables a built program
reads.

## The C compiler

The compiler is written in Rust with no dependencies beyond the standard
library. It emits one C11 file, which is built together with a small
runtime (`runtime/`) by the C compiler named in `MIDNIGHT_CC`, or `cc`. The
packaged compiler defaults to the clang from the pinned nixpkgs. Each file
is compiled into an object of its own, all at once, with the same flags,
and the objects are linked into the executable. `MIDNIGHT_CFLAGS` adds
flags to every compile and to the link.

## Build modes

| Mode    | Flag      | C flags                                                           | Extra checks          |
| ------- | --------- | ----------------------------------------------------------------- | --------------------- |
| release | (default) | `-O2 -fwrapv -ffp-contract=off`                                   | none                  |
| debug   | `--debug` | `-O0 -g -fwrapv -ffp-contract=off -fsanitize=address,undefined`   | allocation accounting |

On x86-64 both modes add `-march=x86-64-v3`, so a built program needs a
CPU with AVX2 and FMA: Intel since 2013 (not every low-end Pentium and
Celeron) and AMD since 2015. `MIDNIGHT_CFLAGS=-march=x86-64` builds for
any x86-64 CPU. `-ffp-contract=off` keeps a `Float` result the same
whichever level a program is built for. Both modes also add
`-fno-builtin-` for `pow`, `sin`, `cos`, `tan`, `atan2`, `exp` and `log`
and their `float` forms (`MATH_FLAGS`), so that the C compiler does not
compute `libm` functions itself and a release build gives the results of a
debug build. Ordinary 64-bit `Math.sin`, `Math.cos`, `Math.tan` and
`Math.atan2` call `mn_sin`, `mn_cos`, `mn_tan` and `mn_atan2` from
`runtime/midnight_trig.c` rather than `libm`.

The checks the language defines (list bounds, missing components, division
by zero) are on in both modes. A debug build also counts live string and list
buffers and exits with status 70 if any is still alive when the program ends.

## What a program is linked against

A program with no GPU system and no window depends on libc and libm alone.

- A program whose ordinary C code calls `Math.sin`, `Math.cos`, `Math.tan`
  or `Math.atan2` is built with `runtime/midnight_trig.c`, which provides
  the exact 64-bit `mn_sin`, `mn_cos`, `mn_tan` and `mn_atan2` functions
  ([`docs/trig.md`](trig.md)). Any other program is built without it; GPU
  systems and rotated draws compute 32-bit trigonometry with pure integer
  code in generated C and WGSL.
- A program with a loop that can run on several cores (a GPU system, or an
  `every` the compiler finds independent) is built with
  `-DMN_THREADS -pthread`, `runtime/midnight_loops.c` and
  `runtime/midnight_pool.c`, and uses POSIX threads. Any other program has
  no threads.
- A program that declares a GPU system or has a window is built with
  `runtime/midnight_gpu_host.c` and `runtime/midnight_gpu.c`, and linked
  against [`wgpu-native`](https://github.com/gfx-rs/wgpu-native) (Vulkan on
  Linux, Metal on macOS), with the flags in `MIDNIGHT_GPU_FLAGS`. Without
  that variable `midnight` says so in one line and builds the program with
  the C functions of its GPU systems only.
- A program with a window is built with `runtime/midnight_window_state.c`.
  When `MIDNIGHT_GPU_FLAGS` is set, it is also built with `-DMN_RENDER`,
  `runtime/midnight_png.c`, `runtime/midnight_render.c`, and
  `runtime/midnight_render_2d.c`, enabling offscreen frame rendering and
  headless `capture` with zero SDL 3 dependency. When `MIDNIGHT_WINDOW_FLAGS`
  is also set, it adds `-DMN_WINDOW_SHOW` and `runtime/midnight_window.c`,
  linking against [SDL 3](https://libsdl.org) to show a window on the desktop.
  Without `MIDNIGHT_WINDOW_FLAGS` alone, `midnight` says so in one line and
  builds a program that runs only headless (while still supporting `capture`);
  without `MIDNIGHT_GPU_FLAGS`, it says so and builds a program that runs only
  headless and captures nothing.
- A program that draws images (`Draw.image`) also writes
  `midnight_images.bin` beside `runtime/midnight_images.c`—every declared
  image and sheet's texels, four bytes each (red, green, blue, alpha)—and
  is built with `-DMN_IMAGES` and `midnight_images.c` (whenever
  `-DMN_RENDER` is active). `midnight_images.c` embeds those bytes into the
  executable with `#embed` (a C23 feature, under a pragma that leaves the
  rest of the build flags as C11), so the executable holds four bytes per
  texel; a debug executable adds AddressSanitizer padding as well. A
  program with no `Draw.image` is built without either.
- A program that paints gradients (a draw whose color is a `Gradient`)
  also writes `midnight_strict.h` beside `runtime/midnight_render_2d.c`,
  the WGSL of the strict `/` and `sqrt` that the 2D renderer paints
  gradients with, which `midnight` prints from the functions it puts in
  the shaders of strict GPU systems, and is built with `-DMN_GRADIENTS`
  (whenever `-DMN_RENDER` is active). A program with no gradient is built
  without either.
- A program with light (a render system whose `blend:` is `Blend::Add`)
  also writes `midnight_srgb.h` beside `runtime/midnight_render_2d.c`, the
  decode table of light that `midnight` makes from
  [`docs/srgb.md`](srgb.md), and `midnight_strict.h`, with which the 2D
  renderer computes a light draw's coverage, and is built with
  `-DMN_LIGHT` (whenever `-DMN_RENDER` is active). A program without light
  is built without the flag and without `midnight_srgb.h`.

Of `MIDNIGHT_GPU_FLAGS` and `MIDNIGHT_WINDOW_FLAGS`, a compile takes the
flags that name include folders and macros (`-I`, `-isystem`, `-iquote`,
`-idirafter`, `-D`, `-U`, `-F`); the link takes them all, after the
objects and `-lm`.

The packaged compiler and the dev shell set both variables. Their runpaths
are how a program finds its libraries, so `midnight` removes
`LD_LIBRARY_PATH` from the environment of the C compiler and of the
program `midnight run` starts.

For each `every` of a `gpu system` the compiler emits a WGSL compute shader,
embedded in the executable as text, and a C function with the same meaning.
`midnight emit-wgsl` prints the shaders and `midnight emit-c` the C.

## The build cache

The runtime is the same text for every program built with the same flags,
so `midnight` keeps its compiled objects in a cache folder and, when they
are there, compiles only the program's own files. `midnight run` keeps the
executable too: running a program again with nothing changed starts the
executable it built before, from the same path.

- The folder is `MIDNIGHT_CACHE`, or `midnight` in the user's cache folder
  (`$XDG_CACHE_HOME`, or `~/.cache`; `~/Library/Caches` on macOS).
  `MIDNIGHT_CACHE=off`, or a folder that can't be made, as in a Nix build
  sandbox, builds without it: every file is compiled in the build's
  temporary directory.
- An entry is named by a hash of everything that can change its bytes: the
  runtime's text and the compiler's version; every flag; the C compiler
  (its resolved path, which in the Nix store names it exactly, or else
  that path with its size, its time and what `--version` prints); and the
  variables the C compiler and the linker read (`CPATH`, `C_INCLUDE_PATH`,
  `LIBRARY_PATH`, `LD_RUN_PATH`, `SDKROOT`, `SOURCE_DATE_EPOCH` and the
  like, and those named `NIX_`, which the nixpkgs compiler wrappers read).
  With `MIDNIGHT_CFLAGS` set, the working directory too, since its flags
  may name relative paths. Headers outside the runtime (libc's,
  `wgpu-native`'s, SDL 3's) are not hashed: after changing them in place
  without changing the compiler or a flag, remove the folder.
- A release executable is the same bytes with the cache, without it, and
  from an empty cache.
- Every entry is written under a temporary name and renamed into place,
  so builds that run at once share the folder; a build that needs an
  object another is compiling waits for it. Once a day, a build removes
  the entries no build has used for five days. Removing the folder is
  always safe.
