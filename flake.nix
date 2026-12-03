{
  description = "Midnight: a compiled language for games and simulations, built around entities, components and systems";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;

      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];

      forAllSystems = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      version = (lib.importTOML ./Cargo.toml).package.version;

      # What the compiler and the evals' harness are built from; the
      # compiler embeds the decode table of docs/srgb.md.
      packageFiles = lib.fileset.unions [
        ./Cargo.toml
        ./Cargo.lock
        ./src
        ./runtime
        ./docs/srgb.md
      ];

      packageSrc = lib.fileset.toSource {
        root = ./.;
        fileset = packageFiles;
      };

      # What the test executables are built from: the package, the tests'
      # Rust code, and the files the unit tests include.
      testBuildSrc = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          packageFiles
          (lib.fileset.fileFilter (file: file.hasExt "rs") ./tests)
          ./docs/language.md
          ./examples/hello.12am
        ];
      };

      # Everything the tests read as they run, from the working folder.
      testFiles = lib.fileset.unions [
        packageFiles
        ./docs/language.md
        ./docs/trig.md
        (lib.fileset.maybeMissing ./skills)
        (lib.fileset.maybeMissing ./tests)
        (lib.fileset.maybeMissing ./examples)
        (lib.fileset.maybeMissing ./bench)
      ];

      src = lib.fileset.toSource {
        root = ./.;
        fileset = testFiles;
      };

      # The tests' working folder with what the harness's tests also read:
      # their recorded inputs and the committed results.
      evalsSrc = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          testFiles
          ./evals/test
          (lib.fileset.maybeMissing ./evals/results)
        ];
      };

      # The programs the bench apps build.
      benchSrc = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          ./bench
          ./examples
        ];
      };

      # MIDNIGHT_GPU_FLAGS: what builds and links runtime/midnight_gpu.c.
      # wgpu-native opens the Vulkan loader by name, so on Linux the
      # program itself is made to need it.
      gpuFlagsFor =
        pkgs:
        lib.concatStringsSep " " (
          [
            "-I${lib.getDev pkgs.wgpu-native}/include"
            "-L${lib.getLib pkgs.wgpu-native}/lib"
            "-lwgpu_native"
            "-Wl,-rpath,${lib.getLib pkgs.wgpu-native}/lib"
          ]
          ++ lib.optionals pkgs.stdenv.hostPlatform.isLinux [
            "-L${lib.getLib pkgs.vulkan-loader}/lib"
            "-Wl,--no-as-needed"
            "-lvulkan"
            "-Wl,--as-needed"
            "-Wl,-rpath,${lib.getLib pkgs.vulkan-loader}/lib"
          ]
        );

      # MIDNIGHT_WINDOW_FLAGS: what builds and links runtime/midnight_window.c
      # beside midnight_gpu.c.
      windowFlagsFor =
        pkgs:
        lib.concatStringsSep " " [
          "-I${lib.getDev pkgs.sdl3}/include"
          "-L${lib.getLib pkgs.sdl3}/lib"
          "-lSDL3"
          "-Wl,-rpath,${lib.getLib pkgs.sdl3}/lib"
        ];

      midnightFor =
        pkgs:
        pkgs.rustPlatform.buildRustPackage {
          pname = "midnight";
          inherit version;
          src = packageSrc;
          cargoLock.lockFile = ./Cargo.lock;

          nativeBuildInputs = [ pkgs.makeWrapper ];
          # The package builds without its tests; checks.package runs the
          # unit tests and the suite, and checks.evals the harness's.
          doCheck = false;

          postInstall = ''
            wrapProgram $out/bin/midnight \
              --set-default MIDNIGHT_CC ${lib.getExe' pkgs.clang "clang"} \
              --set-default MIDNIGHT_GPU_FLAGS "${gpuFlagsFor pkgs}" \
              --set-default MIDNIGHT_WINDOW_FLAGS "${windowFlagsFor pkgs}" \
              --set NIX_HARDENING_ENABLE ""
          '';

          meta = {
            description = "Compiler for the Midnight language";
            license = lib.licenses.mit;
            mainProgram = "midnight";
          };
        };

      # The Vulkan driver file of Mesa's llvmpipe. With VK_DRIVER_FILES set
      # to it, llvmpipe is the only device a program finds.
      softwareIcdFor =
        pkgs: "${pkgs.mesa}/share/vulkan/icd.d/lvp_icd.${pkgs.stdenv.hostPlatform.parsed.cpu.name}.json";

      # The crate's test executables, built once in release: the unit tests
      # of the two binaries (midnight-unit-tests, midnight-eval-unit-tests),
      # tests/suite.rs (midnight-suite), which tests the compiler
      # MIDNIGHT_BIN names on the programs under the working directory,
      # and tests/harness.rs (midnight-harness).
      testsFor =
        pkgs:
        (midnightFor pkgs).overrideAttrs (old: {
          pname = "midnight-tests";
          src = testBuildSrc;
          nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.jq ];
          buildPhase = ''
            cargo test --offline --release --no-run --message-format=json-render-diagnostics \
              > artifacts.json
          '';
          installPhase = ''
            exe() {
              jq -r --arg kind "$1" --arg name "$2" '
                select(.reason == "compiler-artifact" and .profile.test
                  and .target.name == $name and any(.target.kind[]; . == $kind))
                | .executable' artifacts.json
            }
            install -D "$(exe bin midnight)" $out/bin/midnight-unit-tests
            install -D "$(exe bin midnight-eval)" $out/bin/midnight-eval-unit-tests
            install -D "$(exe test suite)" $out/bin/midnight-suite
            install -D "$(exe test harness)" $out/bin/midnight-harness
          '';
          postInstall = "";
          meta.mainProgram = "midnight-suite";
        });

      # What the unit tests and the suite are run with. The nixpkgs
      # compiler wrapper adds hardening flags of its own; generated
      # programs are built with the flags midnight passes and no others.
      testEnvFor = pkgs: {
        MIDNIGHT_CC = lib.getExe' pkgs.clang "clang";
        MIDNIGHT_GPU_FLAGS = gpuFlagsFor pkgs;
        MIDNIGHT_WINDOW_FLAGS = windowFlagsFor pkgs;
        NIX_HARDENING_ENABLE = "";
      };

      # Runs tests of the suite by name, and fails unless every name matches
      # a test.
      suiteTestsFor =
        pkgs: names:
        let
          suite = lib.getExe (testsFor pkgs);
          list = lib.concatStringsSep " " names;
          count = toString (builtins.length names);
        in
        ''
          found=$(${suite} --exact --list ${list} | grep -c ': test$' || true)
          if [ "$found" != ${count} ]; then
            echo "midnight-suite: ${count} tests named, $found found" >&2
            exit 1
          fi
          ${suite} --exact ${list}
        '';

      # The suite's GPU tests.
      gpuTestsFor =
        pkgs:
        suiteTestsFor pkgs [
          "gpu_programs"
          "gpu_stats_match_plan"
          "gpu_stats_match_expected"
          "gpu_driver_finds_its_parts"
          "gpu_strict_div_sqrt"
          "gpu_strict_trig"
          "window_frames"
          "window_drawn"
          "window_records_flush_restores_state"
          "text_stats"
          "image_stats"
          "the_limit_of_texels"
          "session_capture"
          "window_headless_capture_without_sdl"
        ];

      # The suite's ThreadSanitizer tests.
      tsanTestsFor =
        pkgs:
        suiteTestsFor pkgs [
          "tsan_pool_stress"
          "tsan_programs"
        ];

      # The suite's GPU mode on the machine's hardware device. The Vulkan
      # loader skips Mesa's llvmpipe driver, which this mode never uses.
      gpuTestFor =
        pkgs:
        pkgs.writeShellApplication {
          name = "midnight-gpu-test";
          runtimeEnv = testEnvFor pkgs // {
            MIDNIGHT_BIN = lib.getExe (midnightFor pkgs);
            MIDNIGHT_TEST_GPU = "hardware";
            VK_LOADER_DRIVERS_DISABLE = "*lvp*";
          };
          text = ''
            cd ${src}
            ${gpuTestsFor pkgs}
          '';
        };

      # What the window tests need besides the compiler: a compositor that
      # shows nothing on the desktop, and a way to take its picture.
      windowToolsFor = pkgs: [
        pkgs.sway-unwrapped
        pkgs.dbus
        pkgs.grim
        pkgs.clang
        pkgs.coreutils
        pkgs.findutils
        pkgs.gnugrep
        pkgs.gnused
      ];

      # tests/window/input.c: a virtual keyboard and pointer for a headless
      # compositor, with the virtual keyboard protocol from wtype's source
      # and the virtual pointer protocol from wlr-protocols.
      inputClientFor =
        pkgs:
        pkgs.clangStdenv.mkDerivation {
          name = "midnight-input-client";
          src = lib.fileset.toSource {
            root = ./tests/window;
            fileset = ./tests/window/input.c;
          };
          nativeBuildInputs = [
            pkgs.wayland-scanner
            pkgs.pkg-config
          ];
          buildInputs = [
            pkgs.wayland
            pkgs.libxkbcommon
          ];
          buildPhase = ''
            for xml in ${pkgs.wtype.src}/protocol/virtual-keyboard-unstable-v1.xml \
              ${pkgs.wlr-protocols}/share/wlr-protocols/unstable/wlr-virtual-pointer-unstable-v1.xml; do
              name=$(basename "$xml" .xml)
              wayland-scanner client-header "$xml" "$name-client-protocol.h"
              wayland-scanner private-code "$xml" "$name-protocol.c"
            done
            $CC -std=c11 -O2 -Wall -Wextra -Werror -I. input.c ./*-protocol.c -o input \
              $(pkg-config --cflags --libs wayland-client xkbcommon)
          '';
          installPhase = ''
            install -D input $out/bin/midnight-input-client
          '';
          meta.mainProgram = "midnight-input-client";
        };

      # tests/window/test.sh on this machine's GPU, with sway drawing as it
      # chooses.
      windowTestFor =
        pkgs:
        pkgs.writeShellApplication {
          name = "midnight-window-test";
          runtimeInputs = windowToolsFor pkgs;
          runtimeEnv = {
            MIDNIGHT_BIN = lib.getExe (midnightFor pkgs);
            MIDNIGHT_SUITE = lib.getExe (testsFor pkgs);
            MIDNIGHT_CC = lib.getExe' pkgs.clang "clang";
            MIDNIGHT_GPU_FLAGS = gpuFlagsFor pkgs;
            MIDNIGHT_WINDOW_FLAGS = windowFlagsFor pkgs;
            MIDNIGHT_TEST_GPU = "hardware";
            MIDNIGHT_TEST_INPUT_CLIENT = lib.getExe (inputClientFor pkgs);
            NIX_HARDENING_ENABLE = "";
          };
          text = ''
            out=$(mktemp -d)
            cd ${src}
            bash tests/window/test.sh "$out"
            rm -r "$out"
          '';
        };

      # The package's midnight-eval, run from the repository's root with
      # the tools it hands on to agents and to the compiler.
      evalFor =
        pkgs:
        pkgs.writeShellApplication {
          name = "midnight-eval";
          runtimeInputs = [
            pkgs.git
            pkgs.coreutils
          ];
          runtimeEnv = {
            EVAL_COREUTILS = "${pkgs.coreutils}/bin";
            EVAL_AGENT_TOOLS = lib.makeBinPath [
              pkgs.coreutils
              pkgs.bash
              pkgs.findutils
              pkgs.gnugrep
              pkgs.gnused
              pkgs.ripgrep
            ];
          };
          text = ''
            if [ ! -f evals/kit ] || [ ! -f flake.nix ] ||
              [ "$(git rev-parse --show-toplevel 2>/dev/null)" != "$PWD" ]; then
              echo "midnight-eval: run it from the root of the midnight repository" >&2
              exit 2
            fi
            exec ${lib.getExe' (midnightFor pkgs) "midnight-eval"} "$@"
          '';
        };

      benchFor =
        pkgs:
        pkgs.writeShellApplication {
          name = "midnight-bench";
          runtimeInputs = [
            (midnightFor pkgs)
            pkgs.clang
            pkgs.hyperfine
            pkgs.jq
            pkgs.gawk
            pkgs.coreutils
          ];
          runtimeEnv = {
            BENCH_SRC = "${benchSrc}";
            MIDNIGHT_CC = lib.getExe' pkgs.clang "clang";
            MIDNIGHT_GPU_FLAGS = gpuFlagsFor pkgs;
            MIDNIGHT_WINDOW_FLAGS = windowFlagsFor pkgs;
            NIX_HARDENING_ENABLE = "";
          };
          text = builtins.readFile ./bench/bench.sh;
        };

      benchGpuFor =
        pkgs:
        pkgs.writeShellApplication {
          name = "midnight-bench-gpu";
          runtimeInputs = [
            (midnightFor pkgs)
            pkgs.gawk
            pkgs.gnugrep
            pkgs.gnused
            pkgs.coreutils
          ];
          runtimeEnv = {
            BENCH_SRC = "${benchSrc}";
            MIDNIGHT_CC = lib.getExe' pkgs.clang "clang";
            MIDNIGHT_GPU_FLAGS = gpuFlagsFor pkgs;
            MIDNIGHT_WINDOW_FLAGS = windowFlagsFor pkgs;
          };
          text = builtins.readFile ./bench/bench-gpu.sh;
        };

      benchCoresFor =
        pkgs:
        pkgs.writeShellApplication {
          name = "midnight-bench-cores";
          runtimeInputs = [
            (midnightFor pkgs)
            pkgs.gawk
            pkgs.gnused
            pkgs.coreutils
          ];
          runtimeEnv = {
            BENCH_SRC = "${benchSrc}";
            MIDNIGHT_CC = lib.getExe' pkgs.clang "clang";
            MIDNIGHT_GPU_FLAGS = gpuFlagsFor pkgs;
            MIDNIGHT_WINDOW_FLAGS = windowFlagsFor pkgs;
          };
          text = builtins.readFile ./bench/cores.sh;
        };
    in
    {
      packages = forAllSystems (pkgs: {
        default = midnightFor pkgs;
      });

      apps = forAllSystems (
        pkgs:
        {
          default = {
            type = "app";
            program = lib.getExe (midnightFor pkgs);
            meta.description = "The Midnight compiler";
          };
          bench = {
            type = "app";
            program = lib.getExe (benchFor pkgs);
            meta.description = "Time bench.12am against a hand-written C baseline, then churn.12am";
          };
          gpu-test = {
            type = "app";
            program = lib.getExe (gpuTestFor pkgs);
            meta.description = "Run the programs with GPU systems on this machine's GPU";
          };
          bench-gpu = {
            type = "app";
            program = lib.getExe (benchGpuFor pkgs);
            meta.description = "Time GPU systems on the GPU and on the CPU: gravity on 16,384 bodies, also strict, then a move of one million entities";
          };
          bench-cores = {
            type = "app";
            program = lib.getExe (benchCoresFor pkgs);
            meta.description = "Time loops on one thread and on every core, with no GPU: GPU blocks and independent each loops";
          };
          eval = {
            type = "app";
            program = lib.getExe (evalFor pkgs);
            meta.description = "Run agents on the eval tasks, grade their programs, and report";
          };
        }
        // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          window-test = {
            type = "app";
            program = lib.getExe (windowTestFor pkgs);
            meta.description = "Run the window tests on this machine's GPU, inside a compositor that shows nothing on the desktop";
          };
        }
      );

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell (
          {
            packages = [
              pkgs.cargo
              pkgs.rustc
              pkgs.clippy
              pkgs.rustfmt
              pkgs.rust-analyzer
              pkgs.clang
              pkgs.nixfmt
            ];
            MIDNIGHT_CC = lib.getExe' pkgs.clang "clang";
            MIDNIGHT_GPU_FLAGS = gpuFlagsFor pkgs;
            MIDNIGHT_WINDOW_FLAGS = windowFlagsFor pkgs;
            hardeningDisable = [ "all" ];
          }
          // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
            MIDNIGHT_TEST_SOFTWARE_ICD = softwareIcdFor pkgs;
            MIDNIGHT_TEST_INPUT_CLIENT = lib.getExe (inputClientFor pkgs);
            # For tests/window: a compositor of their own, and its picture.
            nativeBuildInputs = [
              pkgs.sway-unwrapped
              pkgs.dbus
              pkgs.grim
            ];
          }
        );
      });

      checks = forAllSystems (
        pkgs:
        let
          midnight = midnightFor pkgs;
          tests = testsFor pkgs;
        in
        {
          # The unit tests and the suite, on the package's compiler without
          # its wrapper, so that a test that removes a variable sees it
          # removed.
          package =
            pkgs.runCommand "midnight-package-tests"
              (
                testEnvFor pkgs
                // {
                  nativeBuildInputs = [ pkgs.clang ];
                  MIDNIGHT_BIN = "${midnight}/bin/.midnight-wrapped";
                }
              )
              ''
                export RUST_TEST_THREADS=$NIX_BUILD_CORES
                cp -r ${src} source
                chmod -R u+w source
                cd source
                ${lib.getExe' tests "midnight-unit-tests"}
                ${lib.getExe' tests "midnight-eval-unit-tests"}
                ${lib.getExe' tests "midnight-suite"}
                touch $out
              '';

          clippy = midnight.overrideAttrs (old: {
            pname = "midnight-clippy";
            src = testBuildSrc;
            nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
            buildPhase = ''
              cargo clippy --offline --all-targets -- -D warnings
            '';
            doCheck = false;
            installPhase = ''
              touch $out
            '';
            postInstall = "";
          });

          rustfmt =
            let
              rustFiles = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [
                  ./Cargo.toml
                  (lib.fileset.fileFilter (file: file.hasExt "rs") ./.)
                ];
              };
            in
            pkgs.runCommand "check-rustfmt"
              {
                nativeBuildInputs = [
                  pkgs.cargo
                  pkgs.rustfmt
                ];
              }
              ''
                cd ${rustFiles}
                cargo fmt --check
                touch $out
              '';

          nixfmt =
            let
              nixFiles = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.fileFilter (file: file.hasExt "nix") ./.;
              };
            in
            pkgs.runCommand "check-nixfmt"
              {
                nativeBuildInputs = [ pkgs.nixfmt ];
              }
              ''
                find ${nixFiles} -name '*.nix' -exec nixfmt --check {} +
                touch $out
              '';

          # The harness's tests, tests/harness.rs, on the package's
          # midnight-eval, with the package as the compiler where they need
          # one.
          evals =
            pkgs.runCommand "midnight-eval-tests"
              {
                MIDNIGHT_BIN = lib.getExe midnight;
                MIDNIGHT_EVAL_BIN = lib.getExe' midnight "midnight-eval";
                EVAL_COREUTILS = "${pkgs.coreutils}/bin";
              }
              ''
                export HOME=$TMPDIR
                cp -r ${evalsSrc} source
                chmod -R u+w source
                cd source
                export CARGO_MANIFEST_DIR=$PWD
                ${lib.getExe' tests "midnight-harness"}
                touch $out
              '';
        }
        // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          # The suite's GPU mode on llvmpipe, release and debug builds.
          gpu =
            pkgs.runCommand "midnight-gpu-tests"
              (
                testEnvFor pkgs
                // {
                  MIDNIGHT_BIN = lib.getExe midnight;
                  MIDNIGHT_TEST_GPU = "software";
                  MIDNIGHT_TEST_SOFTWARE_ICD = softwareIcdFor pkgs;
                }
              )
              ''
                export HOME=$TMPDIR XDG_RUNTIME_DIR=$TMPDIR
                cd ${src}
                ${gpuTestsFor pkgs}
                touch $out
              '';

          # tests/window/test.sh in the build sandbox: sway drawing with
          # pixman, programs on llvmpipe.
          window =
            pkgs.runCommand "midnight-window-tests"
              (
                testEnvFor pkgs
                // {
                  nativeBuildInputs = windowToolsFor pkgs;
                  MIDNIGHT_BIN = lib.getExe midnight;
                  MIDNIGHT_SUITE = lib.getExe tests;
                  MIDNIGHT_TEST_GPU = "software";
                  MIDNIGHT_TEST_SOFTWARE_ICD = softwareIcdFor pkgs;
                  MIDNIGHT_TEST_INPUT_CLIENT = lib.getExe (inputClientFor pkgs);
                  RENDERER = "pixman";
                  VK_DRIVER_FILES = softwareIcdFor pkgs;
                }
              )
              ''
                export HOME=$TMPDIR
                mkdir -p $out
                cd ${src}
                set -o pipefail
                bash tests/window/test.sh $TMPDIR/window | tee $out/log
              '';

          # The suite's ThreadSanitizer tests.
          tsan =
            pkgs.runCommand "midnight-tsan-tests"
              {
                MIDNIGHT_BIN = lib.getExe midnight;
                MIDNIGHT_CC = lib.getExe' pkgs.clang "clang";
                MIDNIGHT_TEST_TSAN = "1";
                NIX_HARDENING_ENABLE = "";
              }
              ''
                export HOME=$TMPDIR
                cd ${src}
                ${tsanTestsFor pkgs}
                touch $out
              '';
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt-tree);
    };
}
