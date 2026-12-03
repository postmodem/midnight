//! End-to-end tests: every program under `tests/` and `examples/` is
//! compiled by the `midnight` binary and its behavior compared with the
//! expected files next to it.
//!
//! - `tests/run/NAME.12am` + `NAME.out`: builds in release and debug mode;
//!   each must exit 0, print exactly `NAME.out`, and print nothing to
//!   standard error.
//! - `tests/fail/NAME.12am` + `NAME.err`: `midnight check` must exit 1 and
//!   print exactly `NAME.err`.
//! - `tests/panic/NAME.12am` + `NAME.err`: builds in both modes; each must
//!   exit 1 and print exactly `NAME.err` to standard error.
//! - `tests/plan/NAME.12am` + `NAME.plan`: `midnight plan` must exit 0,
//!   print exactly `NAME.plan`, and print nothing to standard error.
//! - `tests/loops/NAME.12am` + `NAME.loops`: `midnight loops` must exit 0,
//!   print exactly `NAME.loops`, and print nothing to standard error.
//! - `examples/NAME.12am` + `NAME.out`: as `tests/run`. `examples/bench.12am`
//!   and `bench/churn.12am` are only compiled.
//!
//! Every program above runs with `MIDNIGHT_GPU=off`, so GPU systems run
//! their CPU implementation.
//!
//! Set `UPDATE_EXPECT=1` to write the expected files from the actual
//! output instead of comparing.
//!
//! # GPU mode
//!
//! The GPU tests (`gpu_programs`, `gpu_stats_match_plan`,
//! `gpu_stats_match_expected`, `gpu_driver_finds_its_parts`,
//! `gpu_strict_div_sqrt`, `window_frames`, `window_drawn`, `text_stats`,
//! `image_stats`, `the_limit_of_texels` and `session_capture`) do nothing
//! unless `MIDNIGHT_TEST_GPU` names where GPU systems and frames are to run:
//!
//! - `software`: on Mesa's `llvmpipe`. `MIDNIGHT_TEST_SOFTWARE_ICD` is the
//!   path of its Vulkan driver file.
//! - `hardware`: on the device the Vulkan loader finds, which a
//!   `VK_DRIVER_FILES` the caller sets chooses.
//!
//! Either way every program runs as a release and as a debug build.
//!
//! `gpu_programs` runs every program of `tests/run`, `tests/panic` and
//! `examples` that declares a GPU
//! system, as it is and again with
//! `MIDNIGHT_GPU=rows`. Standard output must match
//! `NAME.out`: exactly, or, when the program has a `# tolerance: T` line,
//! with each `Float` within `T * max(1, |expected|)` of the expected one and
//! everything else exact. A program whose GPU systems are all strict may not
//! have the line. The answers to its `draws` commands must be `NAME.draws`
//! when it has one: exactly, or, with the line, each number of a shape
//! within the same bound and everything else exact. A `tests/panic`
//! program must exit 1 with exactly `NAME.err`. A run in which there is no
//! device, or in which a GPU block runs on the CPU, fails, unless the
//! program has a line `# on the CPU: REASON`: then a block must say it
//! runs on the CPU for exactly that reason, and none for another.
//! A program with a strict GPU system must say that the device passed the
//! strict check, and runs once more with `MIDNIGHT_GPU=strict-cpu`, which
//! must give the same output with every strict block on the CPU.
//!
//! `gpu_strict_div_sqrt` runs the `/` and `sqrt` of strict shaders on the
//! device through `tests/device/strict_div_sqrt.c`, built with
//! `MIDNIGHT_GPU_FLAGS`, and compares every result with the CPU's.
//!
//! `gpu_stats_match_plan` runs `tests/run/gpu_transfers.12am` with
//! `MIDNIGHT_GPU=stats` and compares the uploads and downloads of every tick
//! after the first with what `midnight plan` lists, and requires no row to
//! move alone.
//!
//! `gpu_stats_match_expected` runs every program of `tests/run` that has a
//! `NAME.stats` file with `MIDNIGHT_GPU=stats`, and its `stats` lines must
//! be exactly that file. When there is a `NAME.rows.stats` too, it runs the
//! program again with `MIDNIGHT_GPU=stats,rows` against that file.
//!
//! `window_frames` runs every program of `tests/run` that has a
//! `NAME.frames` file headless on the device, with all the commands of its
//! `NAME.drive`, `capture` included, in a directory of its own. It must
//! print `NAME.out`, the answers to its commands must be exactly
//! `NAME.frames`, and each file it captures must be a PNG of the size and
//! the pixels its answer gives.
//!
//! With `UPDATE_EXPECT=1` the release runs write `.stats` and `.frames`
//! files instead: those are the only expected files GPU mode writes.
//!
//! In GPU mode `gpu_programs`, `gpu_stats_match_plan` and
//! `gpu_stats_match_expected` also run each program with
//! `MIDNIGHT_THREADS=4,small`, which must change neither the output nor a
//! count.
//!
//! # Several threads
//!
//! A program that must stop with an error fails when it is still running
//! after ten seconds.
//!
//! `thread_programs` runs every program of `tests/run`, `examples` and
//! `tests/panic` that has a loop that can be split, as a release and as a
//! debug build, with `MIDNIGHT_THREADS` set to `1`, `4`, `3,small`,
//! `7,small,reverse`, `64,small,jitter` and `2,small,awake`: each run must
//! give the program's expected output, and a program that stops with an
//! error must also print the same every time.
//!
//! `splits_match_expected` runs every program of `tests/run` that has a
//! `NAME.split` file with `MIDNIGHT_THREADS=4,small,info`: after the line
//! with the thread count, standard error must be exactly the lines of that
//! file with `midnight: threads: ` before each, one for each loop the
//! first time it is split.
//!
//! `pieces_and_threads_follow_the_work` runs `tests/run/cores_emit.12am`
//! with `16,info`, `4,info` and `1,info`, and requires the pieces and the
//! threads its two loops get by their weight and their rows.
//! `only_programs_that_split_read_the_threads_variable` requires a word
//! the runtime does not know to be reported by a program with a loop that
//! can be split, and by no other.
//!
//! `pool_stress` builds `tests/pool/stress.c` with
//! `runtime/midnight_pool.c` and runs each of its modes.
//!
//! With `MIDNIGHT_TEST_TSAN=1`, `tsan_pool_stress` does the same with
//! ThreadSanitizer, and `tsan_programs` builds every program
//! `thread_programs` runs in release mode with `-fsanitize=thread` and runs
//! it with `4,small` and with `7,small,reverse`; both fail on any report.
//! Without the variable they do nothing.
//!
//! The compiler is the one cargo built, or `MIDNIGHT_BIN` when that is set.
//! Programs are found relative to the working directory, which must be the
//! repository root.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

mod json_lines;
mod render;

const STRICT_CFLAGS: &str = "-Wall -Wextra -Werror";
const MODES: [Mode; 2] = [Mode::Release, Mode::Debug];

/// The program whose `stats` lines are compared with its plan.
const STATS_PROGRAM: &str = "tests/run/gpu_transfers.12am";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Mode {
    Release,
    Debug,
}

/// Where GPU systems run in GPU mode.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Device {
    Software,
    Hardware,
}

impl Device {
    /// The device `MIDNIGHT_TEST_GPU` names, or `None` outside GPU mode.
    fn from_env() -> Option<Device> {
        match std::env::var("MIDNIGHT_TEST_GPU").ok().as_deref() {
            None | Some("") => None,
            Some("software") => {
                software_driver();
                Some(Device::Software)
            }
            Some("hardware") => Some(Device::Hardware),
            Some(other) => {
                panic!("MIDNIGHT_TEST_GPU is `{other}`: expected `software` or `hardware`")
            }
        }
    }
}

/// The path of the Vulkan driver file that offers `llvmpipe`.
fn software_driver() -> std::ffi::OsString {
    std::env::var_os("MIDNIGHT_TEST_SOFTWARE_ICD").expect(
        "MIDNIGHT_TEST_GPU=software needs MIDNIGHT_TEST_SOFTWARE_ICD, the path of \
         llvmpipe's Vulkan driver file; the dev shell sets it",
    )
}

fn update_expect() -> bool {
    std::env::var_os("UPDATE_EXPECT").is_some()
}

/// A command that runs the compiler.
fn midnight() -> Command {
    match std::env::var_os("MIDNIGHT_BIN") {
        Some(path) => Command::new(path),
        None => Command::new(env!("CARGO_BIN_EXE_midnight")),
    }
}

/// A command that runs a compiled program with no GPU device and, when it
/// has a window, headless, with the commands of its `.drive` file.
fn on_cpu(exe: &Path, source: &Path) -> Command {
    let mut command = Command::new(exe);
    command.env("MIDNIGHT_GPU", "off");
    headless(&mut command, source, false);
    command
}

/// Sets the variables of a headless run of `source`, read only by a
/// program with a window: `MIDNIGHT_WINDOW=headless`, and `MIDNIGHT_DRIVE`
/// set to the program's `.drive` file, or to an empty one. Unless
/// `captures`, the `capture` commands are left out, since a run with no
/// device has no frames. The display variables name no display.
fn headless(command: &mut Command, source: &Path, captures: bool) {
    command
        .env("MIDNIGHT_WINDOW", "headless")
        .env("MIDNIGHT_DRIVE", drive_file(source, captures));
    no_display(command);
}

/// Sets the display variables to addresses that cannot be connected to,
/// and the runtime directory, where Wayland's sockets are, to an empty
/// one, so that no window of a test reaches the desktop the tests run
/// from.
fn no_display(command: &mut Command) {
    static EMPTY: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let empty = EMPTY.get_or_init(|| scratch("no-display"));
    command
        .env("XDG_RUNTIME_DIR", empty)
        .env("WAYLAND_DISPLAY", "midnight-no-display")
        .env("DISPLAY", ":no-display")
        .env_remove("WAYLAND_SOCKET");
}

/// The commands a test run of `source` is given. `capture` lines are kept
/// as empty lines when they are left out, so line numbers stay the same.
fn drive_file(source: &Path, captures: bool) -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| scratch("drives"));
    let commands = std::fs::read(source.with_extension("drive")).unwrap_or_default();
    let kept: Vec<u8> = commands
        .split_inclusive(|&byte| byte == b'\n')
        .flat_map(|line| {
            let command = line.trim_ascii_start();
            if !captures && (command.starts_with(b"capture ") || command.starts_with(b"capture\t"))
            {
                b"\n"
            } else {
                line
            }
        })
        .copied()
        .collect();
    let name = format!(
        "{}{}.drive",
        source.to_string_lossy().replace(['/', '.'], "_"),
        if captures { "-captures" } else { "" }
    );
    let path = dir.join(name);
    let partial = dir.join(format!(
        "{}.{:?}",
        path.file_name().unwrap().to_string_lossy(),
        std::thread::current().id()
    ));
    std::fs::write(&partial, kept).expect("write a drive file");
    std::fs::rename(&partial, &path).expect("move a drive file");
    path
}

/// The answers of `MIDNIGHT_DRIVE`'s commands in standard error, and the
/// rest of it.
fn split_drive(stderr: &str) -> (String, String) {
    let mut drive = String::new();
    let mut rest = String::new();
    for line in stderr.split_inclusive('\n') {
        match line.strip_prefix(DRIVE_SAID) {
            Some(answer) => drive.push_str(answer),
            None => rest.push_str(line),
        }
    }
    (drive, rest)
}

const DRIVE_SAID: &str = "midnight: drive: ";

/// A run's answers split by their first line, each with the lines after it
/// that begin with two spaces: those of `draws` (`draws: …`), those of
/// `query` and `resource` (`query …:`, `resource …:`), and the others.
fn split_answers(answers: &str) -> [String; 3] {
    let mut split: [String; 3] = Default::default();
    let mut kind = 2;
    for line in answers.split_inclusive('\n') {
        if !line.starts_with("  ") {
            kind = if line.starts_with("draws: ") || line.starts_with("draws from ") {
                0
            } else if line.starts_with("query ") || line.starts_with("resource ") {
                1
            } else {
                2
            };
        }
        split[kind].push_str(line);
    }
    split
}

/// The answers of `draws` among a run's answers.
fn draws_answers(answers: &str) -> String {
    split_answers(answers)[0].clone()
}

/// The answers of `query` and `resource` among a run's answers.
fn query_answers(answers: &str) -> String {
    split_answers(answers)[1].clone()
}

/// A run's answers but those of `draws`, `query` and `resource`.
fn other_answers(answers: &str) -> String {
    split_answers(answers)[2].clone()
}

/// The `.12am` files directly inside `dir`, sorted. Empty if it is missing.
fn programs(dir: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "12am"))
        .collect();
    files.sort();
    files
}

/// A fresh directory for the executables of one test function.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("midnight-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch directory");
    dir
}

/// The number of cores, or 4 when it is not known.
fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// Locks `mutex`, also after a test panicked while holding it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The number of slots taken: of child processes the tests run at once
/// through `slot`, which is at most `cores()`.
static SLOTS_TAKEN: Mutex<usize> = Mutex::new(0);
static SLOT_FREED: Condvar = Condvar::new();

/// One of the `cores()` slots for a child process, shared by every test;
/// it is given back when dropped.
struct Slot;

/// Waits for a free slot and takes it. A test holds at most one slot at a
/// time, and waits for nothing else while it holds one but the child it
/// runs.
fn slot() -> Slot {
    let mut taken = lock(&SLOTS_TAKEN);
    while *taken >= cores() {
        taken = SLOT_FREED
            .wait(taken)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
    }
    *taken += 1;
    Slot
}

impl Drop for Slot {
    fn drop(&mut self) {
        *lock(&SLOTS_TAKEN) -= 1;
        SLOT_FREED.notify_one();
    }
}

/// Runs `command` to its end in a slot, and returns what it wrote.
fn output_of(command: &mut Command) -> std::io::Result<Output> {
    let _slot = slot();
    command.output()
}

/// Runs `job` on every item across the available cores and returns the
/// failures in input order.
fn for_each_parallel<T: Sync>(
    items: &[T],
    job: impl Fn(&T) -> Result<(), String> + Sync,
) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let workers = cores();
    std::thread::scope(|scope| {
        for _ in 0..workers.min(items.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    if let Err(message) = job(item) {
                        failures.lock().unwrap().push((index, message));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    failures.into_iter().map(|(_, message)| message).collect()
}

fn report(kind: &str, total: usize, failures: Vec<String>) {
    if !failures.is_empty() {
        panic!(
            "{} of {total} {kind} failed:\n\n{}",
            failures.len(),
            failures.join("\n\n")
        );
    }
}

fn build(source: &Path, exe: &Path, mode: Mode) -> Result<(), String> {
    let mut command = midnight();
    command.arg("build").arg(source).arg("-o").arg(exe);
    if mode == Mode::Debug {
        command.arg("--debug");
    }
    command.env("MIDNIGHT_CFLAGS", STRICT_CFLAGS);
    let output = output_of(&mut command).expect("run midnight");
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{} ({mode:?}): build failed\n{}",
            source.display(),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

fn exe_path(dir: &Path, source: &Path, mode: Mode) -> PathBuf {
    let stem = source.file_stem().unwrap().to_string_lossy();
    dir.join(format!("{stem}-{mode:?}"))
}

/// The executables `build` made for the tests that hold a `Builds`: one
/// for each source and mode, in one directory, which is removed when the
/// last of those tests ends.
struct BuildTable {
    users: usize,
    dir: Option<PathBuf>,
    builds: BTreeMap<(PathBuf, Mode), Arc<SharedBuild>>,
}

/// Where a shared executable goes, and the result of `build` once made.
struct SharedBuild {
    exe: PathBuf,
    built: OnceLock<Result<(), String>>,
}

static BUILD_TABLE: Mutex<BuildTable> = Mutex::new(BuildTable {
    users: 0,
    dir: None,
    builds: BTreeMap::new(),
});

/// A test's hold on the build table.
struct Builds {
    dir: PathBuf,
}

impl Builds {
    fn enter() -> Builds {
        let mut table = lock(&BUILD_TABLE);
        table.users += 1;
        let dir = table
            .dir
            .get_or_insert_with(|| {
                std::path::absolute(scratch("builds")).expect("an absolute path")
            })
            .clone();
        Builds { dir }
    }

    /// The absolute path of the executable `build` makes of `source` in
    /// `mode`, or its error. The first test to ask builds it, and any other
    /// that asks meanwhile waits for that build. `source` is a program of
    /// the repository, which no test changes.
    fn exe(&self, source: &Path, mode: Mode) -> Result<PathBuf, String> {
        assert!(
            source.is_relative(),
            "{}: only the repository's programs are shared",
            source.display()
        );
        let shared = {
            let mut table = lock(&BUILD_TABLE);
            let number = table.builds.len();
            let stem = source.file_stem().unwrap().to_string_lossy();
            let exe = self.dir.join(format!("{number}-{stem}-{mode:?}"));
            table
                .builds
                .entry((source.to_path_buf(), mode))
                .or_insert_with(|| {
                    Arc::new(SharedBuild {
                        exe,
                        built: OnceLock::new(),
                    })
                })
                .clone()
        };
        shared
            .built
            .get_or_init(|| build(source, &shared.exe, mode))
            .clone()
            .map(|()| shared.exe.clone())
    }
}

impl Drop for Builds {
    fn drop(&mut self) {
        let mut table = lock(&BUILD_TABLE);
        table.users -= 1;
        if table.users == 0 {
            table.builds.clear();
            if let Some(dir) = table.dir.take() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Compares `actual` with the contents of `expected_path`, or writes it
/// there when updating.
fn expect(expected_path: &Path, actual: &str, what: &str) -> Result<(), String> {
    if update_expect() {
        std::fs::write(expected_path, actual).expect("write expected file");
        return Ok(());
    }
    let expected = std::fs::read_to_string(expected_path)
        .map_err(|error| format!("can't read {}: {error}", expected_path.display()))?;
    if expected == actual {
        Ok(())
    } else {
        Err(format!(
            "{what} differs from {}\n--- expected\n{expected}--- actual\n{actual}---",
            expected_path.display()
        ))
    }
}

/// Builds and runs a program that must succeed, in one mode.
fn run_ok(builds: &Builds, source: &Path, mode: Mode) -> Result<(), String> {
    let exe = builds.exe(source, mode)?;
    let run = run_within(&mut on_cpu(&exe, source), RUN_LIMIT);
    let label = format!("{} ({mode:?})", source.display());
    if run.status != Some(0) {
        return Err(format!(
            "{label}: exited with {:?}{}\n--- stdout\n{}--- stderr\n{}",
            run.status,
            if run.timed_out {
                " (still running)"
            } else {
                ""
            },
            run.stdout,
            run.stderr
        ));
    }
    if !run.stderr.is_empty() {
        return Err(format!("{label}: wrote to standard error\n{}", run.stderr));
    }
    // Only the release run may write the expected file; debug must match it.
    let out_path = source.with_extension("out");
    if update_expect() && mode == Mode::Debug {
        return Ok(());
    }
    expect(&out_path, &run.stdout, "standard output")
        .map_err(|message| format!("{label}: {message}"))
}

fn run_ok_all(sources: &[PathBuf]) {
    let builds = Builds::enter();
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let failures = for_each_parallel(&jobs, |(source, mode)| run_ok(&builds, source, *mode));
    report("runs", jobs.len(), failures);
}

#[test]
fn run_programs() {
    run_ok_all(&programs("tests/run"));
}

/// The examples that have an expected output.
fn examples() -> Vec<PathBuf> {
    programs("examples")
        .into_iter()
        .filter(|path| path.file_name().is_some_and(|name| name != "bench.12am"))
        .collect()
}

#[test]
fn example_programs() {
    run_ok_all(&examples());
}

/// Every program of `tests/run` and `examples` with a `NAME.draws` file,
/// run headless with no device in both build modes, answers its `draws`
/// commands with exactly the lines of that file. With `UPDATE_EXPECT=1`
/// the release run writes the file; no other test does.
#[test]
fn draws_match_expected() {
    answers_match_expected("draws", draws_answers, "the answers of `draws`");
}

/// Every program of `tests/run` and `examples` with a `NAME.queries` file,
/// run headless with its `NAME.drive` and no device, in both build modes,
/// gives exactly those answers of `query` and `resource`.
#[test]
fn queries_match_expected() {
    answers_match_expected(
        "queries",
        query_answers,
        "the answers of `query` and `resource`",
    );
}

/// Runs every program of `tests/run` and `examples` with a file of
/// `extension` in both modes and requires `pick` of its answers to be that
/// file's text; `UPDATE_EXPECT=1` rewrites it from the release run.
fn answers_match_expected(extension: &str, pick: fn(&str) -> String, what: &str) {
    let sources: Vec<PathBuf> = programs("tests/run")
        .into_iter()
        .chain(examples())
        .filter(|source| source.with_extension(extension).exists())
        .collect();
    assert!(
        !sources.is_empty(),
        "no program with a .{extension} file under tests/run and examples of the working directory"
    );
    let builds = Builds::enter();
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        let label = format!("{} ({mode:?})", source.display());
        let exe = builds.exe(source, *mode)?;
        let run = run_within(&mut on_cpu(&exe, source), RUN_LIMIT);
        if run.status != Some(0) || !run.stderr.is_empty() {
            return Err(format!(
                "{label}: exited with {:?}\n--- answers\n{}--- stderr\n{}---",
                run.status, run.drive, run.stderr
            ));
        }
        if update_expect() && *mode == Mode::Debug {
            return Ok(());
        }
        expect(&source.with_extension(extension), &pick(&run.drive), what)
            .map_err(|message| format!("{label}: {message}"))
    });
    report(
        &format!("runs with .{extension} files"),
        jobs.len(),
        failures,
    );
}

#[test]
fn benchmarks_compile() {
    let mut sources = vec![PathBuf::from("examples/bench.12am")];
    sources.extend(programs("bench"));
    sources.retain(|path| path.exists());
    let dir = scratch("bench");
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        build(source, &exe_path(&dir, source, *mode), *mode)
    });
    let _ = std::fs::remove_dir_all(&dir);
    report("benchmark builds", jobs.len(), failures);
}

#[test]
fn fail_programs() {
    let sources = programs("tests/fail");
    let failures = for_each_parallel(&sources, |source| {
        let output = output_of(midnight().arg("check").arg(source)).expect("run midnight");
        if output.status.code() != Some(1) {
            return Err(format!(
                "{}: `midnight check` exited with {:?}, expected 1\n{}",
                source.display(),
                output.status,
                text(&output.stderr)
            ));
        }
        expect(
            &source.with_extension("err"),
            &text(&output.stderr),
            "diagnostics",
        )
        .map_err(|message| format!("{}: {message}", source.display()))
    });
    report("failing programs", sources.len(), failures);
}

#[test]
fn plan_programs() {
    let sources = programs("tests/plan");
    let failures = for_each_parallel(&sources, |source| {
        let output = output_of(midnight().arg("plan").arg(source)).expect("run midnight");
        if output.status.code() != Some(0) || !output.stderr.is_empty() {
            return Err(format!(
                "{}: `midnight plan` exited with {:?}, expected 0 and no diagnostics\n{}",
                source.display(),
                output.status,
                text(&output.stderr)
            ));
        }
        expect(
            &source.with_extension("plan"),
            &text(&output.stdout),
            "plan",
        )
        .map_err(|message| format!("{}: {message}", source.display()))
    });
    report("plans", sources.len(), failures);
}

#[test]
fn loops_programs() {
    let sources = programs("tests/loops");
    let failures = for_each_parallel(&sources, |source| {
        let output = output_of(midnight().arg("loops").arg(source)).expect("run midnight");
        if output.status.code() != Some(0) || !output.stderr.is_empty() {
            return Err(format!(
                "{}: `midnight loops` exited with {:?}, expected 0 and no diagnostics\n{}",
                source.display(),
                output.status,
                text(&output.stderr)
            ));
        }
        expect(
            &source.with_extension("loops"),
            &text(&output.stdout),
            "loops",
        )
        .map_err(|message| format!("{}: {message}", source.display()))
    });
    report("loops", sources.len(), failures);
}

/// The lines of a diagnostic's text that its JSON form must give: each
/// `error:` and `note:` line, each `-->` line, and the width and label of
/// each primary marker.
fn diagnostic_skeleton_of_text(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if line.starts_with("error: ") || line.starts_with("note: ") {
            out.push(line.to_string());
        } else if let Some(place) = trimmed.strip_prefix("--> ") {
            out.push(format!("--> {place}"));
        } else if let Some(rest) = trimmed.strip_prefix("| ") {
            let marked = rest.trim_start();
            let width = marked.chars().take_while(|&c| c == '^').count();
            if width > 0 {
                out.push(format!("mark: {width}"));
                if let Some(label) = marked[width..].strip_prefix(' ') {
                    out.push(format!("label: {label}"));
                }
            }
        }
    }
    out
}

/// The 1-based line and column, in characters, of a byte offset.
fn line_column(text: &str, byte: usize) -> (usize, usize) {
    let before = &text[..byte];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].chars().count() + 1)
}

/// Checks a `start` or `end` against the file it names, and returns its
/// line and column.
fn json_position(position: &json_lines::Value, text: &str) -> Result<(usize, usize), String> {
    let (line, column, byte) = (
        position.int("line")? as usize,
        position.int("column")? as usize,
        position.int("byte")? as usize,
    );
    if byte > text.len() || line_column(text, byte) != (line, column) {
        return Err(format!(
            "{} does not agree with its byte in the file",
            position.text()
        ));
    }
    Ok((line, column))
}

/// The skeleton of [`diagnostic_skeleton_of_text`] made from JSON lines.
fn diagnostic_skeleton_of_json(lines: &[json_lines::Value]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let read = |name: &str| std::fs::read_to_string(name).map_err(|e| format!("{name}: {e}"));
    let mut errors = 0;
    let mut totals = None;
    for line in lines {
        match line.kind() {
            "error" if totals.is_none() => {
                errors += 1;
                let file = line.str("file")?;
                let text = read(file)?;
                let (start_line, start_column) = json_position(line.get("start").unwrap(), &text)?;
                let (end_line, end_column) = json_position(line.get("end").unwrap(), &text)?;
                out.push(format!("error: {}", line.str("message")?));
                out.push(format!("--> {file}:{start_line}:{start_column}"));
                let width = if end_line == start_line {
                    end_column - start_column
                } else {
                    let line_text = text.lines().nth(start_line - 1).unwrap_or("");
                    (line_text.chars().count() + 1).saturating_sub(start_column)
                };
                out.push(format!("mark: {}", width.max(1)));
                if let Some(label) = line.get("label") {
                    out.push(format!("label: {}", label.as_str().ok_or("a label")?));
                }
                for note in line.array("notes")? {
                    let file = note.str("file")?;
                    let text = read(file)?;
                    let (line, column) = json_position(note.get("start").unwrap(), &text)?;
                    json_position(note.get("end").unwrap(), &text)?;
                    out.push(format!("note: {}", note.str("message")?));
                    out.push(format!("--> {file}:{line}:{column}"));
                }
            }
            "errors" if totals.is_none() => totals = Some((line.int("count")?, line.int("shown")?)),
            _ => return Err(format!("unexpected line {}", line.text())),
        }
    }
    let (count, shown) = totals.ok_or("no `errors` line")?;
    if shown != errors || shown != count.min(20) {
        return Err(format!(
            "{errors} errors, but count {count} and shown {shown}"
        ));
    }
    if count > shown {
        let hidden = count - shown;
        let noun = if hidden == 1 { "error" } else { "errors" };
        out.push(format!("note: {hidden} more {noun} not shown"));
    }
    Ok(out)
}

/// Runs `midnight ARGS --format json` and returns its standard output and
/// standard error.
fn midnight_json(args: &[&OsStr], status: i32) -> Result<(String, String), String> {
    let output = output_of(midnight().args(args).args(["--format", "json"])).expect("run midnight");
    if output.status.code() != Some(status) {
        return Err(format!(
            "`midnight {}` exited with {:?}, expected {status}\n{}",
            args.join(OsStr::new(" ")).to_string_lossy(),
            output.status,
            text(&output.stderr)
        ));
    }
    Ok((text(&output.stdout), text(&output.stderr)))
}

#[test]
fn fail_programs_in_json() {
    let sources = programs("tests/fail");
    let failures = for_each_parallel(&sources, |source| {
        let label = |message: String| format!("{}: {message}", source.display());
        let (stdout, stderr) =
            midnight_json(&[OsStr::new("check"), source.as_os_str()], 1).map_err(label)?;
        if !stdout.is_empty() {
            return Err(label(format!("wrote to standard output\n{stdout}")));
        }
        let lines = json_lines::parse_form(&stderr).map_err(label)?;
        let actual = diagnostic_skeleton_of_json(&lines).map_err(label)?;
        let expected_text = std::fs::read_to_string(source.with_extension("err")).unwrap();
        let expected = diagnostic_skeleton_of_text(&expected_text);
        if actual != expected {
            return Err(label(format!(
                "the JSON says\n{}\nbut the text says\n{}",
                actual.join("\n"),
                expected.join("\n")
            )));
        }
        Ok(())
    });
    report("failing programs in JSON", sources.len(), failures);
}

/// A line of text with its runs of spaces made one space.
fn collapse_spaces(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A `transfer` line as the text of `midnight plan` gives it, its spaces
/// collapsed.
fn transfer_text(line: &json_lines::Value) -> Result<String, String> {
    if line.kind() != "transfer" {
        return Err(format!("unexpected line {}", line.text()));
    }
    let stage = |key: &str| -> Result<String, String> {
        let stage = line.get(key).ok_or(format!("no `{key}`"))?;
        if stage.get("top_level").and_then(json_lines::Value::as_bool) == Some(true) {
            return Ok("top level".to_string());
        }
        let name = stage.str("system")?;
        let strict = stage.bool("strict")?;
        let render = stage
            .get("render")
            .and_then(json_lines::Value::as_bool)
            .unwrap_or(false);
        Ok(match (strict, render) {
            (true, true) => format!("strict render {name}"),
            (false, true) => format!("render {name}"),
            (true, false) => format!("strict {name}"),
            (false, false) => name.to_string(),
        })
    };
    let mut text = format!(
        "{} {} {} -> {}",
        line.str("direction")?,
        line.str("component")?,
        stage("from")?,
        stage("to")?
    );
    if line.bool("rows")? {
        text.push_str(" rows");
    }
    if let Some(on) = line.get("on") {
        text.push_str(&format!(" on {}", on.as_str().ok_or("`on`")?));
    }
    Ok(text)
}

/// A `loop` line as the text of `midnight loops` gives it, its spaces
/// collapsed.
fn loop_text(line: &json_lines::Value) -> Result<String, String> {
    if line.kind() != "loop" {
        return Err(format!("unexpected line {}", line.text()));
    }
    let stands_in = line.get("in").ok_or("no `in`")?;
    let stands_in = if let Some(name) = stands_in.get("system") {
        let render = stands_in
            .get("render")
            .and_then(json_lines::Value::as_bool)
            .unwrap_or(false);
        let kind = match (stands_in.bool("gpu")?, stands_in.bool("strict")?, render) {
            (true, true, true) => "strict gpu render system",
            (true, false, true) => "gpu render system",
            (false, _, true) => "render system",
            (true, true, false) => "strict gpu system",
            (true, false, false) => "gpu system",
            _ => "system",
        };
        format!("{kind} {}", name.as_str().ok_or("`system`")?)
    } else if let Some(name) = stands_in.get("def") {
        format!("def {}", name.as_str().ok_or("`def`")?)
    } else if stands_in.bool("top_level")? {
        "top level".to_string()
    } else {
        return Err(format!("`in` is {}", stands_in.text()));
    };
    let names = |key: &str| -> Result<Vec<String>, String> {
        line.array(key)?
            .iter()
            .map(|name| name.as_str().map(str::to_string).ok_or(format!("`{key}`")))
            .collect()
    };
    names("with")?;
    names("without")?;
    let runs = match line.str("runs")? {
        "one_core" => {
            let rule = line.int("rule")?;
            if !(1..=7).contains(&rule) {
                return Err(format!("rule {rule}"));
            }
            format!("one core: {}", line.str("reason")?)
        }
        runs @ ("gpu" | "cores") => runs.to_string(),
        other => return Err(format!("`runs` is `{other}`")),
    };
    Ok(collapse_spaces(&format!(
        "{}:{} {stands_in} every {} {runs}",
        line.str("file")?,
        line.int("line")?,
        names("terms")?.join(", ")
    )))
}

#[test]
fn plan_and_loops_in_json() {
    let mut sources: Vec<(PathBuf, &str)> = programs("tests/plan")
        .into_iter()
        .map(|source| (source, "plan"))
        .collect();
    sources.extend(
        programs("tests/loops")
            .into_iter()
            .map(|source| (source, "loops")),
    );
    let failures = for_each_parallel(&sources, |(source, command)| {
        let label = |message: String| format!("{}: {message}", source.display());
        let (stdout, stderr) =
            midnight_json(&[OsStr::new(command), source.as_os_str()], 0).map_err(label)?;
        if !stderr.is_empty() {
            return Err(label(format!("wrote to standard error\n{stderr}")));
        }
        let lines = json_lines::parse_form(&stdout).map_err(label)?;
        let line_text = if *command == "plan" {
            transfer_text
        } else {
            loop_text
        };
        let actual: Vec<String> = lines
            .iter()
            .map(line_text)
            .collect::<Result<_, _>>()
            .map_err(label)?;
        let expected_text = std::fs::read_to_string(source.with_extension(command)).unwrap();
        let expected: Vec<String> = expected_text.lines().map(collapse_spaces).collect();
        if actual != expected {
            return Err(label(format!(
                "the JSON says\n{}\nbut the text says\n{}",
                actual.join("\n"),
                expected.join("\n")
            )));
        }
        Ok(())
    });
    report("plans and loops in JSON", sources.len(), failures);
}

/// What a `tests/json` file writes in place of the compiler's version.
const VERSION_MARK: &str = "\"version\":\"VERSION\"";

/// `tests/json/NAME.12am`: its first line, `# json: COMMAND`, names the
/// command whose JSON `NAME.json` holds exactly: `check`, `plan`,
/// `loops` or `assets`, or `run` for the standard error of a headless run
/// with its `NAME.drive` and `MIDNIGHT_FORMAT=json`.
#[test]
fn json_programs() {
    let sources = programs("tests/json");
    let dir = scratch("json");
    let version = format!("\"version\":\"{}\"", env!("CARGO_PKG_VERSION"));
    let failures = for_each_parallel(&sources, |source| {
        let label = |message: String| format!("{}: {message}", source.display());
        let program = std::fs::read_to_string(source).unwrap();
        let command = program
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("# json: "))
            .ok_or_else(|| label("no `# json: COMMAND` line".to_string()))?;
        let actual = match command {
            "check" | "plan" | "loops" | "assets" => {
                let output = output_of(
                    midnight()
                        .arg(command)
                        .arg(source)
                        .args(["--format", "json"]),
                )
                .expect("run midnight");
                let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
                match (command, stderr.is_empty()) {
                    ("check", _) if stdout.is_empty() => stderr,
                    (_, true) => stdout,
                    _ => {
                        return Err(label(format!(
                            "wrote to both streams\n--- stdout\n{stdout}--- stderr\n{stderr}"
                        )));
                    }
                }
            }
            "run" => {
                let exe = exe_path(&dir, source, Mode::Release);
                build(source, &exe, Mode::Release)?;
                let mut command = on_cpu(&exe, source);
                command
                    .env("MIDNIGHT_FORMAT", "json")
                    .env("MIDNIGHT_DRIVE", source.with_extension("drive"));
                run_within(&mut command, RUN_LIMIT).stderr
            }
            "session" => {
                let exe = exe_path(&dir, source, Mode::Release);
                build(source, &exe, Mode::Release)?;
                let mut command = in_session(&exe);
                command.env("MIDNIGHT_FORMAT", "json");
                let input = source.with_extension("drive");
                run_with_input(&mut command, RUN_LIMIT, Some(&input)).stderr
            }
            other => return Err(label(format!("unknown command `{other}`"))),
        };
        for (i, line) in actual.lines().enumerate() {
            json_lines::parse_line(line).map_err(|e| label(format!("line {}: {e}", i + 1)))?;
        }
        expect(
            &source.with_extension("json"),
            &actual.replacen(&version, VERSION_MARK, 1),
            "JSON",
        )
        .map_err(label)
    });
    let _ = std::fs::remove_dir_all(&dir);
    report("JSON programs", sources.len(), failures);
}

/// The first line of every JSON form, with this compiler's version.
fn json_first_line() -> String {
    format!(
        "{{\"kind\":\"midnight\",\"format\":3,\"version\":\"{}\"}}\n",
        env!("CARGO_PKG_VERSION")
    )
}

#[test]
fn format_takes_one_word_on_five_commands() {
    let file = "examples/move.12am";
    for args in [
        vec!["check", file, "--format", "xml"],
        vec!["check", file, "--format"],
        vec!["check", file, "--format", "json", "--format", "json"],
        vec!["check", file, "--format=json"],
        vec!["check", file, "--check"],
        vec!["assets", file, "--format", "xml"],
        vec!["tidy", file, "--format"],
        vec!["tidy", file, "--format", "xml"],
        vec!["tidy", file, "--format", "json", "--format", "text"],
        vec!["tidy", file, "--check", "--check"],
        vec!["tidy"],
        vec!["tidy", file, file],
        vec!["tidy", file, "--unknown"],
        vec!["emit-c", file, "--format", "json"],
        vec!["emit-wgsl", file, "--format", "text"],
    ] {
        let output = midnight().args(&args).output().expect("run midnight");
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(
            stderr.starts_with("midnight: ") && stderr.contains("Usage:"),
            "{args:?}: {stderr}"
        );
    }
    let usage = text(&midnight().arg("--help").output().unwrap().stdout);
    assert!(usage.contains("--format text|json"), "{usage}");
    assert!(usage.contains("midnight tidy FILE [--check]"), "{usage}");
    for command in ["check", "plan", "loops", "assets", "tidy"] {
        let output = midnight()
            .args([command, file, "--format", "text"])
            .output()
            .unwrap();
        let plain = midnight().args([command, file]).output().unwrap();
        assert_eq!(output, plain, "{command}");
    }
}

#[test]
fn compiler_messages_in_json() {
    let dir = scratch("compiler-messages");
    let first = json_first_line();
    let lines = |stderr: &str| json_lines::parse_form(stderr).unwrap();

    // A file that can't be read, from `check` and from `plan`, which writes
    // its first line to both streams.
    let (_, stderr) = midnight_json(&[OsStr::new("check"), OsStr::new("no/such.12am")], 1).unwrap();
    let line = &lines(&stderr)[0];
    assert_eq!(line.kind(), "cant_read");
    assert_eq!(line.str("file"), Ok("no/such.12am"));
    assert!(!line.str("message").unwrap().is_empty());
    let (stdout, stderr) =
        midnight_json(&[OsStr::new("plan"), OsStr::new("no/such.12am")], 1).unwrap();
    assert_eq!(stdout, first);
    assert_eq!(lines(&stderr)[0].kind(), "cant_read");
    let (stdout, stderr) = midnight_json(
        &[
            OsStr::new("loops"),
            OsStr::new("tests/fail/args_builtin_count.12am"),
        ],
        1,
    )
    .unwrap();
    assert_eq!(stdout, first);
    assert_eq!(lines(&stderr)[0].kind(), "error");

    // A check with no error writes the first line alone.
    let (stdout, stderr) =
        midnight_json(&[OsStr::new("check"), OsStr::new("examples/move.12am")], 0).unwrap();
    assert_eq!((stdout.as_str(), stderr.as_str()), ("", first.as_str()));

    // A C compiler that fails, and one that does not start.
    let out = dir.join("move");
    let build = |cc: &str| {
        midnight()
            .args(["build", "examples/move.12am", "--format", "json", "-o"])
            .arg(&out)
            .env("MIDNIGHT_CC", cc)
            .output()
            .unwrap()
    };
    let output = build("false");
    assert_eq!(output.status.code(), Some(1));
    let line = &lines(&text(&output.stderr))[0];
    assert_eq!(line.kind(), "c_compiler");
    assert_eq!(
        (line.str("compiler"), line.int("status")),
        (Ok("false"), Ok(1))
    );
    assert_eq!(line.str("output"), Ok(""));
    let kept = line.str("kept").unwrap();
    assert!(
        kept.ends_with("program.c") && Path::new(kept).exists(),
        "{kept}"
    );
    let _ = std::fs::remove_dir_all(Path::new(kept).parent().unwrap());
    let output = build("/no/such/cc");
    let line = &lines(&text(&output.stderr))[0];
    assert_eq!(line.kind(), "c_compiler");
    assert!(line.get("status").is_none() && line.get("kept").is_none());
    assert!(!line.str("message").unwrap().is_empty());

    // A build directory that can't be made.
    let output = midnight()
        .args(["build", "examples/move.12am", "--format", "json", "-o"])
        .arg(&out)
        .env("TMPDIR", "/no/such/dir")
        .output()
        .unwrap();
    let line = &lines(&text(&output.stderr))[0];
    assert_eq!(line.kind(), "build_directory");
    assert_eq!(line.str("directory"), Ok("/no/such/dir"));
    assert!(line.str("message").is_ok());

    // Flags that are not set: a program with a GPU system, and one with a
    // window, built with `false` as the C compiler.
    for (source, affects, variables) in [
        (
            "tests/run/gpu_transfers.12am",
            "gpu_systems",
            vec!["MIDNIGHT_GPU_FLAGS"],
        ),
        (
            "examples/flock.12am",
            "window",
            vec!["MIDNIGHT_GPU_FLAGS", "MIDNIGHT_WINDOW_FLAGS"],
        ),
    ] {
        let output = midnight()
            .args(["build", source, "--format", "json", "-o"])
            .arg(&out)
            .env("MIDNIGHT_CC", "false")
            .env_remove("MIDNIGHT_GPU_FLAGS")
            .env_remove("MIDNIGHT_WINDOW_FLAGS")
            .output()
            .unwrap();
        let found = lines(&text(&output.stderr));
        let line = found
            .iter()
            .find(|line| line.kind() == "no_flags" && line.str("affects") == Ok(affects))
            .unwrap_or_else(|| panic!("{source}: no `no_flags` line for {affects}"));
        assert_eq!(line.str("affects"), Ok(affects), "{source}");
        let named: Vec<&str> = line
            .array("variables")
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(named, variables, "{source}");
        assert!(line.str("message").unwrap().contains("not set"), "{source}");
        let kept = found.iter().find_map(|line| line.get("kept")?.as_str());
        if let Some(kept) = kept {
            let _ = std::fs::remove_dir_all(Path::new(kept).parent().unwrap());
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn panic_programs() {
    let sources = programs("tests/panic");
    let builds = Builds::enter();
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        let exe = builds.exe(source, *mode)?;
        let run = run_within(&mut on_cpu(&exe, source), PANIC_LIMIT);
        let label = format!("{} ({mode:?})", source.display());
        if run.timed_out {
            return Err(format!(
                "{label}: still running after {} s\n--- stderr\n{}",
                PANIC_LIMIT.as_secs(),
                run.stderr
            ));
        }
        if run.status != Some(1) {
            return Err(format!(
                "{label}: exited with {:?}, expected 1\n--- stderr\n{}",
                run.status, run.stderr
            ));
        }
        if update_expect() && *mode == Mode::Debug {
            return Ok(());
        }
        expect(&source.with_extension("err"), &run.stderr, "standard error")
            .map_err(|message| format!("{label}: {message}"))
    });
    report("panicking programs", jobs.len(), failures);
}

#[test]
fn move_example_is_the_first_program_in_the_reference() {
    let reference = std::fs::read_to_string("docs/language.md").expect("read the reference");
    let opening = "```ruby\n";
    let start = reference.find(opening).expect("a ruby block") + opening.len();
    let end = start + reference[start..].find("```").expect("the block's end");
    let example = std::fs::read_to_string("examples/move.12am").expect("read examples/move.12am");
    assert_eq!(example, &reference[start..end]);
}

/// The program under "The plan" in the reference prints the plan shown
/// right after it.
#[test]
fn the_reference_shows_the_plan_of_its_example() {
    let reference = std::fs::read_to_string("docs/language.md").expect("read the reference");
    let section = &reference[reference.find("**The plan.**").expect("the plan's part")..];
    let block = |text: &str, opening: &str| {
        let start = text.find(opening).expect("a code block") + opening.len();
        let end = start + text[start..].find("```").expect("the block's end");
        (text[start..end].to_string(), end + 3)
    };
    let (program, after) = block(section, "```ruby\n");
    let (shown, _) = block(&section[after..], "```\n");
    let dir = scratch("reference-plan");
    let source = dir.join("example.12am");
    std::fs::write(&source, program).expect("write the example");
    let output = midnight()
        .arg("plan")
        .arg(&source)
        .output()
        .expect("run midnight");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), shown);
}

/// The component in `tests/run/layout.12am` has a `Float`, a `Float32`, an
/// `Int16`, a `UInt8`, a `Bool` and an enum: 17 bytes of fields, which the
/// largest alignment rounds up to 24.
#[test]
fn mixed_component_is_as_small_as_its_fields_allow() {
    let output = midnight()
        .args(["emit-c", "tests/run/layout.12am"])
        .output()
        .expect("run midnight");
    assert!(output.status.success(), "{}", text(&output.stderr));
    let dir = scratch("layout");
    let mut c_source = text(&output.stdout);
    c_source.push_str("\n_Static_assert(sizeof(T_Body) == 24, \"size of Body\");\n");
    std::fs::write(dir.join("layout.c"), c_source).expect("write C");
    std::fs::copy("runtime/midnight_rt.h", dir.join("midnight_rt.h")).expect("copy header");
    let cc = std::env::var("MIDNIGHT_CC").unwrap_or_else(|_| "cc".to_string());
    let compiled = Command::new(cc)
        .args(["-std=c11", "-fsyntax-only"])
        .arg(dir.join("layout.c"))
        .output()
        .expect("run the C compiler");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(compiled.status.success(), "{}", text(&compiled.stderr));
}

/// An enum variant spelled as a built-in name, declared or written after
/// `::`, gives a program no built-in declarations: its generated C is that
/// of the same program with other names for the variants.
#[test]
fn a_variant_named_like_a_built_in_gives_no_window() {
    let dir = scratch("variant-names");
    let program = "enum Shape\n  Mouse, Keyboard, Window, Key, Draw\nend\n\nputs Shape::Mouse, Shape::Key, Shape::Draw\n";
    let emit = |name: &str, body: &str| {
        let source = dir.join(format!("{name}.12am"));
        std::fs::write(&source, body).expect("write a test program");
        let output = midnight()
            .arg("emit-c")
            .arg(&source)
            .output()
            .expect("run midnight");
        assert!(output.status.success(), "{}", text(&output.stderr));
        text(&output.stdout).replace(&format!("{name}.12am"), "PROGRAM")
    };
    let named = emit("named", program);
    let renamed = emit(
        "renamed",
        &program
            .replace("Keyboard", "Qwertyui")
            .replace("Key", "Kay")
            .replace("Mouse", "Moose")
            .replace("Window", "Widget")
            .replace("Draw", "Dram"),
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!named.contains("mn_window_program"), "{named}");
    let back = renamed
        .replace("Qwertyui", "Keyboard")
        .replace("Kay", "Key")
        .replace("Moose", "Mouse")
        .replace("Widget", "Window")
        .replace("Dram", "Draw");
    assert_eq!(named, back);
}

/// Writes a line to standard error past the test harness's capture, so it
/// shows when the test passes.
fn note(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// The lines of a program that declare GPU systems.
fn gpu_system_lines(program: &str) -> impl Iterator<Item = &str> {
    program.lines().filter(|line| {
        line.starts_with("gpu system ")
            || line.starts_with("strict gpu system ")
            || line.starts_with("gpu render system ")
            || line.starts_with("strict gpu render system ")
    })
}

/// Whether the program at `source` declares a GPU system.
fn declares_gpu_system(source: &Path) -> bool {
    std::fs::read_to_string(source).is_ok_and(|program| gpu_system_lines(&program).next().is_some())
}

/// Whether every GPU system of a program that has some is strict.
fn all_strict(program: &str) -> bool {
    gpu_system_lines(program).all(|line| line.starts_with("strict "))
}

/// The tolerance a program states in a `# tolerance: T` line, if it has
/// one.
fn stated_tolerance(program: &str) -> Result<Option<f64>, String> {
    let Some(stated) = program
        .lines()
        .find_map(|line| line.strip_prefix("# tolerance:"))
    else {
        return Ok(None);
    };
    match stated.trim().parse::<f64>() {
        Ok(tolerance) if tolerance.is_finite() && tolerance > 0.0 => Ok(Some(tolerance)),
        _ => Err(format!("`# tolerance:{stated}` is not a positive number")),
    }
}

/// The reason a program states in a `# on the CPU: REASON` line, if it has
/// one: why one of its GPU blocks runs on the CPU on every device.
fn stated_cpu_reason(program: &str) -> Option<String> {
    program
        .lines()
        .find_map(|line| line.strip_prefix("# on the CPU: "))
        .map(|reason| reason.trim_end().to_string())
}

/// The `stated_cpu_reason` of the program at `source`.
fn cpu_reason_of(source: &Path) -> Option<String> {
    stated_cpu_reason(&std::fs::read_to_string(source).unwrap_or_default())
}

/// Standard error without the `info` lines that say a GPU block runs on
/// the CPU. Each must give `reason`, or, with `strict_cpu`, say that
/// `MIDNIGHT_GPU` has `strict-cpu`; with a `reason`, at least one must
/// give it.
fn cpu_runs_as_stated(
    stderr: &str,
    reason: Option<&str>,
    strict_cpu: bool,
) -> Result<String, String> {
    let mut rest = String::new();
    let mut stated = 0;
    for line in stderr.split_inclusive('\n') {
        let said = line.strip_prefix("midnight: gpu: ").map(str::trim_end);
        let Some((_, why)) = said.and_then(|said| said.split_once(" runs on the CPU: ")) else {
            rest.push_str(line);
            continue;
        };
        if strict_cpu && line.trim_end().ends_with(STRICT_REFUSED) {
            continue;
        }
        if Some(why) != reason {
            return Err(said.unwrap().to_string());
        }
        stated += 1;
    }
    match reason {
        Some(reason) if stated == 0 => {
            Err(format!("no GPU block said it runs on the CPU: {reason}"))
        }
        _ => Ok(rest),
    }
}

/// Splits a line of output at its `Float`s: the text around them, one piece
/// more than there are `Float`s, and the `Float`s. A `Float` is digits with
/// a fraction, an exponent or both, as the language prints one, with a `-`
/// in front when it is negative. Digits that continue a name or have
/// neither part are text.
fn split_floats(line: &str) -> (Vec<&str>, Vec<&str>) {
    let bytes = line.as_bytes();
    let digits = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        at
    };
    let (mut texts, mut floats) = (Vec::new(), Vec::new());
    let (mut text_start, mut at) = (0, 0);
    while at < bytes.len() {
        let start = at;
        let whole = if bytes[start] == b'-' {
            start + 1
        } else {
            start
        };
        let mut end = digits(whole);
        let in_name =
            start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
        if end == whole || in_name {
            at += 1;
            continue;
        }
        let mut float = false;
        if bytes.get(end) == Some(&b'.') && digits(end + 1) > end + 1 {
            end = digits(end + 1);
            float = true;
        }
        if bytes.get(end) == Some(&b'e') {
            let sign = matches!(bytes.get(end + 1), Some(b'+' | b'-'));
            let exponent = end + 1 + usize::from(sign);
            if digits(exponent) > exponent {
                end = digits(exponent);
                float = true;
            }
        }
        if float {
            texts.push(&line[text_start..start]);
            floats.push(&line[start..end]);
            text_start = end;
        }
        at = end;
    }
    texts.push(&line[text_start..]);
    (texts, floats)
}

/// Compares what a program printed with its expected output. With no
/// tolerance the two must be equal. With one they must have the same
/// lines, every `Float` within `tolerance * max(1, |expected|)` of the
/// expected one, and everything else equal. Returns the largest difference
/// between two `Float`s, as a multiple of `max(1, |expected|)`.
fn compare_output(expected: &str, actual: &str, tolerance: Option<f64>) -> Result<f64, String> {
    if expected == actual {
        return Ok(0.0);
    }
    let differs = |number: usize, expected: &str, actual: &str| {
        Err(format!(
            "line {number}: expected `{expected}`, got `{actual}`"
        ))
    };
    if expected.split('\n').count() != actual.split('\n').count() {
        let (expected_count, actual_count) = (expected.lines().count(), actual.lines().count());
        return Err(if expected_count == actual_count {
            "the end of the last line differs".to_string()
        } else {
            format!("{actual_count} lines, expected {expected_count}")
        });
    }
    let mut largest: f64 = 0.0;
    let lines = expected.split('\n').zip(actual.split('\n'));
    for (index, (expected, actual)) in lines.enumerate() {
        if expected == actual {
            continue;
        }
        let Some(tolerance) = tolerance else {
            return differs(index + 1, expected, actual);
        };
        let (expected_texts, expected_floats) = split_floats(expected);
        let (actual_texts, actual_floats) = split_floats(actual);
        if expected_texts != actual_texts {
            return differs(index + 1, expected, actual);
        }
        for (expected, actual) in expected_floats.iter().zip(&actual_floats) {
            let (e, a): (f64, f64) = (expected.parse().unwrap(), actual.parse().unwrap());
            let difference = (a - e).abs() / e.abs().max(1.0);
            if difference.is_nan() || difference > tolerance {
                return Err(format!(
                    "line {}: {actual} is not within {tolerance} of {expected}",
                    index + 1
                ));
            }
            largest = largest.max(difference);
        }
    }
    Ok(largest)
}

/// Compares the answers to `draws` commands with the expected ones. With
/// no tolerance the two must be equal. With one they must have the same
/// lines, and a line that draws must have the same shape and color and
/// each of the shape's numbers within `tolerance * max(1, |expected|)` of
/// the expected one; every other line must be equal. Returns the largest
/// difference between two numbers, as a multiple of `max(1, |expected|)`.
fn compare_draws(expected: &str, actual: &str, tolerance: Option<f64>) -> Result<f64, String> {
    if expected == actual {
        return Ok(0.0);
    }
    let Some(tolerance) = tolerance else {
        return Err(first_difference(expected, actual));
    };
    if expected.lines().count() != actual.lines().count() {
        return Err(format!(
            "{} lines, expected {}",
            actual.lines().count(),
            expected.lines().count()
        ));
    }
    // A line that draws: `  Draw.NAME(` and the shape's numbers, then
    // `Color(...)` or `Gradient.WAY(Color(...), Color(...))`, optionally
    // `, angle: N` on `rect`/`image`/`ellipse` or `, end_width: N` on
    // `line`, and optionally `, z: N` on any shape.
    fn parts(line: &str) -> Option<(&str, Vec<&str>, &str, bool, bool)> {
        let rest = line.strip_prefix("  Draw.")?.strip_suffix(')')?;
        let (name, rest) = rest.split_once('(')?;
        let mut at = rest.rfind("Color(")?;
        // The first color of a gradient.
        if let Some(gradient) = rest[..at].rfind("Gradient.")
            && let Some((way, first)) = rest[gradient + 9..at].split_once("(Color(")
            && matches!(way, "down" | "right" | "out")
            && first.ends_with("), ")
            && !first[..first.len() - 3].contains(')')
        {
            at = gradient;
        }
        let mut numbers: Vec<&str> = rest[..at].strip_suffix(", ")?.split(", ").collect();
        let after_color = &rest[at..];
        let (before_z, z_opt) = match after_color.split_once(", z: ") {
            Some((head, z)) => (head, Some(z)),
            None => (after_color, None),
        };
        let option = match name {
            "rect" | "image" | "ellipse" => Some(", angle: "),
            "line" => Some(", end_width: "),
            _ => None,
        };
        let split = option.and_then(|option| Some((before_z.split_once(option)?, option)));
        let (color, named) = match split {
            Some(((color, value), _)) => {
                numbers.push(value);
                (color, true)
            }
            None => (before_z, false),
        };
        if let Some(z) = z_opt {
            numbers.push(z);
        }
        Some((name, numbers, color, named, z_opt.is_some()))
    }
    let mut largest: f64 = 0.0;
    for (index, (expected, actual)) in expected.lines().zip(actual.lines()).enumerate() {
        if expected == actual {
            continue;
        }
        let differs = || format!("line {}: expected `{expected}`, got `{actual}`", index + 1);
        let (
            Some((name, numbers, color, rotated, has_z)),
            Some((actual_name, actual_numbers, actual_color, actual_rotated, actual_has_z)),
        ) = (parts(expected), parts(actual))
        else {
            return Err(differs());
        };
        if name != actual_name
            || color != actual_color
            || rotated != actual_rotated
            || has_z != actual_has_z
            || numbers.len() != actual_numbers.len()
        {
            return Err(differs());
        }
        for (expected_number, actual_number) in numbers.iter().zip(&actual_numbers) {
            if expected_number == actual_number {
                continue;
            }
            let (Ok(e), Ok(a)) = (expected_number.parse::<f64>(), actual_number.parse::<f64>())
            else {
                return Err(differs());
            };
            let difference = (a - e).abs() / e.abs().max(1.0);
            if difference.is_nan() || difference > tolerance {
                return Err(format!(
                    "line {}: {actual_number} is not within {tolerance} of {expected_number}",
                    index + 1
                ));
            }
            largest = largest.max(difference);
        }
    }
    Ok(largest)
}

/// The first line in which two texts differ, as a message.
fn first_difference(expected: &str, actual: &str) -> String {
    let mut expected_lines = expected.lines();
    let mut actual_lines = actual.lines();
    for number in 1.. {
        match (expected_lines.next(), actual_lines.next()) {
            (Some(e), Some(a)) if e == a => {}
            (None, None) => return "the end of the last line differs".to_string(),
            (e, a) => {
                return format!(
                    "line {number}: expected `{}`, got `{}`",
                    e.unwrap_or("(nothing)"),
                    a.unwrap_or("(nothing)")
                );
            }
        }
    }
    unreachable!()
}

/// What a program did when it ran on a device.
struct DeviceRun {
    status: Option<i32>,
    stdout: String,
    /// Standard error without the lines `MIDNIGHT_GPU` asks for.
    stderr: String,
    /// The device the `info` line names.
    device: String,
    /// What each `stats` line counts, tick 0 first.
    ticks: Vec<Counts>,
    /// The `stats` lines, each without `midnight: gpu: `.
    stats: String,
    /// The `info` line that says where strict blocks run, without
    /// `midnight: gpu: `.
    strict: Option<String>,
    /// The answers to the `draws` commands.
    draws: String,
    /// The answers of `query` and `resource`.
    queries: String,
}

/// What one `stats` line counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    uploads: u64,
    downloads: u64,
    rows_up: u64,
    rows_down: u64,
    submissions: u64,
    waits: u64,
}

/// Reads what a `stats` line says after `tick`, `N: U uploads, D
/// downloads, R rows up, S rows down, B submissions, W waits`: the tick and
/// the counts.
fn parse_stats(line: &str) -> Option<(usize, Counts)> {
    let (tick, counts) = line.split_once(": ")?;
    let units = [
        ("upload", ""),
        ("download", ""),
        ("row", " up"),
        ("row", " down"),
        ("submission", ""),
        ("wait", ""),
    ];
    let mut numbers = [0u64; 6];
    let mut parts = counts.split(", ");
    for ((noun, after), number) in units.iter().zip(numbers.iter_mut()) {
        let (count, words) = parts.next()?.split_once(' ')?;
        let words = words.strip_suffix(after)?;
        if words.strip_suffix('s').unwrap_or(words) != *noun {
            return None;
        }
        *number = count.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    let [uploads, downloads, rows_up, rows_down, submissions, waits] = numbers;
    let counts = Counts {
        uploads,
        downloads,
        rows_up,
        rows_down,
        submissions,
        waits,
    };
    Some((tick.parse().ok()?, counts))
}

/// The `info` line of a device that passed the strict check.
const STRICT_PASSED: &str = "strict check passed";

/// How the `info` lines end that say a strict block runs on the CPU because
/// of `strict-cpu`.
const STRICT_REFUSED: &str = ": MIDNIGHT_GPU has strict-cpu";

/// The setting of `MIDNIGHT_THREADS` that the runs on a device are
/// repeated with.
const DEVICE_THREADS: &str = "4,small";

/// Runs a compiled program with its GPU systems on `device`, asking for
/// the `info` lines and giving the further words of `MIDNIGHT_GPU` in
/// `more`, and with `MIDNIGHT_THREADS` set to `threads` when that is
/// given. Fails when the program finds no such device or runs a GPU block
/// on the CPU, unless `more` has `strict-cpu` and the block is strict, or
/// the program states the reason in `# on the CPU: REASON`; with that line,
/// a block must say it. A program with a window runs headless with its
/// commands, `capture` left out; the answers to them are not in `stderr`,
/// and those of `draws` are in `draws`.
/// The command of [`run_on_device`]: headless, `MIDNIGHT_GPU` with `info`
/// and `more`, on `device`.
fn device_command(
    exe: &Path,
    source: &Path,
    device: Device,
    more: &[&str],
    threads: Option<&str>,
) -> Command {
    let mut command = Command::new(exe);
    headless(&mut command, source, false);
    if let Some(threads) = threads {
        command.env("MIDNIGHT_THREADS", threads);
    }
    let mut words = vec!["info"];
    words.extend_from_slice(more);
    if device == Device::Software {
        words.push("software");
        command
            .env("VK_DRIVER_FILES", software_driver())
            .env_remove("VK_ADD_DRIVER_FILES");
    }
    command.env("MIDNIGHT_GPU", words.join(","));
    command
}

fn run_on_device(
    exe: &Path,
    source: &Path,
    device: Device,
    more: &[&str],
    threads: Option<&str>,
) -> Result<DeviceRun, String> {
    let output =
        output_of(&mut device_command(exe, source, device, more, threads)).expect("run program");

    let mut run = DeviceRun {
        status: output.status.code(),
        stdout: text(&output.stdout),
        stderr: String::new(),
        device: String::new(),
        ticks: Vec::new(),
        stats: String::new(),
        strict: None,
        draws: String::new(),
        queries: String::new(),
    };
    let (answers, stderr) = split_drive(&text(&output.stderr));
    run.draws = draws_answers(&answers);
    run.queries = query_answers(&answers);
    let reason = cpu_reason_of(source);
    let stderr = cpu_runs_as_stated(&stderr, reason.as_deref(), more.contains(&"strict-cpu"))?;
    for line in stderr.split_inclusive('\n') {
        let Some(said) = line.strip_prefix("midnight: gpu: ") else {
            run.stderr.push_str(line);
            continue;
        };
        let said = said.trim_end();
        if let Some(counts) = said.strip_prefix("tick ") {
            match parse_stats(counts) {
                Some((tick, counts)) if tick == run.ticks.len() => {
                    run.ticks.push(counts);
                    run.stats.push_str(said);
                    run.stats.push('\n');
                }
                _ => return Err(format!("unexpected `stats` line: {said}")),
            }
        } else if said == "no device" {
            return Err(format!("no {device:?} device").to_lowercase());
        } else if said == STRICT_PASSED || said.starts_with("strict blocks run on the CPU: ") {
            run.strict = Some(said.to_string());
        } else {
            run.device = said.to_string();
        }
    }
    if run.device.is_empty() {
        return Err(format!(
            "no `info` line\n--- stderr\n{}---",
            text(&output.stderr)
        ));
    }
    if device == Device::Software && !run.device.contains("llvmpipe") {
        return Err(format!("the device is {}, not llvmpipe", run.device));
    }
    Ok(run)
}

/// Builds a program in one mode and runs it on `device` twice: as it is,
/// and with `MIDNIGHT_GPU=rows`, which makes every row travel alone. A
/// program with a strict GPU system must pass the strict check, and runs a
/// third time with `strict-cpu`, with its strict blocks on the CPU. One
/// that `stops` must exit 1 with exactly `NAME.err`; any other must exit 0,
/// print `NAME.out` within the tolerance it states, and print nothing else
/// to standard error. The answers to `draws` must be `NAME.draws`, when it
/// exists, within the same tolerance. Returns the device and the largest
/// difference from `NAME.out` and `NAME.draws`.
fn run_gpu_program(
    builds: &Builds,
    source: &Path,
    stops: bool,
    mode: Mode,
    device: Device,
) -> Result<(String, f64), String> {
    let exe = builds.exe(source, mode)?;
    let read = |path: &Path| {
        std::fs::read_to_string(path).map_err(|error| {
            format!(
                "{}: can't read {}: {error}",
                source.display(),
                path.display()
            )
        })
    };
    let (status, expected_stderr) = if stops {
        (1, read(&source.with_extension("err"))?)
    } else {
        (0, String::new())
    };
    let program = read(source)?;
    let tolerance = if stops {
        None
    } else {
        stated_tolerance(&program).map_err(|message| format!("{}: {message}", source.display()))?
    };
    if tolerance.is_some() && all_strict(&program) {
        return Err(format!(
            "{}: every GPU system is strict, so the output must be exact: remove `# tolerance:`",
            source.display()
        ));
    }
    let out_path = source.with_extension("out");
    let expected = if stops {
        String::new()
    } else {
        read(&out_path)?
    };
    let draws_path = source.with_extension("draws");
    let expected_draws = if draws_path.exists() {
        Some(read(&draws_path)?)
    } else {
        None
    };
    let queries_path = source.with_extension("queries");
    let expected_queries = if queries_path.exists() {
        Some(read(&queries_path)?)
    } else {
        None
    };
    let strict = gpu_system_lines(&program).any(|line| line.starts_with("strict "));
    let mut runs: Vec<(&[&str], Option<&str>)> =
        vec![(&[], None), (&["rows"], None), (&[], Some(DEVICE_THREADS))];
    if strict {
        runs.push((&["strict-cpu"], None));
        runs.push((&["strict-cpu"], Some(DEVICE_THREADS)));
    }
    let mut found = (String::new(), 0.0f64);
    for (more, threads) in runs {
        let mut how = format!("{mode:?}");
        for word in more {
            how.push_str(&format!(", {word}"));
        }
        if let Some(threads) = threads {
            how.push_str(&format!(", MIDNIGHT_THREADS={threads}"));
        }
        let label = format!("{} ({how})", source.display());
        let run = run_on_device(&exe, source, device, more, threads)
            .map_err(|message| format!("{label}: {message}"))?;
        let strict_line = match more {
            _ if !strict => None,
            ["strict-cpu"] => Some(format!("strict blocks run on the CPU{STRICT_REFUSED}")),
            _ => Some(STRICT_PASSED.to_string()),
        };
        if run.strict != strict_line {
            return Err(format!(
                "{label}: the `info` line about strict blocks is {:?}, expected {strict_line:?}",
                run.strict
            ));
        }
        if run.status != Some(status) {
            return Err(format!(
                "{label}: exited with {:?}, expected {status}\n--- stdout\n{}--- stderr\n{}---",
                run.status, run.stdout, run.stderr
            ));
        }
        if run.stderr != expected_stderr {
            return Err(format!(
                "{label}: standard error differs\n--- expected\n{expected_stderr}--- actual\n{}---",
                run.stderr
            ));
        }
        found.0 = run.device;
        if let Some(expected_draws) = &expected_draws {
            match compare_draws(expected_draws, &run.draws, tolerance) {
                Ok(difference) => found.1 = found.1.max(difference),
                Err(message) => {
                    return Err(format!(
                        "{label}: the `draws` answers differ from {}: {message}\n\
                         --- expected\n{expected_draws}--- actual\n{}---",
                        draws_path.display(),
                        run.draws
                    ));
                }
            }
        }
        if let Some(expected_queries) = &expected_queries {
            match compare_output(expected_queries, &run.queries, tolerance) {
                Ok(difference) => found.1 = found.1.max(difference),
                Err(message) => {
                    return Err(format!(
                        "{label}: the answers of `query` and `resource` differ from {}: {message}\n\
                         --- expected\n{expected_queries}--- actual\n{}---",
                        queries_path.display(),
                        run.queries
                    ));
                }
            }
        }
        if stops {
            continue;
        }
        match compare_output(&expected, &run.stdout, tolerance) {
            Ok(difference) => found.1 = found.1.max(difference),
            Err(message) => {
                return Err(format!(
                    "{label}: standard output differs from {}: {message}\n\
                     --- expected\n{expected}--- actual\n{}---",
                    out_path.display(),
                    run.stdout
                ));
            }
        }
    }
    Ok(found)
}

#[test]
fn gpu_programs() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let groups = [
        (programs("tests/run"), false),
        (examples(), false),
        (programs("tests/panic"), true),
    ];
    let builds = Builds::enter();
    let mut jobs = Vec::new();
    for (sources, stops) in &groups {
        for source in sources.iter().filter(|source| declares_gpu_system(source)) {
            for mode in &MODES {
                jobs.push((source, *stops, *mode));
            }
        }
    }
    assert!(
        !jobs.is_empty(),
        "no program with a GPU system under tests/ and examples/ of the working directory"
    );
    let devices = Mutex::new(BTreeSet::new());
    let inexact = Mutex::new(BTreeSet::new());
    let failures = for_each_parallel(&jobs, |(source, stops, mode)| {
        let (name, difference) = run_gpu_program(&builds, source, *stops, *mode, device)?;
        devices.lock().unwrap().insert(name);
        if difference > 0.0 {
            inexact.lock().unwrap().insert(format!(
                "gpu_programs: {} ({mode:?}) is {difference:.6} from the expected output, within its tolerance",
                source.display()
            ));
        }
        Ok(())
    });
    report("runs on a device", jobs.len(), failures);
    let devices: Vec<String> = devices.into_inner().unwrap().into_iter().collect();
    note(&format!(
        "gpu_programs: {} builds of {} programs, each run as it is, with rows and with MIDNIGHT_THREADS={DEVICE_THREADS}, and strict ones with strict-cpu, on {}",
        jobs.len(),
        jobs.len() / MODES.len(),
        devices.join(" and ")
    ));
    for line in inexact.into_inner().unwrap() {
        note(&line);
    }
}

/// A strict block whose shader has `s32_div` and `s32_sqrt`.
const STRICT_DIVISION: &str = "\
component Body
  x: Float32
end

strict gpu system exact
  every Body do |b|
    b.x = Math.sqrt(b.x) / b.x
  end
end
";

/// The functions `s32_div` and `s32_sqrt` of a listing of shaders, each
/// once.
fn strict_helpers(wgsl: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    let mut seen = BTreeSet::new();
    for line in wgsl.lines() {
        if (line.starts_with("fn s32_div(") || line.starts_with("fn s32_sqrt("))
            && seen.insert(line)
        {
            inside = true;
        }
        if inside {
            out.push_str(line);
            out.push('\n');
            inside = line != "}";
        }
    }
    out
}

/// The `/` and `sqrt` of strict shaders give on the device exactly what the
/// CPU's give with subnormals flushed: `tests/device/strict_div_sqrt.c` runs
/// the functions `midnight emit-wgsl` prints. On hardware, `sqrt` of every
/// bit pattern and `/` of 2^28 pairs; on llvmpipe 2^24 of each. Edge values
/// and quotients next to a midpoint are among them either way.
#[test]
fn gpu_strict_div_sqrt() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let dir = scratch("gpu-strict-div-sqrt");
    let program = dir.join("division.12am");
    std::fs::write(&program, STRICT_DIVISION).expect("write a program");
    let output = midnight()
        .arg("emit-wgsl")
        .arg(&program)
        .output()
        .expect("run midnight");
    assert!(output.status.success(), "{}", text(&output.stderr));
    let helpers = strict_helpers(&text(&output.stdout));
    assert!(
        helpers.contains("fn s32_div(") && helpers.contains("fn s32_sqrt("),
        "the shader has no `s32_div` or `s32_sqrt`:\n{}",
        text(&output.stdout)
    );
    let helpers_path = dir.join("helpers.wgsl");
    std::fs::write(&helpers_path, helpers).expect("write the helpers");

    let exe = dir.join("strict_div_sqrt");
    let flags = std::env::var("MIDNIGHT_GPU_FLAGS")
        .expect("GPU mode needs MIDNIGHT_GPU_FLAGS, which the dev shell and the flake set");
    let mut args: Vec<OsString> = vec!["-std=c11".into(), "-O2".into()];
    args.extend(STRICT_CFLAGS.split_whitespace().map(OsString::from));
    args.extend(flags.split_whitespace().map(OsString::from));
    args.extend([
        "tests/device/strict_div_sqrt.c".into(),
        "-o".into(),
        exe.clone().into_os_string(),
        "-lm".into(),
    ]);
    let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
    cc(&args);

    let (stride, pairs) = match device {
        Device::Hardware => ("1", 1u64 << 28),
        Device::Software => ("256", 1u64 << 24),
    };
    let mut command = Command::new(&exe);
    command
        .arg(&helpers_path)
        .arg(stride)
        .arg(pairs.to_string());
    if device == Device::Software {
        command
            .env("VK_DRIVER_FILES", software_driver())
            .env_remove("VK_ADD_DRIVER_FILES");
    }
    let output = command.output().expect("run the check");
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = text(&output.stdout);
    assert!(
        output.status.success(),
        "strict `/` and `sqrt` on the device:\n{stdout}{}",
        text(&output.stderr)
    );
    note(&format!(
        "gpu_strict_div_sqrt: {}",
        stdout.lines().collect::<Vec<_>>().join("; ")
    ));
}

/// A strict block whose shader has `g32_sin`, `g32_cos`, `g32_tan` and
/// `g32_atan2` and all their supporting pure-`u32` helpers.
const STRICT_TRIG: &str = "\
component Body
  y: Float32
  x: Float32
end

strict gpu system exact
  every Body do |b|
    b.y = Math.sin(b.x) + Math.cos(b.x) + Math.tan(b.x) + Math.atan2(b.y, b.x)
  end
end
";

/// Every `fn g32_*` helper function of a listing of shaders, each once in
/// declaration order.
fn trig_helpers(wgsl: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    let mut seen = BTreeSet::new();
    for line in wgsl.lines() {
        if line.starts_with("fn g32_") && seen.insert(line) {
            inside = true;
        }
        if inside {
            out.push_str(line);
            out.push('\n');
            inside = line != "}";
        }
    }
    out
}

/// The pure-`u32` `sin`, `cos`, `tan` and `atan2` of GPU shaders give the
/// exact same bits on the device as on the CPU, within 0.53 ULP of the
/// 64-bit reference: all 2^32 patterns on hardware, stride-256 on llvmpipe.
#[test]
fn gpu_strict_trig() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let dir = scratch("gpu-strict-trig");
    let program = dir.join("trig.12am");
    std::fs::write(&program, STRICT_TRIG).expect("write a program");
    let output = midnight()
        .arg("emit-wgsl")
        .arg(&program)
        .output()
        .expect("run midnight");
    assert!(output.status.success(), "{}", text(&output.stderr));
    let helpers = trig_helpers(&text(&output.stdout));
    assert!(
        helpers.contains("fn g32_sin(")
            && helpers.contains("fn g32_cos(")
            && helpers.contains("fn g32_tan(")
            && helpers.contains("fn g32_atan2("),
        "the shader lacks one of the `g32_*` trig helpers:\n{}",
        text(&output.stdout)
    );
    let helpers_path = dir.join("helpers.wgsl");
    std::fs::write(&helpers_path, helpers).expect("write the helpers");

    let exe = dir.join("strict_trig");
    let flags = std::env::var("MIDNIGHT_GPU_FLAGS")
        .expect("GPU mode needs MIDNIGHT_GPU_FLAGS, which the dev shell and the flake set");
    let mut args: Vec<OsString> = vec!["-std=c11".into(), "-O2".into()];
    args.extend(STRICT_CFLAGS.split_whitespace().map(OsString::from));
    args.extend(flags.split_whitespace().map(OsString::from));
    args.extend([
        "tests/device/strict_trig.c".into(),
        "-o".into(),
        exe.clone().into_os_string(),
        "-lm".into(),
    ]);
    let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
    cc(&args);

    let mode = match device {
        Device::Hardware => "hardware",
        Device::Software => "software",
    };
    let mut command = Command::new(&exe);
    command.arg(&helpers_path).arg(mode);
    if device == Device::Software {
        command
            .env("VK_DRIVER_FILES", software_driver())
            .env_remove("VK_ADD_DRIVER_FILES");
    }
    let output = command.output().expect("run the check");
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = text(&output.stdout);
    assert!(
        output.status.success(),
        "pure-u32 trig on the device:\n{stdout}{}",
        text(&output.stderr)
    );
    note(&format!(
        "gpu_strict_trig: {}",
        stdout.lines().collect::<Vec<_>>().join("; ")
    ));
}

#[test]
fn gpu_stats_match_plan() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let source = Path::new(STATS_PROGRAM);
    let output = midnight()
        .arg("plan")
        .arg(source)
        .output()
        .expect("run midnight");
    assert!(output.status.success(), "{}", text(&output.stderr));
    let plan = text(&output.stdout);
    let mut planned = (0, 0);
    for line in plan.lines() {
        assert!(
            !line.contains("   on ") && !line.ends_with(" rows"),
            "{STATS_PROGRAM}: the plan has a transfer that is not a whole array in every tick\n{plan}"
        );
        match line.split_whitespace().next() {
            Some("upload") => planned.0 += 1,
            Some("download") => planned.1 += 1,
            _ => panic!("{STATS_PROGRAM}: unexpected line in the plan\n{plan}"),
        }
    }
    assert!(planned != (0, 0), "{STATS_PROGRAM}: the plan is empty");

    let builds = Builds::enter();
    let devices = Mutex::new(BTreeSet::new());
    let failures = for_each_parallel(&MODES, |mode| {
        let exe = builds.exe(source, *mode)?;
        for threads in [None, Some(DEVICE_THREADS)] {
            let label = match threads {
                None => format!("{STATS_PROGRAM} ({mode:?})"),
                Some(threads) => {
                    format!("{STATS_PROGRAM} ({mode:?}, MIDNIGHT_THREADS={threads})")
                }
            };
            let run = run_on_device(&exe, source, device, &["stats"], threads)
                .map_err(|message| format!("{label}: {message}"))?;
            if run.status != Some(0) || run.ticks.len() < 3 {
                return Err(format!(
                    "{label}: exited with {:?} after {} ticks\n--- stderr\n{}---",
                    run.status,
                    run.ticks.len(),
                    run.stderr
                ));
            }
            // The last line also counts the top-level code after the loop.
            let last = run.ticks.len() - 1;
            for (tick, counts) in run.ticks.iter().enumerate().take(last).skip(1) {
                if (counts.uploads, counts.downloads) != planned {
                    return Err(format!(
                        "{label}: tick {tick} made {} uploads and {} downloads; \
                         the plan lists {} and {}\n{plan}",
                        counts.uploads, counts.downloads, planned.0, planned.1
                    ));
                }
                if (counts.rows_up, counts.rows_down) != (0, 0) {
                    return Err(format!(
                        "{label}: tick {tick} moved {} rows up and {} rows down; \
                         the plan has no `rows` line\n{plan}",
                        counts.rows_up, counts.rows_down
                    ));
                }
            }
            devices.lock().unwrap().insert(run.device);
        }
        Ok(())
    });
    report("runs with stats", MODES.len(), failures);
    let devices: Vec<String> = devices.into_inner().unwrap().into_iter().collect();
    note(&format!(
        "gpu_stats_match_plan: uploads {} and downloads {} in every tick but the first and the last on {}",
        planned.0,
        planned.1,
        devices.join(" and ")
    ));
}

/// The programs of `tests/run` and `examples` that have a `NAME.stats` file.
fn stats_programs() -> Vec<PathBuf> {
    let mut sources = programs("tests/run");
    sources.extend(programs("examples"));
    sources
        .into_iter()
        .filter(|source| source.with_extension("stats").exists())
        .collect()
}

/// Light makes no uploads of its own: `tests/run/light_stats.12am`, whose
/// light systems each have a layer no other system has, run on the device
/// with its captures, gives the `stats` lines of the same program with its
/// `blend:` clauses removed, in both build modes. A light system between
/// two systems of the same view state makes the uploads of the spans it
/// splits: `tests/run/light_split.12am`, run so, gives the lines of
/// `light_split.captured.stats`, two uploads a frame more than without its
/// `blend:` clause, and nothing else.
#[test]
fn light_stats() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let dir = scratch("light-stats");
    // A copy of `source` with its `blend:` clauses removed, and its
    // commands.
    let without_blend = |source: &Path| -> PathBuf {
        let written = std::fs::read_to_string(source).unwrap();
        let plain = written.replace(", blend: Blend::Add", "");
        assert!(plain != written && !plain.contains(", blend:"));
        let stem = source.file_stem().unwrap().to_string_lossy();
        let copy = dir.join(format!("{stem}_over.12am"));
        std::fs::write(&copy, plain).unwrap();
        std::fs::copy(source.with_extension("drive"), copy.with_extension("drive")).unwrap();
        copy
    };
    let run = |source: &Path, mode: Mode| -> Result<String, String> {
        let exe = std::path::absolute(exe_path(&dir, source, mode)).unwrap();
        let mut build = midnight();
        build.arg("build").arg(source).arg("-o").arg(&exe);
        if mode == Mode::Debug {
            build.arg("--debug");
        }
        let built = build.output().expect("build the program");
        if !built.status.success() {
            return Err(format!("{}: {}", source.display(), text(&built.stderr)));
        }
        let captures = dir.join(format!(
            "{}-{mode:?}-captures",
            source.file_stem().unwrap().to_string_lossy()
        ));
        std::fs::create_dir_all(&captures).unwrap();
        let mut command = Command::new(&exe);
        headless(&mut command, source, true);
        command.current_dir(&captures);
        let mut words = vec!["info", "stats"];
        if device == Device::Software {
            words.push("software");
            command
                .env("VK_DRIVER_FILES", software_driver())
                .env_remove("VK_ADD_DRIVER_FILES");
        }
        command.env("MIDNIGHT_GPU", words.join(","));
        let output = command.output().expect("run program");
        let stderr = text(&output.stderr);
        if output.status.code() != Some(0) {
            return Err(format!(
                "{}: exited with {:?}\n{stderr}",
                source.display(),
                output.status
            ));
        }
        let shots = std::fs::read_dir(&captures).unwrap().count();
        if shots != 3 {
            return Err(format!("{}: {shots} captures, not 3", source.display()));
        }
        Ok(stderr
            .lines()
            .filter_map(|line| line.strip_prefix("midnight: gpu: "))
            .filter(|line| line.starts_with("tick "))
            .map(|line| format!("{line}\n"))
            .collect())
    };
    let stats = Path::new("tests/run/light_stats.12am");
    let split = Path::new("tests/run/light_split.12am");
    let stats_over = without_blend(stats);
    let split_over = without_blend(split);
    let expected = std::fs::read_to_string(split.with_extension("captured.stats")).unwrap();
    // The uploads of each line, and the line with them taken out.
    let uploads = |lines: &str| -> Vec<(u64, String)> {
        lines
            .lines()
            .map(|line| {
                let (tick, rest) = line.split_once(": ").unwrap();
                let (count, rest) = rest.split_once(' ').unwrap();
                let rest = rest.split_once(", ").unwrap().1;
                (count.parse().unwrap(), format!("{tick}: {rest}"))
            })
            .collect()
    };
    for mode in MODES {
        let with = run(stats, mode).unwrap();
        let over = run(&stats_over, mode).unwrap();
        assert!(with.lines().count() == 4, "{mode:?}: {with}");
        assert_eq!(
            with, over,
            "{mode:?}: the `stats` lines with light and without `blend:`"
        );
        let lit = run(split, mode).unwrap();
        assert_eq!(lit, expected, "{mode:?}: {}", split.display());
        let laid = uploads(&run(&split_over, mode).unwrap());
        let lit = uploads(&lit);
        assert_eq!(lit.len(), laid.len());
        for (frame, ((lit_n, lit_rest), (laid_n, laid_rest))) in lit.iter().zip(&laid).enumerate() {
            assert_eq!(lit_rest, laid_rest, "{mode:?}");
            let more = if frame < 3 { 2 } else { 0 };
            assert_eq!(*lit_n, laid_n + more, "{mode:?}: tick {frame}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    note(&format!("light_stats: on {device:?}"));
}

/// Rendering a frame with text makes the uploads the frame makes without
/// it: `tests/run/text_stats.12am`, run on the device with its captures,
/// gives the `stats` lines of `text_stats_shapes`, the same program with
/// every `Draw.text` taken out.
#[test]
fn text_stats() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let dir = scratch("text-stats");
    let builds = Builds::enter();
    let run = |source: &Path, mode: Mode| -> Result<String, String> {
        let exe = builds.exe(source, mode)?;
        let captures = dir.join(format!(
            "{}-{mode:?}-captures",
            source.file_stem().unwrap().to_string_lossy()
        ));
        std::fs::create_dir_all(&captures).unwrap();
        let mut command = Command::new(&exe);
        headless(&mut command, source, true);
        command.current_dir(&captures);
        let mut words = vec!["info", "stats"];
        if device == Device::Software {
            words.push("software");
            command
                .env("VK_DRIVER_FILES", software_driver())
                .env_remove("VK_ADD_DRIVER_FILES");
        }
        command.env("MIDNIGHT_GPU", words.join(","));
        let output = command.output().expect("run program");
        let stderr = text(&output.stderr);
        if output.status.code() != Some(0) {
            return Err(format!(
                "{}: exited with {:?}\n{stderr}",
                source.display(),
                output.status
            ));
        }
        let shots = std::fs::read_dir(&captures).unwrap().count();
        if shots != 3 {
            return Err(format!("{}: {shots} captures, not 3", source.display()));
        }
        Ok(stderr
            .lines()
            .filter_map(|line| line.strip_prefix("midnight: gpu: tick "))
            .map(|line| format!("{line}\n"))
            .collect())
    };
    let text = Path::new("tests/run/text_stats.12am");
    let shapes = Path::new("tests/run/text_stats_shapes.12am");
    for mode in MODES {
        let with = run(text, mode).unwrap();
        let without = run(shapes, mode).unwrap();
        assert!(with.lines().count() == 4, "{mode:?}: {with}");
        assert_eq!(
            with, without,
            "{mode:?}: the `stats` lines with text and without"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
    note(&format!("text_stats: on {device:?}"));
}

/// Rendering a frame with images makes the uploads the frame makes without
/// them: `tests/run/image_stats.12am`, run on the device with its captures,
/// gives the `stats` lines of `image_stats_shapes`, the same program with
/// every `Draw.image` taken out.
#[test]
fn image_stats() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let dir = scratch("image-stats");
    let builds = Builds::enter();
    let run = |source: &Path, mode: Mode| -> Result<String, String> {
        let expected_shots = std::fs::read_to_string(source.with_extension("drive"))
            .unwrap_or_default()
            .lines()
            .filter(|line| {
                let t = line.trim_start();
                t.starts_with("capture ") || t.starts_with("capture\t")
            })
            .count();
        let exe = builds.exe(source, mode)?;
        let captures = dir.join(format!(
            "{}-{mode:?}-captures",
            source.file_stem().unwrap().to_string_lossy()
        ));
        std::fs::create_dir_all(&captures).unwrap();
        let mut command = Command::new(&exe);
        headless(&mut command, source, true);
        command.current_dir(&captures);
        let mut words = vec!["info", "stats"];
        if device == Device::Software {
            words.push("software");
            command
                .env("VK_DRIVER_FILES", software_driver())
                .env_remove("VK_ADD_DRIVER_FILES");
        }
        command.env("MIDNIGHT_GPU", words.join(","));
        let output = command.output().expect("run program");
        let stderr = text(&output.stderr);
        if output.status.code() != Some(0) {
            return Err(format!(
                "{}: exited with {:?}\n{stderr}",
                source.display(),
                output.status
            ));
        }
        let shots = std::fs::read_dir(&captures).unwrap().count();
        if shots == 0 || shots != expected_shots {
            return Err(format!(
                "{}: {shots} captures, expected {expected_shots}",
                source.display()
            ));
        }
        Ok(stderr
            .lines()
            .filter_map(|line| line.strip_prefix("midnight: gpu: tick "))
            .map(|line| format!("{line}\n"))
            .collect())
    };
    let images = Path::new("tests/run/image_stats.12am");
    let shapes = Path::new("tests/run/image_stats_shapes.12am");
    for mode in MODES {
        let with = run(images, mode).unwrap();
        let without = run(shapes, mode).unwrap();
        assert!(!with.is_empty(), "{mode:?}: no `stats` lines");
        assert_eq!(
            with, without,
            "{mode:?}: the `stats` lines with images and without"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
    note(&format!("image_stats: on {device:?}"));
}

#[test]
fn gpu_stats_match_expected() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let sources = stats_programs();
    assert!(
        !sources.is_empty(),
        "no program with a .stats file under tests/run or examples of the working directory"
    );
    let builds = Builds::enter();
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let devices: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        let exe = builds.exe(source, *mode)?;
        let threads = format!(", MIDNIGHT_THREADS={DEVICE_THREADS}");
        let runs = [
            (vec!["stats"], "stats", "", None),
            (vec!["stats", "rows"], "rows.stats", ", rows", None),
            (
                vec!["stats"],
                "stats",
                threads.as_str(),
                Some(DEVICE_THREADS),
            ),
        ];
        for (words, extension, how, threads) in runs {
            let expected = source.with_extension(extension);
            if !expected.exists() {
                continue;
            }
            let label = format!("{} ({mode:?}{how})", source.display());
            let run = run_on_device(&exe, source, device, &words, threads)
                .map_err(|message| format!("{label}: {message}"))?;
            if run.status != Some(0) || !run.stderr.is_empty() {
                return Err(format!(
                    "{label}: exited with {:?}\n--- stderr\n{}---",
                    run.status, run.stderr
                ));
            }
            devices.lock().unwrap().insert(run.device);
            // The device, strict and `stats` lines say the same in JSON.
            if words.len() == 1 && threads.is_none() {
                let mut command = device_command(&exe, source, device, &words, None);
                run_both_forms(&mut command, RUN_LIMIT)
                    .map_err(|message| format!("{label}: {message}"))?;
            }
            // Only the release run may write the expected file; debug must
            // match it.
            if update_expect() && *mode == Mode::Debug {
                continue;
            }
            expect(&expected, &run.stats, "the `stats` lines")
                .map_err(|message| format!("{label}: {message}"))?;
        }
        Ok(())
    });
    report("runs with stats", jobs.len(), failures);
    let devices: Vec<String> = devices.into_inner().unwrap().into_iter().collect();
    note(&format!(
        "gpu_stats_match_expected: {} runs of {} programs on {}",
        jobs.len(),
        sources.len(),
        devices.join(" and ")
    ));
}

/// The programs of `tests/run` that have a `NAME.frames` file.
fn frame_programs() -> Vec<PathBuf> {
    programs("tests/run")
        .into_iter()
        .filter(|source| source.with_extension("frames").exists())
        .collect()
}

/// The words of `MIDNIGHT_GPU` and the variables that run a program on
/// `device`, with its `info` line.
fn on_device(command: &mut Command, device: Device) {
    if device == Device::Software {
        command
            .env("MIDNIGHT_GPU", "info,software")
            .env("VK_DRIVER_FILES", software_driver())
            .env_remove("VK_ADD_DRIVER_FILES");
    } else {
        command.env("MIDNIGHT_GPU", "info");
    }
}

/// Takes the device's `info` line out of a run's standard error, and
/// fails when there is no device or it is not the one asked for.
fn device_said(run: &mut TimedRun, device: Device) -> Result<String, String> {
    let mut said = None;
    let mut rest = String::new();
    for line in run.stderr.split_inclusive('\n') {
        match line.strip_prefix("midnight: gpu: ") {
            Some(name) if name.trim_end() == STRICT_PASSED => {}
            Some(name) if said.is_none() => said = Some(name.trim_end().to_string()),
            _ => rest.push_str(line),
        }
    }
    run.stderr = rest;
    match said {
        None => Err("no `info` line".to_string()),
        Some(name) if name == "no device" => Err(format!("no {device:?} device").to_lowercase()),
        Some(name) if device == Device::Software && !name.contains("llvmpipe") => {
            Err(format!("the device is {name}, not llvmpipe"))
        }
        Some(name) => Ok(name),
    }
}

/// The file, the size and the CRC-32 that the answer to a `capture`
/// gives: `capture FILE: N ticks, WxH, crc XXXXXXXX`.
fn capture_answer(line: &str) -> Option<(&str, u32, u32, u32)> {
    let (head, crc) = line.rsplit_once(", crc ")?;
    let (head, size) = head.rsplit_once(", ")?;
    let (head, _ticks) = head.rsplit_once(": ")?;
    let file = head.strip_prefix("capture")?.trim_start();
    let (width, height) = size.split_once('x')?;
    Some((
        file,
        width.parse().ok()?,
        height.parse().ok()?,
        u32::from_str_radix(crc, 16).ok()?,
    ))
}

/// Requires the file of each capture answered in `answers`, in `dir`, to
/// be a PNG of the size the answer gives whose pixels have its CRC-32.
/// Returns how many there were.
fn check_captures(answers: &str, dir: &Path) -> Result<usize, String> {
    let mut count = 0;
    for line in answers.lines().filter(|line| line.starts_with("capture")) {
        let (file, width, height, crc) =
            capture_answer(line).ok_or_else(|| format!("not the answer to a capture: {line}"))?;
        let bytes = std::fs::read(dir.join(file)).map_err(|error| format!("{file}: {error}"))?;
        let (png_width, png_height, pixels) =
            png_pixels(&bytes).map_err(|message| format!("{file}: {message}"))?;
        if (png_width, png_height) != (width, height) {
            return Err(format!(
                "{file}: {png_width}x{png_height} pixels, answered {width}x{height}"
            ));
        }
        if crc32(&pixels) != crc {
            return Err(format!(
                "{file}: the pixels have the CRC-32 {:08x}, answered {crc:08x}",
                crc32(&pixels)
            ));
        }
        count += 1;
    }
    Ok(count)
}

/// GPU mode: every program of `tests/run` with a `NAME.frames` file runs
/// headless on the device with all its commands, in release and debug
/// builds. It must print `NAME.out`, its answers must be exactly
/// `NAME.frames`, and each file it captures must be a PNG of the size and
/// pixels its answer gives. A capture to a file that can't be written
/// stops the program.
#[test]
fn window_frames() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let sources = frame_programs();
    assert!(
        !sources.is_empty(),
        "no program with a .frames file under tests/run of the working directory"
    );
    let dir = scratch("window-frames");
    let builds = Builds::enter();
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let devices: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let captures = AtomicUsize::new(0);
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        let label = format!("{} ({mode:?})", source.display());
        let exe = builds.exe(source, *mode)?;
        let files = dir.join(format!(
            "{}-{mode:?}-files",
            source.file_stem().unwrap().to_string_lossy()
        ));
        std::fs::create_dir_all(&files).expect("create a directory for captures");
        let mut command = Command::new(&exe);
        headless(&mut command, source, true);
        on_device(&mut command, device);
        command.current_dir(&files);
        let mut run =
            run_both_forms(&mut command, RUN_LIMIT).map_err(|e| format!("{label}: {e}"))?;
        let said = device_said(&mut run, device).map_err(|message| format!("{label}: {message}"));
        if run.status != Some(0) || !run.stderr.is_empty() {
            return Err(format!(
                "{label}: exited with {:?}\n--- answers\n{}--- stderr\n{}---",
                run.status, run.drive, run.stderr
            ));
        }
        devices.lock().unwrap().insert(said?);
        let out = std::fs::read_to_string(source.with_extension("out")).unwrap_or_default();
        if run.stdout != out {
            return Err(format!(
                "{label}: standard output differs from the .out file\n--- actual\n{}---",
                run.stdout
            ));
        }
        // Only the release run may write the expected file; debug must
        // match it.
        if !(update_expect() && *mode == Mode::Debug) {
            expect(
                &source.with_extension("frames"),
                &other_answers(&run.drive),
                "the answers",
            )
            .map_err(|message| format!("{label}: {message}"))?;
        }
        let count =
            check_captures(&run.drive, &files).map_err(|message| format!("{label}: {message}"))?;
        captures.fetch_add(count, Ordering::Relaxed);
        Ok(())
    });

    // A file that can't be written.
    let mut failures = failures;
    let exe = build_text(&dir, "driven", DRIVEN);
    let commands = dir.join("unwritable.drive");
    std::fs::write(&commands, "tick\ncapture missing/frame.png\n").expect("write commands");
    let mut command = Command::new(&exe);
    command
        .env("MIDNIGHT_WINDOW", "headless")
        .env("MIDNIGHT_DRIVE", &commands)
        .current_dir(&dir);
    on_device(&mut command, device);
    let mut run = run_within(&mut command, RUN_LIMIT);
    let said = device_said(&mut run, device);
    let expected = format!(
        "tick\n{}:2: can't capture: can't write missing/frame.png: No such file or directory\n",
        commands.display()
    );
    if said.is_err() || run.status != Some(1) || run.drive != expected || !run.stderr.is_empty() {
        failures.push(format!(
            "a capture to a file that can't be written: exited with {:?}, {said:?}\n\
             --- expected\n{expected}--- answers\n{}--- stderr\n{}---",
            run.status, run.drive, run.stderr
        ));
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("runs with frames", jobs.len() + 1, failures);
    let devices: Vec<String> = devices.into_inner().unwrap().into_iter().collect();
    note(&format!(
        "window_frames: {} runs of {} programs, {} captures, on {}",
        jobs.len(),
        sources.len(),
        captures.into_inner(),
        devices.join(" and ")
    ));
}

/// The programs of `tests/run` and `examples` whose commands have a
/// `draws` on the line before a `capture`.
fn drawn_programs() -> Vec<PathBuf> {
    let mut sources = programs("tests/run");
    sources.extend(programs("examples"));
    sources
        .into_iter()
        .filter(|source| {
            let commands =
                std::fs::read_to_string(source.with_extension("drive")).unwrap_or_default();
            let lines: Vec<&str> = commands.lines().map(str::trim).collect();
            lines
                .windows(2)
                .any(|pair| pair[0] == "draws" && pair[1].starts_with("capture"))
        })
        .collect()
}

/// Loads every image and sheet declared by `source`, reading the PNGs
/// `midnight assets --write` writes through the suite's own PNG reader.
/// Writes nothing when `source` declares no images.
fn load_program_assets(
    source: &Path,
    work_dir: &Path,
) -> Result<HashMap<String, render::ImageAsset>, String> {
    let output = output_of(
        midnight()
            .arg("assets")
            .arg(source)
            .args(["--format", "json"]),
    )
    .expect("run midnight assets");
    if output.status.code() != Some(0) {
        return Err(format!(
            "`midnight assets` failed on {}: {}",
            source.display(),
            text(&output.stderr)
        ));
    }
    let lines = json_lines::parse_form(&text(&output.stdout))?;
    let has_assets = lines.iter().any(|line| line.kind() == "asset");
    if !has_assets {
        return Ok(HashMap::new());
    }
    let _ = std::fs::remove_dir_all(work_dir);
    let output = output_of(
        midnight()
            .arg("assets")
            .arg(source)
            .args(["--format", "json", "--write"])
            .arg(work_dir),
    )
    .expect("run midnight assets --write");
    if output.status.code() != Some(0) {
        let _ = std::fs::remove_dir_all(work_dir);
        return Err(format!(
            "`midnight assets --write` failed on {}: {}",
            source.display(),
            text(&output.stderr)
        ));
    }
    let lines = json_lines::parse_form(&text(&output.stdout))?;
    let mut assets = HashMap::new();
    for line in &lines {
        if line.kind() != "asset" {
            continue;
        }
        let name = line.str("name")?.to_string();
        let width = line.int("width")? as u32;
        let height = line.int("height")? as u32;
        let (cell_width, cell_height, columns, frames) = if line.str("type")? == "sheet" {
            (
                line.int("cell_width")? as u32,
                line.int("cell_height")? as u32,
                line.int("columns")? as u32,
                line.int("frames")? as u32,
            )
        } else {
            (width, height, 1, 1)
        };
        let png_path = work_dir.join(format!("{name}.png"));
        let bytes = std::fs::read(&png_path)
            .map_err(|error| format!("read {}: {error}", png_path.display()))?;
        let (pw, ph, rgba) =
            png_pixels(&bytes).map_err(|message| format!("{}: {message}", png_path.display()))?;
        if (pw, ph) != (width, height) {
            let _ = std::fs::remove_dir_all(work_dir);
            return Err(format!(
                "{}: written PNG is {pw}x{ph}, expected {width}x{height}",
                png_path.display()
            ));
        }
        assets.insert(
            name,
            render::ImageAsset {
                width,
                height,
                cell_width,
                cell_height,
                columns,
                frames,
                rgba,
            },
        );
    }
    let _ = std::fs::remove_dir_all(work_dir);
    Ok(assets)
}

/// Requires each capture answered in `answers` whose answer comes right
/// after a `draws` answer to agree with the reference renderer's picture
/// of that answer, at the size the capture gives; the file is in `dir`.
/// Returns how many there were.
fn check_drawn(
    answers: &str,
    dir: &Path,
    assets: &HashMap<String, render::ImageAsset>,
) -> Result<usize, String> {
    let lines: Vec<&str> = answers.lines().collect();
    let mut count = 0;
    for (at, line) in lines.iter().enumerate() {
        let Some((file, width, height, _)) = capture_answer(line) else {
            continue;
        };
        let mut first = at;
        while first > 0
            && (lines[first - 1].starts_with("  ") || lines[first - 1].starts_with("draws from "))
        {
            first -= 1;
        }
        if first == 0 || first == at || !lines[first - 1].starts_with("draws: ") {
            continue;
        }
        let frame = render::parse(&lines[first - 1..at].join("\n"))?;
        let bytes = std::fs::read(dir.join(file)).map_err(|error| format!("{file}: {error}"))?;
        let (_, _, pixels) = png_pixels(&bytes).map_err(|message| format!("{file}: {message}"))?;
        let picture = render::render_with_images(&frame, width, height, assets);
        render::agrees(&picture, &pixels).map_err(|message| format!("{file}: {message}"))?;
        count += 1;
    }
    Ok(count)
}

/// `commands` with `draws from 100`, `draws from 200`, … after each `draws`
/// whose answer in `answers`, the answers of a run of `commands`, gives a
/// frame of more than one page, so that the pages after the first follow
/// it; `None` when every frame fits in one.
fn with_pages(commands: &str, answers: &str) -> Option<String> {
    let counts: Vec<u64> = answers
        .lines()
        .filter_map(|line| line.strip_prefix("draws: "))
        .map(|head| {
            head.split(", ")
                .nth(2)
                .and_then(|draws| draws.split(' ').next())
                .and_then(|count| count.parse().ok())
                .expect("the count of a `draws` answer")
        })
        .collect();
    let mut counts = counts.into_iter();
    let mut paged = false;
    let mut out = String::new();
    for line in commands.lines() {
        out.push_str(line);
        out.push('\n');
        if line.trim() != "draws" {
            continue;
        }
        let count = counts.next().unwrap_or(0);
        let mut from = 100;
        while from < count {
            out.push_str(&format!("draws from {from}\n"));
            paged = true;
            from += 100;
        }
    }
    paged.then_some(out)
}

/// The scales `window_drawn` runs each program at besides its own.
const DRAWN_SCALES: [&str; 3] = ["1.25", "1.5", "2"];

/// GPU mode: every program of `tests/run` and `examples` whose commands
/// have a `draws` on the line before a `capture` runs headless on the
/// device, in release and debug builds, as it is and with a `scale`
/// command of 1.25, 1.5 and 2 before its commands. It must print
/// `NAME.out`, and each capture after a `draws` must agree with the
/// reference renderer's picture of that `draws` answer. A frame of more
/// than one page is listed whole: a first run learns its count, and a
/// second lists the pages after the first right after its `draws` and
/// renders them put together. No GPU block may
/// run on the CPU but as the program's `# on the CPU:` line says.
#[test]
fn window_drawn() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let sources = drawn_programs();
    assert!(
        !sources.is_empty(),
        "no program with `draws` before `capture` in the working directory"
    );
    let dir = scratch("window-drawn");
    let scales: Vec<Option<&str>> = std::iter::once(None)
        .chain(DRAWN_SCALES.iter().copied().map(Some))
        .collect();
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let devices: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let captures = AtomicUsize::new(0);
    let builds = Builds::enter();
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        let exe = builds.exe(source, *mode)?;
        let assets_dir = dir.join(format!(
            "assets-{}-{mode:?}",
            source.file_stem().unwrap().to_string_lossy()
        ));
        let assets = load_program_assets(source, &assets_dir)?;
        let commands =
            std::fs::read_to_string(source.with_extension("drive")).expect("read the commands");
        let reason = cpu_reason_of(source);
        for scale in &scales {
            let label = format!(
                "{} ({mode:?}, scale {})",
                source.display(),
                scale.unwrap_or("as given")
            );
            let files = dir.join(format!(
                "{}-{mode:?}-{}",
                source.file_stem().unwrap().to_string_lossy(),
                scale.unwrap_or("1")
            ));
            std::fs::create_dir_all(&files).expect("create a directory for captures");
            let drive = files.join("commands.drive");
            let given = match scale {
                Some(scale) => format!("scale {scale}\n{commands}"),
                None => commands.clone(),
            };
            let run_given = |given: &str| -> Result<TimedRun, String> {
                std::fs::write(&drive, given).expect("write the commands");
                let mut command = Command::new(&exe);
                command
                    .env("MIDNIGHT_WINDOW", "headless")
                    .env("MIDNIGHT_DRIVE", &drive);
                no_display(&mut command);
                on_device(&mut command, device);
                command.current_dir(&files);
                let mut run = run_within(&mut command, RUN_LIMIT);
                let said = device_said(&mut run, device)
                    .map_err(|message| format!("{label}: {message}"))?;
                run.stderr = cpu_runs_as_stated(&run.stderr, reason.as_deref(), false)
                    .map_err(|message| format!("{label}: {message}"))?;
                if run.status != Some(0) || !run.stderr.is_empty() {
                    return Err(format!(
                        "{label}: exited with {:?}\n--- answers\n{}--- stderr\n{}---",
                        run.status, run.drive, run.stderr
                    ));
                }
                devices.lock().unwrap().insert(said);
                let out = std::fs::read_to_string(source.with_extension("out")).unwrap_or_default();
                if run.stdout != out {
                    return Err(format!(
                        "{label}: standard output differs from the .out file\n--- actual\n{}---",
                        run.stdout
                    ));
                }
                Ok(run)
            };
            let mut run = run_given(&given)?;
            if let Some(paged) = with_pages(&given, &run.drive) {
                run = run_given(&paged)?;
            }
            let count = check_drawn(&run.drive, &files, &assets)
                .map_err(|message| format!("{label}: {message}"))?;
            if count == 0 {
                return Err(format!("{label}: no capture after a `draws`"));
            }
            captures.fetch_add(count, Ordering::Relaxed);
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&dir);
    report("programs that draw", jobs.len(), failures);
    let devices: Vec<String> = devices.into_inner().unwrap().into_iter().collect();
    note(&format!(
        "window_drawn: {} runs of {} programs, {} captures, on {}",
        jobs.len() * scales.len(),
        sources.len(),
        captures.into_inner(),
        devices.join(" and ")
    ));
}

/// GPU mode: forces `records_send` in `runtime/midnight_render_2d.c` to flush
/// every 4 draw records via `-DMN_RECORDS_CAP=4`, verifying that reopening
/// the render pass restores the active pipeline (`Filter::Smooth` / `Pixel` /
/// `Crisp`), active dynamic camera uniform offset, and letterbox scissor rect.
#[test]
fn window_records_flush_restores_state() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let base_flags = std::env::var("MIDNIGHT_GPU_FLAGS")
        .expect("GPU mode needs MIDNIGHT_GPU_FLAGS, which the dev shell and the flake set");
    let capped_flags = format!("{base_flags} -DMN_RECORDS_CAP=4");
    let dir = scratch("records-flush");
    let source = dir.join("flush.12am");
    std::fs::write(
        &source,
        "\
render system world, layer: 0, camera: Camera2D(x: 80.0, y: 50.0, zoom: 1.2, angle: 0.3), filter: Filter::Smooth
  i = 0
  while i < 12
    x = -30.0 + i.to_f * 18.0
    Draw.rect(x, 10.0, 22.0, 80.0, Color(40 + i * 15, 110, 200 - i * 10, 210), angle: 0.2)
    i += 1
  end
end

render system overlay, layer: 1, filter: Filter::Crisp
  j = 0
  while j < 8
    Draw.rect(-20.0 + j.to_f * 24.0, -10.0, 16.0, 120.0, Color(230, 80 + j * 15, 60, 180))
    j += 1
  end
end

Window.background = Color(20, 30, 48)
View.letterbox = Color(10, 6, 18)
View.fit(160, 100)
Window.open(\"Flush\", 240, 120)
World.run
",
    )
    .expect("write flush program");

    for mode in MODES {
        let exe = std::path::absolute(exe_path(&dir, &source, mode)).expect("absolute path");
        let mut cmd = midnight();
        cmd.arg("build").arg(&source).arg("-o").arg(&exe);
        if mode == Mode::Debug {
            cmd.arg("--debug");
        }
        cmd.env("MIDNIGHT_GPU_FLAGS", &capped_flags);
        let out = cmd.output().expect("build flush program");
        assert!(
            out.status.success(),
            "build ({mode:?}) failed:\n{}",
            text(&out.stderr)
        );
        for scale in [None, Some("1.5")] {
            let files = dir.join(format!("run-{mode:?}-{}", scale.unwrap_or("1")));
            std::fs::create_dir_all(&files).expect("create capture dir");
            let drive = files.join("commands.drive");
            let script = match scale {
                Some(s) => format!("scale {s}\ntick\ndraws\ncapture flush.png\nclose\ntick\n"),
                None => "tick\ndraws\ncapture flush.png\nclose\ntick\n".to_string(),
            };
            std::fs::write(&drive, script).expect("write drive");
            let mut command = Command::new(&exe);
            command
                .env("MIDNIGHT_WINDOW", "headless")
                .env("MIDNIGHT_DRIVE", &drive);
            no_display(&mut command);
            on_device(&mut command, device);
            command.current_dir(&files);
            let mut run = run_within(&mut command, RUN_LIMIT);
            device_said(&mut run, device).expect("device info");
            assert_eq!(
                (run.status, run.stderr.as_str()),
                (Some(0), ""),
                "flush ({mode:?}, scale {scale:?}) failed:\n--- answers\n{}--- stderr\n{}",
                run.drive,
                run.stderr
            );
            let count = check_drawn(&run.drive, &files, &HashMap::new()).unwrap_or_else(|e| {
                panic!("flush ({mode:?}, scale {scale:?}) mismatch: {e}");
            });
            assert_eq!(count, 1);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// GPU mode: `tests/run/oriented_quads.12am`, built with
/// `-DMN_RECORDS_CAP=4` so that `records_send` sends its records four at a
/// time, agrees with the reference renderer at a scale of 1 and of 1.5, in
/// both build modes: no kind's quadrilateral loses a pixel, chunk by chunk.
#[test]
fn window_records_cap_keeps_oriented_quads() {
    let Some(device) = Device::from_env() else {
        return;
    };
    agrees_with_records_capped(device, "tests/run/oriented_quads.12am", 4, 2);
}

/// GPU mode: `tests/run/gradients.12am` and
/// `tests/run/gradient_records.12am`, built with `-DMN_RECORDS_CAP=4` and
/// `=5`, agree with the reference renderer at a scale of 1 and of 1.5, in
/// both build modes: no chunk of records ends between a draw and its
/// continuation.
#[test]
fn window_records_cap_keeps_continuations() {
    let Some(device) = Device::from_env() else {
        return;
    };
    for cap in [4, 5] {
        agrees_with_records_capped(device, "tests/run/gradients.12am", cap, 2);
        agrees_with_records_capped(device, "tests/run/gradient_records.12am", cap, 1);
    }
}

/// GPU mode: `tests/run/light.12am`, whose lit layers hold far more than
/// 4 light records, built with `-DMN_RECORDS_CAP=4`, agrees with the
/// reference renderer: the buffer of records fills inside the light pass,
/// which reopens on the light target with its pipeline, bind group,
/// uniform offset, scissor and vertex buffers.
#[test]
fn window_records_cap_keeps_light() {
    let Some(device) = Device::from_env() else {
        return;
    };
    agrees_with_records_capped(device, "tests/run/light.12am", 4, 2);
}

/// Builds `source` with `-DMN_RECORDS_CAP=cap`, so that `records_send`
/// sends its records `cap` at a time, and requires its `captures` captures
/// after a `draws` to agree with the reference renderer at a scale of 1
/// and of 1.5, in both build modes.
fn agrees_with_records_capped(device: Device, source: &str, cap: u32, captures: usize) {
    let base_flags = std::env::var("MIDNIGHT_GPU_FLAGS")
        .expect("GPU mode needs MIDNIGHT_GPU_FLAGS, which the dev shell and the flake set");
    let capped_flags = format!("{base_flags} -DMN_RECORDS_CAP={cap}");
    let source = PathBuf::from(source);
    let name = source.file_stem().unwrap().to_string_lossy().to_string();
    let dir = scratch(&format!("records-cap-{name}-{cap}"));
    let assets = load_program_assets(&source, &dir.join("assets")).expect("the program's images");
    let commands =
        std::fs::read_to_string(source.with_extension("drive")).expect("read the commands");
    for mode in MODES {
        let exe = std::path::absolute(exe_path(&dir, &source, mode)).expect("absolute path");
        let mut cmd = midnight();
        cmd.arg("build").arg(&source).arg("-o").arg(&exe);
        if mode == Mode::Debug {
            cmd.arg("--debug");
        }
        cmd.env("MIDNIGHT_GPU_FLAGS", &capped_flags);
        let out = cmd.output().expect("build the program");
        assert!(
            out.status.success(),
            "build ({mode:?}) failed:\n{}",
            text(&out.stderr)
        );
        for scale in [None, Some("1.5")] {
            let files = dir.join(format!("run-{mode:?}-{}", scale.unwrap_or("1")));
            std::fs::create_dir_all(&files).expect("create capture dir");
            let drive = files.join("commands.drive");
            let given = match scale {
                Some(scale) => format!("scale {scale}\n{commands}"),
                None => commands.clone(),
            };
            let run_given = |given: &str| -> TimedRun {
                std::fs::write(&drive, given).expect("write the commands");
                let mut command = Command::new(&exe);
                command
                    .env("MIDNIGHT_WINDOW", "headless")
                    .env("MIDNIGHT_DRIVE", &drive);
                no_display(&mut command);
                on_device(&mut command, device);
                command.current_dir(&files);
                let mut run = run_within(&mut command, RUN_LIMIT);
                device_said(&mut run, device).expect("device info");
                assert_eq!(
                    (run.status, run.stderr.as_str()),
                    (Some(0), ""),
                    "{name} ({mode:?}, scale {scale:?}, cap {cap}) failed:\n--- answers\n{}",
                    run.drive
                );
                run
            };
            let mut run = run_given(&given);
            if let Some(paged) = with_pages(&given, &run.drive) {
                run = run_given(&paged);
            }
            let count = check_drawn(&run.drive, &files, &assets).unwrap_or_else(|e| {
                panic!("{name} ({mode:?}, scale {scale:?}, cap {cap}) mismatch: {e}");
            });
            assert_eq!(count, captures);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The CRC-32 of PNG and of zlib's gzip.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xedb8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The width, height and pixels of a PNG file of 8-bit RGBA, not
/// interlaced, every row unfiltered: what `capture` writes. Every chunk's
/// CRC, the zlib header and the Adler-32 are checked. The deflate stream
/// may have stored blocks and blocks of fixed codes.
fn png_pixels(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let rest = bytes
        .strip_prefix(b"\x89PNG\r\n\x1a\n")
        .ok_or("no PNG signature")?;
    let word = |at: usize| -> Result<u32, String> {
        let four = rest.get(at..at + 4).ok_or("the file is cut short")?;
        Ok(u32::from_be_bytes(four.try_into().unwrap()))
    };
    let mut at = 0;
    let mut size = None;
    let mut stream = Vec::new();
    loop {
        let length = word(at)? as usize;
        let typed = rest
            .get(at + 4..at + 8 + length)
            .ok_or("the file is cut short")?;
        if crc32(typed) != word(at + 8 + length)? {
            return Err(format!(
                "the CRC of a chunk `{}` is wrong",
                String::from_utf8_lossy(&typed[..4])
            ));
        }
        let (kind, body) = typed.split_at(4);
        at += 12 + length;
        match kind {
            b"IHDR" if size.is_none() && body.len() == 13 => {
                if body[8..] != [8, 6, 0, 0, 0] {
                    return Err(format!("not 8-bit RGBA unfiltered: {:?}", &body[8..]));
                }
                let width = u32::from_be_bytes(body[0..4].try_into().unwrap());
                let height = u32::from_be_bytes(body[4..8].try_into().unwrap());
                size = Some((width, height));
            }
            b"IDAT" if size.is_some() => stream.extend_from_slice(body),
            b"IEND" if size.is_some() && body.is_empty() => break,
            _ => {
                return Err(format!(
                    "an unexpected chunk `{}`",
                    String::from_utf8_lossy(kind)
                ));
            }
        }
    }
    if at != rest.len() {
        return Err("bytes after IEND".to_string());
    }
    let (width, height) = size.ok_or("no IHDR")?;
    let raw = zlib_inflate(&stream)?;
    let stride = 1 + width as usize * 4;
    if raw.len() != stride * height as usize {
        return Err(format!(
            "{} bytes of rows, {width}x{height} pixels need {}",
            raw.len(),
            stride * height as usize
        ));
    }
    let mut pixels = Vec::with_capacity(raw.len());
    for row in raw.chunks(stride) {
        if row[0] != 0 {
            return Err(format!("a row has the filter {}", row[0]));
        }
        pixels.extend_from_slice(&row[1..]);
    }
    Ok((width, height, pixels))
}

/// Reads bits of a deflate stream, the lowest bit of each byte first.
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Result<u32, String> {
        let byte = self
            .bytes
            .get(self.at / 8)
            .ok_or("the deflate stream is cut short")?;
        let bit = (byte >> (self.at % 8)) & 1;
        self.at += 1;
        Ok(u32::from(bit))
    }

    /// `n` bits, the first the lowest.
    fn number(&mut self, n: u32) -> Result<u32, String> {
        let mut value = 0;
        for i in 0..n {
            value |= self.bit()? << i;
        }
        Ok(value)
    }

    /// A Huffman code of `n` bits, its highest bit first.
    fn code(&mut self, n: u32) -> Result<u32, String> {
        let mut value = 0;
        for _ in 0..n {
            value = value << 1 | self.bit()?;
        }
        Ok(value)
    }

    /// A symbol of the fixed literal and length code.
    fn symbol(&mut self) -> Result<u32, String> {
        let code = self.code(7)?;
        if code <= 0x17 {
            return Ok(256 + code);
        }
        let code = code << 1 | self.bit()?;
        match code {
            0x30..=0xbf => Ok(code - 0x30),
            0xc0..=0xc7 => Ok(280 + code - 0xc0),
            _ => Ok(144 + (code << 1 | self.bit()?) - 0x190),
        }
    }
}

/// The bytes of a zlib stream of stored blocks and blocks of fixed codes.
fn zlib_inflate(stream: &[u8]) -> Result<Vec<u8>, String> {
    const LENGTH_BASE: [u32; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LENGTH_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DISTANCE_BASE: [u32; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DISTANCE_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    if stream.len() < 6 || stream[0] & 0x0f != 8 || stream[1] & 0x20 != 0 {
        return Err("not a zlib stream of deflate without a dictionary".to_string());
    }
    if (u32::from(stream[0]) << 8 | u32::from(stream[1])) % 31 != 0 {
        return Err("the zlib header's check is wrong".to_string());
    }
    let mut bits = Bits {
        bytes: &stream[..stream.len() - 4],
        at: 16,
    };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = bits.number(1)? == 1;
        match bits.number(2)? {
            0 => {
                bits.at = bits.at.div_ceil(8) * 8;
                let length = bits.number(16)?;
                if bits.number(16)? != !length & 0xffff {
                    return Err("a stored block's length is wrong".to_string());
                }
                for _ in 0..length {
                    out.push(bits.number(8)? as u8);
                }
            }
            1 => loop {
                let symbol = bits.symbol()?;
                match symbol {
                    0..=255 => out.push(symbol as u8),
                    256 => break,
                    257..=285 => {
                        let l = (symbol - 257) as usize;
                        let length = LENGTH_BASE[l] + bits.number(LENGTH_EXTRA[l])?;
                        let d = bits.code(5)? as usize;
                        if d >= 30 {
                            return Err(format!("the distance code {d}"));
                        }
                        let distance =
                            (DISTANCE_BASE[d] + bits.number(DISTANCE_EXTRA[d])?) as usize;
                        if distance > out.len() {
                            return Err("a copy from before the start".to_string());
                        }
                        for _ in 0..length {
                            out.push(out[out.len() - distance]);
                        }
                    }
                    _ => return Err(format!("the length symbol {symbol}")),
                }
            },
            kind => return Err(format!("a deflate block of type {kind}")),
        }
        if last {
            break;
        }
    }
    if bits.at.div_ceil(8) != bits.bytes.len() {
        return Err("bytes after the last deflate block".to_string());
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &out {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    let adler = u32::from_be_bytes(stream[stream.len() - 4..].try_into().unwrap());
    if adler != b << 16 | a {
        return Err("the Adler-32 is wrong".to_string());
    }
    Ok(out)
}

/// The CRC-32 of the reference renderer's frame of `width` by `height`
/// pixels with the background `rgb` and no draws.
fn frame_crc(width: u32, height: u32, rgb: [u8; 3]) -> u32 {
    let frame = render::Frame {
        width,
        height,
        background: [rgb[0], rgb[1], rgb[2], 255],
        ..render::Frame::default()
    };
    crc32(&render::render(&frame, width, height).rgba)
}

/// The CRCs in the `.frames` files of the frame programs are those of the
/// colors the programs paint: in `frame_bytes`, every value of a byte in
/// each of red, green and blue, and in `taper_frames` and
/// `gradient_frames`, the reference renderer's pictures of their `draws`
/// answers.
#[test]
fn frames_are_the_colors_painted() {
    let answers = std::fs::read_to_string("tests/run/frame_bytes.frames").expect("read answers");
    let crcs: Vec<u32> = answers
        .lines()
        .filter_map(capture_answer)
        .map(|(_, _, _, crc)| crc)
        .collect();
    let painted: Vec<u32> = (0..256u32)
        .map(|k| frame_crc(16, 8, [k as u8, 255 - k as u8, (k * 7 % 256) as u8]))
        .collect();
    assert_eq!(crcs, painted);

    let answers = std::fs::read_to_string("tests/run/frame_sizes.frames").expect("read answers");
    let captures: Vec<(&str, u32, u32, u32)> = answers.lines().filter_map(capture_answer).collect();
    let painted = [
        ("open.png", 64, 48, [255, 128, 0]),
        ("first.png", 64, 48, [0, 0, 255]),
        ("still.png", 64, 48, [0, 0, 255]),
        ("scaled.png", 45, 32, [0, 0, 255]),
        ("again.png", 20, 10, [10, 20, 30]),
        ("again-ticked.png", 20, 10, [10, 20, 30]),
    ]
    .map(|(file, width, height, rgb)| (file, width, height, frame_crc(width, height, rgb)));
    assert_eq!(captures, painted);

    // Opaque tapered lines and ellipses, and opaque gradients, under
    // `Filter::Crisp`: each capture is the reference renderer's picture of
    // the `draws` answer before it.
    for program in ["taper_frames", "gradient_frames"] {
        let draws =
            std::fs::read_to_string(format!("tests/run/{program}.draws")).expect("read draws");
        let mut frames: Vec<String> = Vec::new();
        for line in draws.lines() {
            if line.starts_with("draws: ") {
                frames.push(String::new());
            }
            let frame = frames.last_mut().expect("a `draws` answer first");
            frame.push_str(line);
            frame.push('\n');
        }
        let answers =
            std::fs::read_to_string(format!("tests/run/{program}.frames")).expect("read answers");
        let captures: Vec<(&str, u32, u32, u32)> =
            answers.lines().filter_map(capture_answer).collect();
        assert_eq!(captures.len(), frames.len());
        for ((file, width, height, crc), frame) in captures.iter().zip(&frames) {
            let frame = render::parse(frame).expect("a `draws` answer");
            let painted = crc32(&render::render(&frame, *width, *height).rgba);
            assert_eq!(*crc, painted, "{program}: {file}");
        }
    }
}

/// `runtime/font.txt` has the form and the glyphs the spec gives it, and
/// the table the driver writes for a program that draws text holds the
/// same bits.
#[test]
fn font_file_is_the_font() {
    let file = std::fs::read_to_string("runtime/font.txt").expect("read runtime/font.txt");
    let font = render::Font::read(&file).unwrap();
    let mut codes: Vec<Option<u32>> = (0x20..=0x7e)
        .chain((0xa0..=0xff).filter(|&code| code != 0xad))
        .map(Some)
        .collect();
    codes.push(None);
    assert_eq!(font.codes, codes);
    assert_eq!(font.glyphs.len(), 191);
    let replacement: [u8; 12] = [0, 0, 0, 31, 17, 17, 17, 17, 17, 31, 0, 0];
    assert_eq!(font.glyphs[190], replacement);
    assert_eq!(font.glyphs[font.glyph(0xa0)], [0; 12]);
    assert!(font.glyphs[font.glyph(0xf0)][3] & 1 << 5 != 0);
    assert!(
        font.glyphs[..190]
            .iter()
            .zip(&codes)
            .all(|(rows, code)| *code == Some(0xf0) || rows.iter().all(|row| row & 1 << 5 == 0))
    );

    let header: Vec<&str> = file
        .lines()
        .take_while(|line| line.starts_with("# "))
        .collect();
    let header = header.join("\n");
    for needed in [
        "https://datagoblin.itch.io/monogram",
        "81d0540290f73d6317dc86e34978af80babf8e24129941cdf087b0fdfb75c287",
        "847e18d10ecd0fd4362ee0088a1bc56f9b203136b544d45db17426ff91913938",
        "CC0 1.0",
        "Vin\u{ed}cius Men\u{e9}zio",
    ] {
        assert!(header.contains(needed), "the header does not name {needed}");
    }

    // The driver's table, from the build directory of a program that draws
    // text, kept by a C compiler that fails.
    let dir = scratch("font-file");
    let source = dir.join("text.12am");
    std::fs::write(
        &source,
        "render system show\n  Draw.text(0, 0, \"A\", 12, Color(255, 255, 255))\nend\nWindow.open(\"text\", 64, 32)\nWorld.tick\n",
    )
    .unwrap();
    let output = midnight()
        .arg("build")
        .arg(&source)
        .args(["--format", "json", "-o"])
        .arg(dir.join("text"))
        .env("MIDNIGHT_CC", "false")
        .env("MIDNIGHT_GPU_FLAGS", "-lm")
        .env("MIDNIGHT_WINDOW_FLAGS", "-lm")
        .output()
        .unwrap();
    let lines = json_lines::parse_form(&text(&output.stderr)).unwrap();
    let kept = lines
        .iter()
        .find(|line| line.kind() == "c_compiler")
        .and_then(|line| line.str("kept").ok())
        .unwrap_or_else(|| panic!("no kept build: {}", text(&output.stderr)))
        .to_string();
    let build = Path::new(&kept).parent().unwrap().to_path_buf();
    let table = std::fs::read_to_string(build.join("midnight_font.h")).expect("midnight_font.h");
    let _ = std::fs::remove_dir_all(&build);
    let words = |line: &str| -> Vec<u32> {
        line.split(',')
            .filter_map(|word| {
                let word = word.trim().trim_end_matches('u');
                word.strip_prefix("0x")
                    .map(|hex| u32::from_str_radix(hex, 16).unwrap())
                    .or_else(|| (word == "0").then_some(0))
            })
            .collect()
    };
    let glyphs: Vec<Vec<u32>> = table
        .lines()
        .filter(|line| line.contains("/* U+") || line.contains("/* replacement"))
        .map(|line| words(line.split("/*").next().unwrap()))
        .collect();
    assert_eq!(glyphs.len(), font.glyphs.len());
    for (g, (got, rows)) in glyphs.iter().zip(&font.glyphs).enumerate() {
        let mut want = vec![0u32; 4];
        for (r, row) in rows.iter().enumerate() {
            want[r / 4] |= u32::from(*row) << ((r % 4) * 6);
        }
        assert_eq!(*got, want, "glyph {g}");
    }
    let index: Vec<usize> = table
        .split("mn_font_glyph[256] = {")
        .nth(1)
        .and_then(|rest| rest.split("};").next())
        .expect("the table of code points")
        .split(',')
        .filter_map(|entry| entry.trim().parse().ok())
        .collect();
    assert_eq!(index.len(), 256);
    for (code, glyph) in index.iter().enumerate() {
        assert_eq!(*glyph, font.glyph(code as u32), "U+{code:04X}");
    }
    assert!(table.contains("#define MN_FONT_GLYPHS 191\n#define MN_FONT_REPLACEMENT 190\n"));
}

/// A PNG file of a stored block and one of a fixed-code block with a copy
/// both decode, and a wrong CRC is found.
#[test]
fn png_files_are_read() {
    fn chunk(kind: &[u8], body: &[u8]) -> Vec<u8> {
        let mut typed = kind.to_vec();
        typed.extend_from_slice(body);
        let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(&typed);
        bytes.extend_from_slice(&crc32(&typed).to_be_bytes());
        bytes
    }
    fn png(stream: &[u8]) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend(chunk(b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0]));
        bytes.extend(chunk(b"IDAT", stream));
        bytes.extend(chunk(b"IEND", &[]));
        bytes
    }
    let raw = [0u8, 1, 2, 3, 4, 1, 2, 3, 4];
    let mut adler = [0u8; 4];
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    adler.copy_from_slice(&(b << 16 | a).to_be_bytes());

    let mut stored = vec![0x78, 0x01, 0x01, 9, 0, !9, 0xff];
    stored.extend_from_slice(&raw);
    stored.extend_from_slice(&adler);
    assert_eq!(
        png_pixels(&png(&stored)),
        Ok((2, 1, vec![1, 2, 3, 4, 1, 2, 3, 4]))
    );

    // The literals 0, 1, 2, 3, 4, a copy of 4 bytes from 4 back, the end:
    // the bits of a fixed-code block, written lowest first.
    let mut fixed = vec![0x78, 0x01];
    let mut bits: Vec<u32> = vec![1, 1, 0];
    let mut code = |value: u32, n: u32| {
        for i in (0..n).rev() {
            bits.push(value >> i & 1);
        }
    };
    for literal in 0..5 {
        code(0x30 + literal, 8);
    }
    code(258 - 256, 7);
    code(3, 5);
    code(0, 7);
    for byte in bits.chunks(8) {
        fixed.push(
            byte.iter()
                .enumerate()
                .fold(0u8, |acc, (i, bit)| acc | (*bit as u8) << i),
        );
    }
    fixed.extend_from_slice(&adler);
    assert_eq!(
        png_pixels(&png(&fixed)),
        Ok((2, 1, vec![1, 2, 3, 4, 1, 2, 3, 4]))
    );

    let mut broken = png(&stored);
    broken[30] ^= 1;
    assert!(png_pixels(&broken).is_err());
    assert_eq!(
        capture_answer("capture a: b.png: 3 ticks, 320x200, crc 5f1d02c9"),
        Some(("a: b.png", 320, 200, 0x5f1d02c9))
    );
}

#[test]
fn floats_are_split_from_the_text_around_them() {
    assert_eq!(
        split_floats("Vec2(x: 7.5, y: -7.75)"),
        (vec!["Vec2(x: ", ", y: ", ")"], vec!["7.5", "-7.75"])
    );
    assert_eq!(
        split_floats("1e+20 1.5e-07 2.5e3"),
        (vec!["", " ", " ", ""], vec!["1e+20", "1.5e-07", "2.5e3"])
    );
    assert_eq!(
        split_floats("3-1.5 took 0.25s"),
        (vec!["3-", " took ", "s"], vec!["1.5", "0.25"])
    );
    // Whole numbers, digits in a name and words are text.
    for text in ["7 -12 2236", "Float32 x1.5 v_2.5", "NaN -Infinity", "1. e5"] {
        assert_eq!(split_floats(text), (vec![text], vec![]));
    }
}

#[test]
fn equal_output_matches_with_and_without_a_tolerance() {
    let text = "Ints(power: 2236)\n2.5 -7.0\n";
    assert_eq!(compare_output(text, text, None), Ok(0.0));
    assert_eq!(compare_output(text, text, Some(0.002)), Ok(0.0));
    assert_eq!(compare_output("", "", None), Ok(0.0));
}

#[test]
fn without_a_tolerance_floats_must_be_equal() {
    assert!(compare_output("1.25\n", "1.251\n", None).is_err());
    assert!(compare_output("0.0\n", "-0.0\n", None).is_err());
}

#[test]
fn floats_within_the_tolerance_match() {
    let within = |expected, actual| compare_output(expected, actual, Some(0.002));
    assert!(within("0.02 0.011\n", "0.021 0.009\n").is_ok());
    assert!(within("x: 0.745, y: -0.359\n", "x: 0.746, y: -0.36\n").is_ok());
    assert!(within("0.0\n", "-0.0\n").is_ok());
    assert!(within("0.001\n", "-0.001\n").is_ok());
    assert!(within("1.5e-07\n", "0.0\n").is_ok());
    assert!(within("0.02\n", "0.023\n").is_err());
    assert!(within("-1.279\n", "1.279\n").is_err());
    assert!(within("0.5 0.5\n", "0.5 0.503\n").is_err());
}

#[test]
fn the_tolerance_grows_with_the_expected_number() {
    let within = |expected, actual| compare_output(expected, actual, Some(0.002));
    assert!(within("250.0\n", "250.4\n").is_ok());
    assert!(within("250.0\n", "250.6\n").is_err());
    assert!(within("-250.0\n", "-250.4\n").is_ok());
    assert!(within("1e+20\n", "1.001e+20\n").is_ok());
    assert!(within("1e+20\n", "1.01e+20\n").is_err());
}

#[test]
fn the_largest_difference_is_returned() {
    let difference = compare_output("1.0 4.0\n0.5\n", "1.0 4.004\n0.5005\n", Some(0.002)).unwrap();
    assert!((difference - 0.001).abs() < 1e-9, "{difference}");
}

#[test]
fn everything_but_floats_must_be_equal_within_a_tolerance() {
    let within = |expected, actual| compare_output(expected, actual, Some(0.02));
    // Whole numbers.
    assert!(within("power: 531585\n", "power: 531586\n").is_err());
    assert!(within("-3 1\n", "3 1\n").is_err());
    // A whole number against a `Float`.
    assert!(within("2.0\n", "2\n").is_err());
    // Words, names and spacing.
    assert!(within("true 1.5\n", "false 1.5\n").is_err());
    assert!(within("Vec2(x: 1.0)\n", "Vec3(x: 1.0)\n").is_err());
    assert!(within("1.0 2.0\n", "1.0  2.0\n").is_err());
    assert!(within("NaN\n", "0.0\n").is_err());
    assert!(within("Infinity\n", "-Infinity\n").is_err());
}

#[test]
fn the_count_of_floats_and_of_lines_must_be_equal() {
    let within = |expected, actual| compare_output(expected, actual, Some(0.02));
    assert!(within("1.0 2.0\n", "1.0\n").is_err());
    assert!(within("1.0\n", "1.0 2.0\n").is_err());
    assert_eq!(
        within("1.0\n2.0\n", "1.0\n"),
        Err("1 lines, expected 2".to_string())
    );
    assert_eq!(
        within("1.0\n", "1.0\n2.0\n"),
        Err("2 lines, expected 1".to_string())
    );
    assert!(within("1.0\n", "1.0").is_err());
    assert!(within("1.0\n", "1.0\n\n").is_err());
    assert!(compare_output("a\n", "a\nb\n", None).is_err());
}

#[test]
fn a_difference_names_its_line() {
    assert_eq!(
        compare_output("a\n1.0\n", "a\n1.5\n", Some(0.002)),
        Err("line 2: 1.5 is not within 0.002 of 1.0".to_string())
    );
    assert_eq!(
        compare_output("a\nb\n", "a\nc\n", None),
        Err("line 2: expected `b`, got `c`".to_string())
    );
}

#[test]
fn a_program_states_its_tolerance_in_a_comment() {
    let program = "# tolerance: 0.002\n# Gravity.\ncomponent Body\nend\n";
    assert_eq!(stated_tolerance(program), Ok(Some(0.002)));
    assert_eq!(stated_tolerance("# Gravity.\nputs 1\n"), Ok(None));
    assert!(stated_tolerance("# tolerance: small\n").is_err());
    assert!(stated_tolerance("# tolerance: -1\n").is_err());
    assert!(stated_tolerance("# tolerance: 0\n").is_err());
}

const DRAWS_ANSWER: &str = "draws: 1 tick, 64x48, 2 draws\n  \
                            Window.background = Color(0, 0, 0, 255)\n  \
                            Draw.circle(12.5, 1e+30, 9.0, Color(0, 200, 0, 160))\n  \
                            Draw.line(-0.0, NaN, Infinity, 20.0, 3.0, Color(255, 255, 0, 255))\n";

#[test]
fn equal_draws_match_with_and_without_a_tolerance() {
    assert_eq!(compare_draws(DRAWS_ANSWER, DRAWS_ANSWER, None), Ok(0.0));
    assert_eq!(
        compare_draws(DRAWS_ANSWER, DRAWS_ANSWER, Some(0.01)),
        Ok(0.0)
    );
    assert_eq!(compare_draws("", "", None), Ok(0.0));
}

#[test]
fn without_a_tolerance_draws_must_be_equal() {
    let near = DRAWS_ANSWER.replace("12.5,", "12.500001,");
    assert!(compare_draws(DRAWS_ANSWER, &near, None).is_err());
}

#[test]
fn a_shape_s_numbers_may_differ_within_the_tolerance() {
    let near = DRAWS_ANSWER
        .replace("12.5,", "12.51,")
        .replace("1e+30,", "1.001e+30,")
        .replace("20.0,", "20,");
    let difference = compare_draws(DRAWS_ANSWER, &near, Some(0.002)).unwrap();
    assert!((difference - 0.001).abs() < 1e-9, "{difference}");
    let far = DRAWS_ANSWER.replace("12.5,", "12.6,");
    assert!(compare_draws(DRAWS_ANSWER, &far, Some(0.002)).is_err());
    let small = DRAWS_ANSWER.replace("-0.0,", "0.001,");
    assert!(compare_draws(DRAWS_ANSWER, &small, Some(0.002)).is_ok());
}

#[test]
fn not_a_number_and_infinity_match_only_themselves() {
    let number = DRAWS_ANSWER.replace("NaN,", "1.0,");
    assert!(compare_draws(DRAWS_ANSWER, &number, Some(0.5)).is_err());
    let finite = DRAWS_ANSWER.replace("Infinity,", "3.4e+38,");
    assert!(compare_draws(DRAWS_ANSWER, &finite, Some(0.5)).is_err());
}

#[test]
fn everything_but_a_shape_s_numbers_must_be_equal_within_a_tolerance() {
    for (from, to) in [
        ("Color(0, 200, 0, 160)", "Color(0, 201, 0, 160)"),
        ("Draw.circle", "Draw.rect"),
        ("1 tick", "2 ticks"),
        ("2 draws", "3 draws"),
        ("Color(0, 0, 0, 255)", "Color(0, 0, 1, 255)"),
        ("9.0, Color", "9.0, 1.0, Color"),
    ] {
        let changed = DRAWS_ANSWER.replace(from, to);
        assert!(
            compare_draws(DRAWS_ANSWER, &changed, Some(1.0)).is_err(),
            "{from} to {to}"
        );
    }
    let fewer = DRAWS_ANSWER.lines().take(3).collect::<Vec<_>>().join("\n") + "\n";
    assert!(compare_draws(DRAWS_ANSWER, &fewer, Some(1.0)).is_err());
}

#[test]
fn a_program_states_why_a_block_runs_on_the_cpu() {
    let program = "# on the CPU: it binds 1000 storage buffers\n# Wide.\n";
    assert_eq!(
        stated_cpu_reason(program).as_deref(),
        Some("it binds 1000 storage buffers")
    );
    assert_eq!(stated_cpu_reason("# Wide.\nputs 1\n"), None);
}

#[test]
fn a_block_runs_on_the_cpu_only_as_stated() {
    let said = "midnight: gpu: wide (every 1) runs on the CPU: it binds 1000\n";
    let other = "midnight: gpu: narrow (every 1) runs on the CPU: no device\n";
    let strict = "midnight: gpu: s (every 1) runs on the CPU: MIDNIGHT_GPU has strict-cpu\n";
    let rest = "midnight: gpu: strict check passed\n";
    let stderr = format!("{said}{rest}");
    assert_eq!(
        cpu_runs_as_stated(&stderr, Some("it binds 1000"), false),
        Ok(rest.to_string())
    );
    assert!(cpu_runs_as_stated(&stderr, None, false).is_err());
    assert!(cpu_runs_as_stated(rest, Some("it binds 1000"), false).is_err());
    assert!(cpu_runs_as_stated(&format!("{said}{other}"), Some("it binds 1000"), false).is_err());
    assert_eq!(cpu_runs_as_stated(strict, None, true), Ok(String::new()));
    assert!(cpu_runs_as_stated(strict, None, false).is_err());
    assert_eq!(cpu_runs_as_stated(rest, None, false), Ok(rest.to_string()));
}

/// A library the stand-in driver opens by name.
const PROBE_PART: &str = "int mn_probe_part(void) { return 1; }\n";

/// A Vulkan driver that offers nothing. When it is loaded it opens another
/// library by name, as real drivers open their other parts, and says on
/// standard error whether the dynamic loader found it.
const PROBE_DRIVER: &str = r#"#include <dlfcn.h>
#include <stdio.h>

__attribute__((constructor)) static void probe(void) {
    void *part = dlopen("libmn_probe_part.so", RTLD_NOW);
    fprintf(stderr, "probe driver: part %s\n", part ? "found" : "missing");
}

void *vk_icdGetInstanceProcAddr(void *instance, const char *name);
void *vk_icdGetInstanceProcAddr(void *instance, const char *name) {
    (void)instance;
    (void)name;
    return 0;
}
"#;

/// Runs the C compiler that programs are built with.
fn cc(args: &[&OsStr]) {
    let cc = std::env::var_os("MIDNIGHT_CC").unwrap_or_else(|| "cc".into());
    let output = Command::new(&cc)
        .args(args)
        .output()
        .expect("run the C compiler");
    assert!(output.status.success(), "{}", text(&output.stderr));
}

/// A GPU driver finds the libraries it opens by name, in a release and in
/// a debug build. The dynamic loader looks for such a library in the
/// runpath of the library that asked, and a debug build must not put
/// AddressSanitizer's `dlopen` between the two. The driver is a stand-in
/// that the Vulkan loader loads beside the real one, so the test needs no
/// particular device.
#[test]
fn gpu_driver_finds_its_parts() {
    let Some(device) = Device::from_env() else {
        return;
    };
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = scratch("gpu-driver");
    let parts = dir.join("parts");
    std::fs::create_dir_all(&parts).expect("create a directory");
    let part_source = dir.join("part.c");
    let driver_source = dir.join("driver.c");
    let driver = dir.join("libmn_probe_driver.so");
    std::fs::write(&part_source, PROBE_PART).expect("write a source file");
    std::fs::write(&driver_source, PROBE_DRIVER).expect("write a source file");
    cc(&[
        "-shared".as_ref(),
        "-fPIC".as_ref(),
        part_source.as_os_str(),
        "-o".as_ref(),
        parts.join("libmn_probe_part.so").as_os_str(),
    ]);
    // The part is found through the driver's runpath and no other way.
    let mut runpath = OsString::from("-Wl,--enable-new-dtags,-rpath,");
    runpath.push(&parts);
    cc(&[
        "-shared".as_ref(),
        "-fPIC".as_ref(),
        driver_source.as_os_str(),
        "-o".as_ref(),
        driver.as_os_str(),
        &runpath,
    ]);
    let manifest = dir.join("probe.json");
    std::fs::write(
        &manifest,
        format!(
            "{{\"file_format_version\": \"1.0.0\", \
             \"ICD\": {{\"library_path\": {:?}, \"api_version\": \"1.3.0\"}}}}\n",
            driver.to_string_lossy()
        ),
    )
    .expect("write the driver's manifest");

    let source = Path::new(STATS_PROGRAM);
    let builds = Builds::enter();
    let failures = for_each_parallel(&MODES, |mode| {
        let exe = builds.exe(source, *mode)?;
        let mut command = Command::new(&exe);
        match device {
            Device::Software => {
                let mut drivers = OsString::from(&manifest);
                drivers.push(":");
                drivers.push(software_driver());
                command
                    .env("VK_DRIVER_FILES", drivers)
                    .env_remove("VK_ADD_DRIVER_FILES")
                    .env("MIDNIGHT_GPU", "software");
            }
            Device::Hardware => {
                // The loader ignores `VK_ADD_DRIVER_FILES` while
                // `VK_DRIVER_FILES` is set.
                match std::env::var_os("VK_DRIVER_FILES") {
                    Some(chosen) => {
                        let mut drivers = OsString::from(&manifest);
                        drivers.push(":");
                        drivers.push(chosen);
                        command.env("VK_DRIVER_FILES", drivers);
                    }
                    None => {
                        command.env("VK_ADD_DRIVER_FILES", &manifest);
                    }
                }
                command.env_remove("MIDNIGHT_GPU");
            }
        }
        let output = output_of(&mut command).expect("run program");
        let stderr = text(&output.stderr);
        let label = format!("{STATS_PROGRAM} ({mode:?})");
        if !output.status.success() {
            return Err(format!(
                "{label}: exited with {:?}\n--- stderr\n{stderr}---",
                output.status.code()
            ));
        }
        if stderr.contains("probe driver: part missing") {
            return Err(format!(
                "{label}: a driver could not open its own library by name\n--- stderr\n{stderr}---"
            ));
        }
        if !stderr.contains("probe driver: part found") {
            return Err(format!(
                "{label}: the stand-in driver was not loaded\n--- stderr\n{stderr}---"
            ));
        }
        Ok(())
    });
    report("runs with a stand-in driver", MODES.len(), failures);
}

#[test]
fn stats_lines_are_read() {
    let counts = |numbers: [u64; 6]| Counts {
        uploads: numbers[0],
        downloads: numbers[1],
        rows_up: numbers[2],
        rows_down: numbers[3],
        submissions: numbers[4],
        waits: numbers[5],
    };
    assert_eq!(
        parse_stats("0: 3 uploads, 1 download, 2 rows up, 1 row down, 2 submissions, 1 wait"),
        Some((0, counts([3, 1, 2, 1, 2, 1])))
    );
    assert_eq!(
        parse_stats("12: 1 upload, 0 downloads, 0 rows up, 0 rows down, 1 submission, 0 waits"),
        Some((12, counts([1, 0, 0, 0, 1, 0])))
    );
    assert_eq!(parse_stats("0: 3 uploads, 1 download"), None);
    assert_eq!(
        parse_stats("0: 1 download, 3 uploads, 0 rows up, 0 rows down, 1 submission, 1 wait"),
        None
    );
    assert_eq!(
        parse_stats("0: 3 uploads, 1 download, 2 rows down, 1 row up, 2 submissions, 1 wait"),
        None
    );
    assert_eq!(
        parse_stats("0: 3 uploads, 1 download, 2 rows up, 1 row down, 2 submissions, 1 wait, 4"),
        None
    );
}

/// What a program did within its time limit.
struct TimedRun {
    /// `None` when the program was stopped by a signal or by the limit.
    status: Option<i32>,
    stdout: String,
    stderr: String,
    /// The answers to `MIDNIGHT_DRIVE`'s commands, without their
    /// `midnight: drive: `. They are not in `stderr`.
    drive: String,
    /// Standard error as the program wrote it, answers included.
    raw: String,
    /// The program was still running when the limit passed, and was killed.
    timed_out: bool,
}

/// Runs a command, and kills it when it has not ended after `limit`.
fn run_within(command: &mut Command, limit: Duration) -> TimedRun {
    run_with_input(command, limit, None)
}

/// Runs a command with the file `input` as its standard input, or none,
/// and kills it when it has not ended after `limit`. The limit counts from
/// when it starts, once it has a slot.
fn run_with_input(command: &mut Command, limit: Duration, input: Option<&Path>) -> TimedRun {
    use std::io::Read;
    let stdin = match input {
        Some(path) => Stdio::from(std::fs::File::open(path).expect("open standard input")),
        None => Stdio::null(),
    };
    let _slot = slot();
    let mut child = command
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run program");
    let mut stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    std::thread::scope(|scope| {
        let read_out = scope.spawn(move || {
            let mut bytes = Vec::new();
            let _ = stdout.read_to_end(&mut bytes);
            bytes
        });
        let read_err = scope.spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.read_to_end(&mut bytes);
            bytes
        });
        let started = Instant::now();
        let mut timed_out = false;
        let status = loop {
            if let Some(status) = child.try_wait().expect("wait for program") {
                break status;
            }
            if started.elapsed() >= limit {
                timed_out = true;
                let _ = child.kill();
                break child.wait().expect("wait for program");
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        let raw = text(&read_err.join().expect("read standard error"));
        let (drive, stderr) = split_drive(&raw);
        TimedRun {
            status: if timed_out { None } else { status.code() },
            stdout: text(&read_out.join().expect("read standard output")),
            stderr,
            drive,
            raw,
            timed_out,
        }
    })
}

/// Runs `command` as it is, then again with `MIDNIGHT_FORMAT=json`, and
/// checks that the two say the same: the same status and standard output,
/// a JSON form on standard error, and its lines, written as text, the
/// standard error of the first run. Returns the first run.
fn run_both_forms(command: &mut Command, limit: Duration) -> Result<TimedRun, String> {
    run_both_forms_with_input(command, limit, None)
}

/// As `run_both_forms`, with the file `input` as standard input.
fn run_both_forms_with_input(
    command: &mut Command,
    limit: Duration,
    input: Option<&Path>,
) -> Result<TimedRun, String> {
    let plain = run_with_input(command, limit, input);
    command.env("MIDNIGHT_FORMAT", "json");
    let json = run_with_input(command, limit, input);
    command.env_remove("MIDNIGHT_FORMAT");
    let differs = |what: &str, plain: &str, json: &str| {
        format!("{what} differs in JSON\n--- text\n{plain}--- JSON\n{json}---")
    };
    if plain.status != json.status || plain.stdout != json.stdout {
        return Err(differs(
            &format!("status {:?} or standard output", json.status),
            &plain.stdout,
            &json.stdout,
        ));
    }
    let lines = json_lines::parse_form(&json.raw).map_err(|e| format!("{e}\n{}", json.raw))?;
    let said = json_lines::runtime_text(&lines)?;
    let expected = json_lines::with_leaves(&plain.raw);
    if said != expected {
        return Err(differs("standard error", &expected, &said));
    }
    Ok(plain)
}

/// Whether `MIDNIGHT_TEST_TSAN` asks for the ThreadSanitizer tests.
fn tsan_mode() -> bool {
    std::env::var_os("MIDNIGHT_TEST_TSAN").is_some_and(|value| !value.is_empty())
}

/// How long a run of the pool's stress test may take.
const STRESS_LIMIT: Duration = Duration::from_secs(300);

/// Builds `tests/pool/stress.c` with `runtime/midnight_pool.c`, with
/// ThreadSanitizer when `sanitize`, and runs each of its modes, one after
/// another, plain and with further words. A mode that ends well prints
/// `ok`; `fail` and `hang` must name piece 400 and `swarm` piece 5, the
/// earliest failing one, and exit with status 3. Nothing may be written to
/// standard error, where ThreadSanitizer reports.
fn pool_stress_runs(name: &str, sanitize: bool) {
    let dir = scratch(name);
    let exe = dir.join("stress");
    let mut args: Vec<OsString> = ["-std=c11", "-O2", "-pthread", "-Iruntime"]
        .iter()
        .map(OsString::from)
        .collect();
    args.extend(STRICT_CFLAGS.split_whitespace().map(OsString::from));
    if sanitize {
        args.extend(["-g".into(), "-fsanitize=thread".into()]);
    }
    args.extend([
        "tests/pool/stress.c".into(),
        "runtime/midnight_pool.c".into(),
        "-o".into(),
        exe.clone().into_os_string(),
    ]);
    let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
    cc(&args);

    let passing = [
        ("back", ""),
        ("back", "8,reverse"),
        ("idle", ""),
        ("idle", "4,awake"),
        ("crowd", ""),
        ("crowd", "jitter"),
        ("one", ""),
        ("restart", ""),
        ("restart", "5,reverse,jitter"),
    ];
    let failing = [
        "4",
        "8,reverse",
        "3,jitter",
        "2,awake",
        "1",
        "16,reverse,jitter",
        "64",
    ];
    let mut runs: Vec<(&str, &str, &str, i32)> = passing
        .iter()
        .map(|(mode, words)| (*mode, *words, "ok\n", 0))
        .collect();
    for mode in ["fail", "hang"] {
        runs.extend(
            failing
                .iter()
                .map(|words| (mode, *words, "failed 400\n", 3)),
        );
    }
    for words in [
        "64,jitter",
        "64,jitter",
        "48,reverse,jitter",
        "32",
        "7,awake",
    ] {
        runs.push(("swarm", words, "failed 5\n", 3));
    }
    let mut failures = Vec::new();
    for (mode, words, stdout, status) in &runs {
        let mut command = Command::new(&exe);
        command.arg(mode);
        if !words.is_empty() {
            command.arg(words);
        }
        let run = run_within(&mut command, STRESS_LIMIT);
        if run.timed_out
            || run.status != Some(*status)
            || run.stdout != *stdout
            || !run.stderr.is_empty()
        {
            failures.push(format!(
                "stress {mode} {words}: {}, expected status {status} and `{}`\n\
                 --- stdout\n{}--- stderr\n{}---",
                if run.timed_out {
                    format!("still running after {} s", STRESS_LIMIT.as_secs())
                } else {
                    format!("exited with {:?}", run.status)
                },
                stdout.trim_end(),
                run.stdout,
                run.stderr
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("runs of the pool's stress test", runs.len(), failures);
}

/// The thread pool on its own.
#[test]
fn pool_stress() {
    pool_stress_runs("pool-stress", false);
}

/// The thread pool on its own, under ThreadSanitizer.
#[test]
fn tsan_pool_stress() {
    if !tsan_mode() {
        return;
    }
    pool_stress_runs("tsan-pool-stress", true);
    note("tsan_pool_stress: every mode of tests/pool/stress.c, with no report");
}

/// The settings of `MIDNIGHT_THREADS` that every program with a loop that
/// can be split runs under.
const THREAD_SETTINGS: [&str; 6] = [
    "1",
    "4",
    "3,small",
    "7,small,reverse",
    "64,small,jitter",
    "2,small,awake",
];

/// The settings the ThreadSanitizer builds run under.
const TSAN_SETTINGS: [&str; 2] = ["4,small", "7,small,reverse"];

/// How long a run of a program that must stop with an error may take.
const PANIC_LIMIT: Duration = Duration::from_secs(10);
/// How long any other run of a test program may take.
const RUN_LIMIT: Duration = Duration::from_secs(300);

/// Whether a program has a loop that can be split across threads:
/// `midnight loops` says `gpu` or `cores` of one.
fn can_split(source: &Path) -> bool {
    let output = midnight()
        .arg("loops")
        .arg(source)
        .output()
        .expect("run midnight");
    output.status.success()
        && text(&output.stdout)
            .lines()
            .any(|line| line.ends_with("  gpu") || line.ends_with("  cores"))
}

/// The programs of `tests/run`, `examples` and `tests/panic`, and the
/// reference solutions of the eval tasks, that have a loop that can be
/// split, each with whether it must stop with an error.
fn split_programs() -> Vec<(PathBuf, bool)> {
    let mut found = Vec::new();
    for (sources, stops) in [
        (programs("tests/run"), false),
        (examples(), false),
        (programs("tests/panic"), true),
    ] {
        found.extend(
            sources
                .into_iter()
                .filter(|source| can_split(source))
                .map(|source| (source, stops)),
        );
    }
    found
}

/// Runs a built program once for each setting of `MIDNIGHT_THREADS`, with
/// no GPU device. A program that `stops` must exit 1 within ten seconds
/// with exactly `NAME.err`, and print what it prints under the first
/// setting; any other must exit 0, print exactly `NAME.out` and write
/// nothing to standard error.
fn run_with_threads(
    exe: &Path,
    source: &Path,
    stops: bool,
    how: &str,
    settings: &[&str],
) -> Result<(), String> {
    let read = |extension: &str| {
        let path = source.with_extension(extension);
        std::fs::read_to_string(&path).map_err(|error| {
            format!(
                "{}: can't read {}: {error}",
                source.display(),
                path.display()
            )
        })
    };
    let (status, expected_stderr, limit) = if stops {
        (1, read("err")?, PANIC_LIMIT)
    } else {
        (0, String::new(), RUN_LIMIT)
    };
    let mut expected_stdout = if stops { None } else { Some(read("out")?) };
    let mut expected_draws = if source.with_extension("draws").exists() {
        Some(read("draws")?)
    } else {
        None
    };
    let mut expected_queries = if source.with_extension("queries").exists() {
        Some(read("queries")?)
    } else {
        None
    };
    for setting in settings {
        let label = format!("{} ({how}, MIDNIGHT_THREADS={setting})", source.display());
        let mut command = on_cpu(exe, source);
        command.env("MIDNIGHT_THREADS", setting);
        let run = run_within(&mut command, limit);
        if run.timed_out {
            return Err(format!(
                "{label}: still running after {} s\n--- stdout\n{}--- stderr\n{}---",
                limit.as_secs(),
                run.stdout,
                run.stderr
            ));
        }
        if run.status != Some(status) {
            return Err(format!(
                "{label}: exited with {:?}, expected {status}\n--- stdout\n{}--- stderr\n{}---",
                run.status, run.stdout, run.stderr
            ));
        }
        if run.stderr != expected_stderr {
            return Err(format!(
                "{label}: standard error differs\n--- expected\n{expected_stderr}--- actual\n{}---",
                run.stderr
            ));
        }
        match &expected_stdout {
            Some(expected) if *expected != run.stdout => {
                return Err(format!(
                    "{label}: standard output differs\n--- expected\n{expected}--- actual\n{}---",
                    run.stdout
                ));
            }
            Some(_) => {}
            None => expected_stdout = Some(run.stdout),
        }
        let draws = draws_answers(&run.drive);
        match &expected_draws {
            Some(expected) if *expected != draws => {
                return Err(format!(
                    "{label}: the answers of `draws` differ\n--- expected\n{expected}--- actual\n{draws}---"
                ));
            }
            Some(_) => {}
            None => expected_draws = Some(draws),
        }
        let queries = query_answers(&run.drive);
        match &expected_queries {
            Some(expected) if *expected != queries => {
                return Err(format!(
                    "{label}: the answers of `query` and `resource` differ\n--- expected\n{expected}--- actual\n{queries}---"
                ));
            }
            Some(_) => {}
            None => expected_queries = Some(queries),
        }
    }
    Ok(())
}

/// What a program says on standard error with `info` in `MIDNIGHT_THREADS`
/// starts with.
const THREADS_SAID: &str = "midnight: threads: ";

/// Every program of `tests/run` with a `NAME.split` file, run with
/// `MIDNIGHT_THREADS=4,small,info`, says it has four threads and then
/// exactly the lines of that file, one for each loop the first time it is
/// split: so a loop that is meant to run in pieces and does not fails
/// here. With `UPDATE_EXPECT=1` the release run writes the file.
#[test]
fn splits_match_expected() {
    let sources: Vec<PathBuf> = programs("tests/run")
        .into_iter()
        .filter(|source| source.with_extension("split").exists())
        .collect();
    assert!(
        !sources.is_empty(),
        "no program with a .split file under tests/run of the working directory"
    );
    let builds = Builds::enter();
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        let exe = builds.exe(source, *mode)?;
        let label = format!("{} ({mode:?})", source.display());
        let mut command = on_cpu(&exe, source);
        command.env("MIDNIGHT_THREADS", "4,small,info");
        let run = run_both_forms(&mut command, RUN_LIMIT).map_err(|e| format!("{label}: {e}"))?;
        let said = run.stderr.strip_prefix(&format!("{THREADS_SAID}4\n"));
        let lines: Option<String> = said.and_then(|said| {
            said.split_inclusive('\n')
                .map(|line| line.strip_prefix(THREADS_SAID))
                .collect()
        });
        let (Some(0), Some(lines)) = (run.status, lines) else {
            return Err(format!(
                "{label}: exited with {:?}\n--- stderr\n{}---",
                run.status, run.stderr
            ));
        };
        let expected = std::fs::read_to_string(source.with_extension("out"))
            .map_err(|error| format!("{label}: can't read the expected output: {error}"))?;
        if run.stdout != expected {
            return Err(format!(
                "{label}: standard output differs\n--- expected\n{expected}--- actual\n{}---",
                run.stdout
            ));
        }
        if update_expect() && *mode == Mode::Debug {
            return Ok(());
        }
        expect(
            &source.with_extension("split"),
            &lines,
            "the lines about split loops",
        )
        .map_err(|message| format!("{label}: {message}"))
    });
    report("runs that list their split loops", jobs.len(), failures);
}

/// Every program with a loop that can be split gives its expected output
/// for every setting of `MIDNIGHT_THREADS`, as a release and as a debug
/// build.
#[test]
fn thread_programs() {
    let sources = split_programs();
    assert!(
        !sources.is_empty(),
        "no program with a loop that can be split under tests/ and examples/ of the working directory"
    );
    let builds = Builds::enter();
    let jobs: Vec<(&(PathBuf, bool), Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let failures = for_each_parallel(&jobs, |((source, stops), mode)| {
        let exe = builds.exe(source, *mode)?;
        run_with_threads(&exe, source, *stops, &format!("{mode:?}"), &THREAD_SETTINGS)
    });
    report("programs under several thread counts", jobs.len(), failures);
}

/// Every program with a loop that can be split, built in release mode with
/// ThreadSanitizer, gives its expected output with no report.
#[test]
fn tsan_programs() {
    if !tsan_mode() {
        return;
    }
    let sources = split_programs();
    assert!(
        !sources.is_empty(),
        "no program with a loop that can be split under tests/ and examples/ of the working directory"
    );
    let dir = scratch("tsan");
    let jobs: Vec<(usize, &(PathBuf, bool))> = sources.iter().enumerate().collect();
    let failures = for_each_parallel(&jobs, |(index, (source, stops))| {
        let stem = source.file_stem().unwrap().to_string_lossy();
        let exe = dir.join(format!("{index}-{stem}"));
        let output = output_of(midnight().arg("build").arg(source).arg("-o").arg(&exe).env(
            "MIDNIGHT_CFLAGS",
            format!("{STRICT_CFLAGS} -g -fsanitize=thread"),
        ))
        .expect("run midnight");
        if !output.status.success() {
            return Err(format!(
                "{} (ThreadSanitizer): build failed\n{}",
                source.display(),
                text(&output.stderr)
            ));
        }
        run_with_threads(&exe, source, *stops, "ThreadSanitizer", &TSAN_SETTINGS)
    });
    let _ = std::fs::remove_dir_all(&dir);
    report("programs under ThreadSanitizer", jobs.len(), failures);
    note(&format!(
        "tsan_programs: {} programs, each with MIDNIGHT_THREADS={}, with no report",
        jobs.len(),
        TSAN_SETTINGS.join(" and ")
    ));
}

/// Builds a program in release mode and runs it with no GPU device and
/// `MIDNIGHT_THREADS` set to `threads`. Returns what it wrote to standard
/// error; it must exit 0 and print `NAME.out`.
fn threads_said(builds: &Builds, source: &Path, threads: &str) -> String {
    let exe = builds
        .exe(source, Mode::Release)
        .unwrap_or_else(|message| panic!("{message}"));
    let mut command = on_cpu(&exe, source);
    command.env("MIDNIGHT_THREADS", threads);
    let run = run_both_forms(&mut command, RUN_LIMIT)
        .unwrap_or_else(|message| panic!("{}: {message}", source.display()));
    let expected = std::fs::read_to_string(source.with_extension("out")).expect("read .out");
    assert_eq!(
        (run.status, run.stdout.as_str()),
        (Some(0), expected.as_str()),
        "{} with MIDNIGHT_THREADS={threads}\n{}",
        source.display(),
        run.stderr
    );
    run.stderr
}

/// The size of a piece and the number of threads follow the work of a
/// loop. The first loop of `tests/run/cores_emit.12am` has 30,000 rows of
/// weight 59: pieces of 25,000 / 59 = 423 rows, so 71 of them, and one
/// thread for every 200,000 of its 1,770,000 of work, so 8, or as many as
/// there are. Its second loop, 15,993 rows of weight 19, has less than
/// 800,000 of work and is not split.
#[test]
fn pieces_and_threads_follow_the_work() {
    let builds = Builds::enter();
    let source = Path::new("tests/run/cores_emit.12am");
    let split = "tests/run/cores_emit.12am:28: 30000 rows in 71 pieces on";
    assert_eq!(
        threads_said(&builds, source, "16,info"),
        format!("{THREADS_SAID}16\n{THREADS_SAID}{split} 8 threads\n")
    );
    assert_eq!(
        threads_said(&builds, source, "4,info"),
        format!("{THREADS_SAID}4\n{THREADS_SAID}{split} 4 threads\n")
    );
    assert_eq!(
        threads_said(&builds, source, "1,info"),
        format!("{THREADS_SAID}1\n")
    );
}

/// A program with a window that opens it, lets ticks run until it is
/// closed, and ticks twice more.
const DRIVEN: &str = "\
Window.open(\"driven\", 100, 100)
World.run
World.tick
World.tick
";

/// Builds `text` in release mode as `dir/NAME` and returns its path.
fn build_text(dir: &Path, name: &str, text: &str) -> PathBuf {
    let source = dir.join(format!("{name}.12am"));
    std::fs::write(&source, text).expect("write a test program");
    let exe = dir.join(name);
    build(&source, &exe, Mode::Release).unwrap_or_else(|message| panic!("{message}"));
    exe
}

/// Runs a program with no device, `MIDNIGHT_WINDOW` set to `words` and the
/// commands in `commands`, written to `dir/NAME.drive`, in both forms.
/// Returns the run and the name of the file of commands.
fn drive(dir: &Path, exe: &Path, name: &str, words: &str, commands: &str) -> (TimedRun, String) {
    let file = dir.join(format!("{name}.drive"));
    std::fs::write(&file, commands).expect("write commands");
    let mut command = Command::new(exe);
    command
        .env("MIDNIGHT_GPU", "off")
        .env("MIDNIGHT_WINDOW", words)
        .env("MIDNIGHT_DRIVE", &file);
    no_display(&mut command);
    let run = run_both_forms(&mut command, PANIC_LIMIT)
        .unwrap_or_else(|message| panic!("{name}: {message}"));
    (run, file.to_string_lossy().into_owned())
}

/// Every program of `tests/run`, `examples` and `tests/panic`, in both
/// build modes and both forms: with `MIDNIGHT_FORMAT=json` it prints what
/// it prints without, and its standard error is that of the text form as
/// JSON lines.
#[test]
fn programs_in_json() {
    let builds = Builds::enter();
    let mut sources = programs("tests/run");
    sources.extend(examples());
    sources.extend(programs("tests/panic"));
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        let label = |message: String| format!("{} ({mode:?}): {message}", source.display());
        let exe = builds.exe(source, *mode)?;
        // With `info`, a GPU program also says it has no device and runs
        // each block on the CPU.
        let mut command = on_cpu(&exe, source);
        command.env("MIDNIGHT_GPU", "off,info");
        let run = run_both_forms(&mut command, RUN_LIMIT).map_err(label)?;
        let out = source.with_extension("out");
        if out.exists() && std::fs::read_to_string(&out).unwrap() != run.stdout {
            return Err(label("standard output differs from its `.out`".to_string()));
        }
        Ok(())
    });
    report("programs in JSON", jobs.len(), failures);
}

/// Builds `tests/runtime/lines.c` in release mode, or with `MN_DEBUG`.
fn build_lines(dir: &Path, debug: bool) -> PathBuf {
    let exe = dir.join(if debug { "lines-debug" } else { "lines" });
    let mut args: Vec<OsString> = ["-std=c11", "-pthread", "-ffp-contract=off"]
        .map(OsString::from)
        .to_vec();
    args.push(if debug { "-DMN_DEBUG" } else { "-O2" }.into());
    args.extend(STRICT_CFLAGS.split_whitespace().map(OsString::from));
    args.extend([
        "-o".into(),
        exe.clone().into(),
        "tests/runtime/lines.c".into(),
        "runtime/midnight_rt.c".into(),
        "runtime/midnight_drive.c".into(),
        "-lm".into(),
    ]);
    let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
    cc(&args);
    exe
}

/// Each finite `Float32`'s text reads back as the same value through
/// `strtof` and through `strtod` rounded to 32 bits, and no text with
/// fewer significant digits does both: every pattern with
/// `MIDNIGHT_TEST_FLOAT32=1`, otherwise every power of two, the two values
/// the rule changes and a million others.
#[test]
fn float32_text_round_trips() {
    let dir = scratch("float32");
    let exe = build_lines(&dir, false);
    let all = std::env::var_os("MIDNIGHT_TEST_FLOAT32").is_some();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let output = Command::new(&exe)
        .args(["float32", if all { "all" } else { "sample" }])
        .arg(threads.to_string())
        .output()
        .expect("run the Float32 check");
    let said = text(&output.stdout);
    assert!(output.status.success(), "{said}{}", text(&output.stderr));
    note(said.trim_end());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ordinary 64-bit `mn_sin`, `mn_cos`, `mn_tan` and `mn_atan2` pass all
/// special-value, subnormal, symmetry, monotonicity, Kahan and TMD checks
/// with bit-identical output across release, debug (ASan/UBSan), software
/// `NO_FMA` and hardware FMA builds.
#[test]
fn trig64_is_exact_across_modes() {
    let dir = scratch("trig64");
    #[cfg(target_arch = "x86_64")]
    let configs: &[(&str, &[&str])] = &[
        ("release", &["-O2", "-march=x86-64-v3"]),
        (
            "debug",
            &[
                "-O0",
                "-g",
                "-fsanitize=address,undefined",
                "-march=x86-64-v3",
            ],
        ),
        ("no_fma", &["-O2", "-march=x86-64"]),
        ("fma", &["-O2", "-mfma"]),
    ];
    #[cfg(not(target_arch = "x86_64"))]
    let configs: &[(&str, &[&str])] = &[
        ("release", &["-O2"]),
        ("debug", &["-O0", "-g", "-fsanitize=address,undefined"]),
        ("no_fma", &["-O2", "-DMN_TRIG_NO_FMA"]),
        ("fma", &["-O2"]),
    ];
    let mut reference: Option<String> = None;
    for &(name, extra) in configs {
        let exe = dir.join(format!("trig64-{name}"));
        let mut args: Vec<OsString> = ["-std=c11", "-ffp-contract=off"]
            .map(OsString::from)
            .to_vec();
        args.extend(extra.iter().map(OsString::from));
        args.extend(STRICT_CFLAGS.split_whitespace().map(OsString::from));
        args.extend([
            "-o".into(),
            exe.clone().into(),
            "tests/runtime/trig64.c".into(),
            "runtime/midnight_trig.c".into(),
            "-lm".into(),
        ]);
        let args_ref: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
        cc(&args_ref);
        let output = Command::new(&exe)
            .output()
            .unwrap_or_else(|e| panic!("run trig64-{name}: {e}"));
        let stdout = text(&output.stdout);
        let stderr = text(&output.stderr);
        assert!(
            output.status.success(),
            "trig64-{name} failed:\n{stdout}{stderr}"
        );
        if let Some(ref want) = reference {
            assert_eq!(
                &stdout, want,
                "trig64-{name} differed from release:\nwant: {want}\ngot:  {stdout}"
            );
        } else {
            note(stdout.trim_end());
            reference = Some(stdout);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lines no program can be made to write on demand, in both forms: a
/// GPU error, a window error, running out of memory (the runtime's and the
/// pool's) and buffers alive at exit.
#[test]
fn lines_no_program_writes_on_demand() {
    let dir = scratch("lines");
    let exe = build_lines(&dir, true);
    let first = "{\"kind\":\"midnight\",\"format\":3,\"version\":\"test\"}\n";
    for (mode, status, text_line, json_line) in [
        (
            "gpu_error",
            Some(70),
            "midnight: GPU error: lost the device\n",
            "{\"kind\":\"gpu_error\",\"message\":\"lost the device\"}\n",
        ),
        (
            "window_error",
            Some(70),
            "midnight: window error: lost the \"window\"\n",
            "{\"kind\":\"window_error\",\"message\":\"lost the \\\"window\\\"\"}\n",
        ),
        (
            "pictures_limit",
            Some(70),
            "midnight: GPU error: the device can't hold the program's pictures\n",
            "{\"kind\":\"gpu_error\",\"message\":\"the device can't hold the program's pictures\"}\n",
        ),
        (
            "out_of_memory",
            None,
            "midnight: out of memory\n",
            "{\"kind\":\"out_of_memory\"}\n",
        ),
        (
            "buffers_alive",
            Some(70),
            "midnight: 1 buffer still alive at exit\n",
            "{\"kind\":\"buffers_alive\",\"count\":1}\n",
        ),
    ] {
        let run = |format: &str| {
            let output = Command::new(&exe)
                .arg(mode)
                .env("MIDNIGHT_FORMAT", format)
                .output()
                .expect("run the lines");
            (output.status.code(), text(&output.stderr))
        };
        assert_eq!(run("text"), (status, text_line.to_string()), "{mode}");
        assert_eq!(
            run("json"),
            (status, format!("{first}{json_line}")),
            "{mode}"
        );
    }

    let pool = dir.join("pool-line");
    cc(&[
        OsStr::new("-std=c11"),
        OsStr::new("-pthread"),
        OsStr::new("-o"),
        pool.as_os_str(),
        OsStr::new("tests/runtime/pool_line.c"),
    ]);
    for (word, line) in [
        ("json", "{\"kind\":\"out_of_memory\"}\n"),
        ("text", "midnight: out of memory\n"),
    ] {
        let output = Command::new(&pool)
            .arg(word)
            .output()
            .expect("run the pool line");
        assert_eq!(
            (output.status.code(), text(&output.stderr).as_str()),
            (None, line)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `MIDNIGHT_FORMAT` takes `text` or `json`; any other value is reported
/// once and the program writes text.
#[test]
fn the_format_variable_takes_one_word() {
    let builds = Builds::enter();
    let exe = builds
        .exe(Path::new("examples/hello.12am"), Mode::Release)
        .unwrap_or_else(|message| panic!("{message}"));
    let run = |value: &str| {
        let output = Command::new(&exe)
            .env("MIDNIGHT_FORMAT", value)
            .output()
            .expect("run hello");
        (text(&output.stdout), text(&output.stderr))
    };
    let plain = run("text");
    assert_eq!(plain.1, "");
    assert_eq!(run(""), plain);
    for value in ["JSON", "json,text", "xml"] {
        assert_eq!(
            run(value),
            (
                plain.0.clone(),
                format!("midnight: MIDNIGHT_FORMAT: unknown word `{value}`\n")
            ),
            "{value}"
        );
    }
    let (stdout, stderr) = run("json");
    assert_eq!(stdout, plain.0);
    assert_eq!(json_lines::parse_form(&stderr), Ok(vec![]));
}

/// `midnight run --format json` writes the compiler's lines, then the
/// program's, which begin with its own first line; `--format text` takes
/// `MIDNIGHT_FORMAT` away from the program.
#[test]
fn run_passes_the_format() {
    let output = midnight()
        .args(["run", "tests/run/gpu_transfers.12am", "--format", "json"])
        .env("MIDNIGHT_GPU", "off,bogus")
        .env_remove("MIDNIGHT_GPU_FLAGS")
        .env_remove("MIDNIGHT_FORMAT")
        .output()
        .expect("run midnight");
    assert_eq!(output.status.code(), Some(0));
    let stderr = text(&output.stderr);
    let first = json_first_line();
    let (compiler, program) = stderr[first.len()..]
        .split_once(&first)
        .unwrap_or_else(|| panic!("no second first line:\n{stderr}"));
    assert!(stderr.starts_with(&first), "{stderr}");
    assert!(compiler.contains("\"kind\":\"no_flags\""), "{compiler}");
    assert_eq!(
        program,
        "{\"kind\":\"unknown_word\",\"variable\":\"MIDNIGHT_GPU\",\"word\":\"bogus\"}\n"
    );
    let output = midnight()
        .args(["run", "tests/run/gpu_transfers.12am", "--format", "text"])
        .env("MIDNIGHT_GPU", "off,bogus")
        .env("MIDNIGHT_FORMAT", "json")
        .output()
        .expect("run midnight");
    let stderr = text(&output.stderr);
    assert!(
        stderr.ends_with("midnight: MIDNIGHT_GPU: unknown word `bogus`\n"),
        "{stderr}"
    );
    assert!(!stderr.contains('{'), "{stderr}");
}

/// Each wrong command of `drive_errors`: the commands, the answers before
/// the error, and the error after the file's name.
const DRIVE_ERRORS: &[(&str, &str, &str)] = &[
    ("tick\nfly\n", "tick\n", "2: unknown command `fly`"),
    (
        "tick 0\n",
        "",
        "1: `tick` takes a number of ticks from 1 up, or nothing",
    ),
    (
        "tick two\n",
        "",
        "1: `tick` takes a number of ticks from 1 up, or nothing",
    ),
    (
        "tick 1 2\n",
        "",
        "1: `tick` takes a number of ticks from 1 up, or nothing",
    ),
    (
        "# a comment\n\nresize 10\n",
        "",
        "3: `resize` takes a width and a height in points, each from 1 to 8192",
    ),
    (
        "resize 0 10\n",
        "",
        "1: `resize` takes a width and a height in points, each from 1 to 8192",
    ),
    (
        "resize 8193 10\n",
        "",
        "1: `resize` takes a width and a height in points, each from 1 to 8192",
    ),
    (
        "resize 10 10 10\n",
        "",
        "1: `resize` takes a width and a height in points, each from 1 to 8192",
    ),
    ("scale 0.4\n", "", "1: `scale` takes a number from 0.5 to 4"),
    (
        "scale 4.01\n",
        "",
        "1: `scale` takes a number from 0.5 to 4",
    ),
    ("scale 1e2\n", "", "1: `scale` takes a number from 0.5 to 4"),
    ("scale -1\n", "", "1: `scale` takes a number from 0.5 to 4"),
    ("scale\n", "", "1: `scale` takes a number from 0.5 to 4"),
    (
        "scale 4\nresize 4000 10\n",
        "scale 4\n",
        "2: a frame of 16000x40 pixels is larger than 8192 by 8192",
    ),
    ("close now\n", "", "1: `close` takes nothing"),
    ("capture\n", "", "1: `capture` takes the name of a file"),
    (
        "capture frame.png\n",
        "",
        "1: can't capture: the program has no device",
    ),
    (
        "close\ntick\ncapture frame.png\n",
        "close\ntick\n",
        "3: can't capture: no window is open",
    ),
    (
        "draws all\n",
        "",
        "1: `draws` takes nothing, or `from` and a draw number",
    ),
    (
        "draws from\n",
        "",
        "1: draws: `from` takes a draw number from 0 up",
    ),
    (
        "draws from -1\n",
        "",
        "1: draws: `from` takes a draw number from 0 up",
    ),
    (
        "draws from 1 2\n",
        "",
        "1: `draws` takes nothing, or `from` and a draw number",
    ),
    (
        "draws to 1\n",
        "",
        "1: `draws` takes nothing, or `from` and a draw number",
    ),
    ("quit now\n", "", "1: `quit` takes nothing"),
    (
        "close\ntick\ndraws\n",
        "close\ntick\n",
        "3: can't list the draws: no window is open",
    ),
    (
        "render -0\n",
        "",
        "1: `render` takes nothing, or a number from 0 to 1",
    ),
    (
        "render -0.0\n",
        "",
        "1: `render` takes nothing, or a number from 0 to 1",
    ),
    (
        "render -0.1\n",
        "",
        "1: `render` takes nothing, or a number from 0 to 1",
    ),
    (
        "render 1.1\n",
        "",
        "1: `render` takes nothing, or a number from 0 to 1",
    ),
    (
        "render foo\n",
        "",
        "1: `render` takes nothing, or a number from 0 to 1",
    ),
    (
        "render 0.1 0.2\n",
        "",
        "1: `render` takes nothing, or a number from 0 to 1",
    ),
    (
        "close\ntick\nrender\n",
        "close\ntick\n",
        "3: can't `render`: no window is open",
    ),
    // The keyboard and the mouse: names and numbers first.
    ("key Q2\n", "", "1: `Q2` is not a key"),
    ("key a\n", "", "1: `a` is not a key"),
    (
        "key\n",
        "",
        "1: `key` takes `down` or `up` and a key, or a key",
    ),
    (
        "key press A\n",
        "",
        "1: `key` takes `down` or `up` and a key, or a key",
    ),
    ("mouse Middle2\n", "", "1: `Middle2` is not a mouse button"),
    ("mouse down left\n", "", "1: `left` is not a mouse button"),
    (
        "mouse\n",
        "",
        "1: `mouse` takes `move` and a position, `down` or `up` and a button, `leave`, or a button",
    ),
    (
        "mouse move 1.123456789 3\n",
        "",
        "1: `mouse move` takes a position in points, each a number from -8192 to 8192",
    ),
    (
        "mouse move 1. 3\n",
        "",
        "1: `mouse move` takes a position in points, each a number from -8192 to 8192",
    ),
    (
        "mouse move 3 .5\n",
        "",
        "1: `mouse move` takes a position in points, each a number from -8192 to 8192",
    ),
    (
        "mouse move -8192.00000001 3\n",
        "",
        "1: `mouse move` takes a position in points, each a number from -8192 to 8192",
    ),
    (
        "mouse move 1e2 3\n",
        "",
        "1: `mouse move` takes a position in points, each a number from -8192 to 8192",
    ),
    (
        "mouse move 3\n",
        "",
        "1: `mouse move` takes a position in points, each a number from -8192 to 8192",
    ),
    (
        "scroll 1001 0\n",
        "",
        "1: `scroll` takes two numbers of notches, each from -1000 to 1000",
    ),
    (
        "scroll +1 0\n",
        "",
        "1: `scroll` takes two numbers of notches, each from -1000 to 1000",
    ),
    (
        "scroll 1\n",
        "",
        "1: `scroll` takes two numbers of notches, each from -1000 to 1000",
    ),
    ("blur now\n", "", "1: `blur` takes nothing"),
    ("focus now\n", "", "1: `focus` takes nothing"),
    ("blur\nkey down Nope\n", "blur\n", "2: `Nope` is not a key"),
    // Then the focus.
    (
        "blur\nkey A\n",
        "blur\n",
        "2: `key A` while the window does not have the focus",
    ),
    (
        "blur\nkey up A\n",
        "blur\n",
        "2: `key up A` while the window does not have the focus",
    ),
    (
        "close\nkey down A\n",
        "close\n",
        "2: `key down A` while the window does not have the focus",
    ),
    // Then what is held.
    (
        "key down A\nkey down A\n",
        "key down A\n",
        "2: `A` is already down",
    ),
    (
        "key down A\nkey A\n",
        "key down A\n",
        "2: `A` is already down",
    ),
    ("key up A\n", "", "1: `A` is already up"),
    (
        "key down A\nblur\nfocus\nkey up A\n",
        "key down A\nblur\nfocus\n",
        "4: `A` is already up",
    ),
    (
        "mouse move 3 3\nmouse down Left\nmouse Left\n",
        "mouse move 3 3\nmouse down Left\n",
        "3: `Left` is already down",
    ),
    ("mouse up Back\n", "", "1: `Back` is already up"),
    // Then the pointer.
    (
        "mouse move 100 3\n",
        "",
        "1: `mouse move 100 3` is outside the window of 100x100 points while no button is held; a pointer that leaves is `mouse leave`",
    ),
    (
        "mouse move 5 5\nmouse down Left\nmouse move 200 -3\nmouse up Left\nmouse move 300 3\n",
        "mouse move 5 5\nmouse down Left\nmouse move 200 -3\nmouse up Left\n",
        "5: `mouse move 300 3` is outside the window of 100x100 points while no button is held; a pointer that leaves is `mouse leave`",
    ),
    (
        "mouse Left\n",
        "",
        "1: `mouse Left` while the pointer is not over the window and no button is held",
    ),
    (
        "mouse move 3 3\nmouse leave\nmouse down Right\n",
        "mouse move 3 3\nmouse leave\n",
        "3: `mouse down Right` while the pointer is not over the window and no button is held",
    ),
    (
        "mouse move 50 50\nresize 40 40\nmouse Left\n",
        "mouse move 50 50\nresize 40 40\n",
        "3: `mouse Left` while the pointer is not over the window and no button is held",
    ),
    (
        "mouse leave\n",
        "",
        "1: `mouse leave` while the pointer is not over the window",
    ),
    (
        "mouse move 3 3\nmouse leave\nmouse leave\n",
        "mouse move 3 3\nmouse leave\n",
        "3: `mouse leave` while the pointer is not over the window",
    ),
    // Then the focus commands.
    ("focus\n", "", "1: `focus` while the window has the focus"),
    (
        "blur\nblur\n",
        "blur\n",
        "2: `blur` while the window does not have the focus",
    ),
    // The window's commands once it has closed: after the program ends,
    // and between the ticks after `World.run`, which wait for commands.
    (
        "close\ntick 5\nclose\n",
        "close\ntick 5: the program ended after 3 ticks\n",
        "3: can't `close`: no window is open",
    ),
    (
        "close\ntick\ntick\nkey down A\n",
        "close\ntick\ntick\n",
        "4: can't `key down A`: no window is open",
    ),
    (
        "close\ntick\nresize 0 0\n",
        "close\ntick\n",
        "3: can't `resize 0 0`: no window is open",
    ),
    (
        "close\ntick\ndraws\n",
        "close\ntick\n",
        "3: can't list the draws: no window is open",
    ),
    (
        "close\ntick\ncapture\n",
        "close\ntick\n",
        "3: can't capture: no window is open",
    ),
];

/// Every way a command can be wrong stops the program with status 1 and a
/// line that names the file and the line, after the answers to the
/// commands before it.
#[test]
fn drive_errors() {
    let dir = scratch("drive-errors");
    let exe = build_text(&dir, "driven", DRIVEN);
    let cases = DRIVE_ERRORS;
    let mut failures = Vec::new();
    for (index, (commands, answers, error)) in cases.iter().enumerate() {
        let (run, file) = drive(&dir, &exe, &format!("case{index}"), "headless", commands);
        let expected = format!("{answers}{file}:{error}\n");
        if run.status != Some(1) || run.drive != expected || !run.stderr.is_empty() {
            failures.push(format!(
                "{commands:?}: exited with {:?}\n--- expected\n{expected}--- answers\n{}--- stderr\n{}---",
                run.status, run.drive, run.stderr
            ));
        }
    }
    // A program that never opens its window takes no command of the window
    // when it ends, and says so before it would ask for `headless`.
    let quiet = build_text(&dir, "quiet", "Window.background = Color(1, 2, 3)\n");
    let (run, file) = drive(&dir, &quiet, "shown", "", "resize 10 10\n");
    let expected = format!("{file}:1: can't `resize 10 10`: no window is open\n");
    if run.status != Some(1) || run.drive != expected {
        failures.push(format!(
            "resize with no window open: exited with {:?}\n--- expected\n{expected}--- answers\n{}---",
            run.status, run.drive
        ));
    }
    // A file that can't be opened.
    let missing = dir.join("missing").join("commands");
    let mut command = Command::new(&exe);
    command
        .env("MIDNIGHT_GPU", "off")
        .env("MIDNIGHT_WINDOW", "headless")
        .env("MIDNIGHT_DRIVE", &missing);
    let run = run_within(&mut command, PANIC_LIMIT);
    let expected = format!(
        "can't open {}: No such file or directory\n",
        missing.display()
    );
    if run.status != Some(1) || run.drive != expected {
        failures.push(format!(
            "a missing file: exited with {:?}\n--- expected\n{expected}--- answers\n{}---",
            run.status, run.drive
        ));
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("command errors", cases.len() + 2, failures);
}

/// Each command is answered with the command as written, `tick` when its
/// last tick has finished or with the ticks that ran when the program
/// ended first; when the program ends the commands up to the next `tick`
/// are carried out, and that `tick` is not.
#[test]
fn drive_answers() {
    let dir = scratch("drive-answers");
    let exe = build_text(&dir, "driven", DRIVEN);
    let (run, _) = drive(
        &dir,
        &exe,
        "ended",
        "headless",
        "  tick   2  \n# no answer\n\nclose\ntick 5\n",
    );
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    assert_eq!(
        run.drive,
        "tick   2\nclose\ntick 5: the program ended after 3 ticks\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `draws` lists at most 100 draws, and `draws from N` lists from draw
/// `N`, numbered among the draws it lists: the first page of
/// `tests/run/draws_pages.12am`, whose 375 rows draw for two in three, a
/// middle and a last page, and pages from past the end, each with the
/// background line and the first draw of the page in its place.
#[test]
fn draws_from() {
    let dir = scratch("draws-from");
    let source = Path::new("tests/run/draws_pages.12am");
    let builds = Builds::enter();
    let exe = builds
        .exe(source, Mode::Release)
        .unwrap_or_else(|message| panic!("{message}"));
    let commands = std::fs::read_to_string(source.with_extension("drive")).expect("read commands");
    let (run, _) = drive(&dir, &exe, "pages", "headless", &commands);
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    // The first draw of a page listed from `k`: row `k + k / 2 + 1`.
    let pages = [
        ("draws: 1 tick, 64x64, 250 draws, 0 to 99", 100, Some(1)),
        (
            "draws from 100: 1 tick, 64x64, 250 draws, 100 to 199",
            100,
            Some(151),
        ),
        (
            "draws from 200: 1 tick, 64x64, 250 draws, 200 to 249",
            50,
            Some(301),
        ),
        (
            "draws from 250: 1 tick, 64x64, 250 draws, none from 250",
            0,
            None,
        ),
        (
            "draws from 99999999999999999999999: 1 tick, 64x64, 250 draws, none from 9223372036854775807",
            0,
            None,
        ),
    ];
    let mut lines = run.drive.lines().skip_while(|line| *line == "tick");
    for (head, count, first) in pages {
        assert_eq!(lines.next(), Some(head));
        assert_eq!(
            lines.next(),
            Some("  Window.background = Color(0, 0, 0, 255)")
        );
        let listed: Vec<&str> = (0..count).filter_map(|_| lines.next()).collect();
        assert_eq!(listed.len(), count, "{head}");
        if let Some(row) = first {
            assert_eq!(
                listed[0],
                format!("  Draw.circle({row}.0, 1.0, 1.0, Color(1, 2, 3, 255))")
            );
        }
    }
    assert_eq!(lines.next(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without `headless`, a program that cannot show a window stops at
/// `Window.open` with a run-time error that says why and names
/// `MIDNIGHT_WINDOW`: here, `MIDNIGHT_GPU` has `off`, or no display can be
/// reached, whether the display variables name none or one that is not
/// there.
#[test]
fn a_window_that_cannot_be_shown_is_an_error() {
    let dir = scratch("window-not-shown");
    let exe = build_text(&dir, "driven", DRIVEN);
    let error = |reason: &str| {
        format!(
            "{}:1: runtime error: Window.open: no window can be shown: {reason}; \
             set MIDNIGHT_WINDOW=headless to run without one\n",
            dir.join("driven.12am").display()
        )
    };
    let (run, _) = drive(&dir, &exe, "off", "", "tick\n");
    assert_eq!(
        (run.status, run.stderr),
        (Some(1), error("MIDNIGHT_GPU has `off`"))
    );
    for named in [true, false] {
        let mut command = Command::new(&exe);
        command
            .env_remove("MIDNIGHT_GPU")
            .env_remove("MIDNIGHT_WINDOW")
            .env_remove("MIDNIGHT_DRIVE");
        no_display(&mut command);
        if !named {
            command.env_remove("WAYLAND_DISPLAY").env_remove("DISPLAY");
        }
        let run = run_within(&mut command, PANIC_LIMIT);
        assert_eq!(
            (run.status, run.stderr),
            (Some(1), error("no display was found")),
            "display variables named: {named}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without `MIDNIGHT_GPU_FLAGS` or `MIDNIGHT_WINDOW_FLAGS`, `midnight` says
/// so in one line and builds a program with a window that runs headless
/// and captures nothing, with GPU systems or without, in both modes.
#[test]
fn a_window_built_without_the_flags_runs_headless() {
    let dir = scratch("window-without-flags");
    let cases = [
        (
            "MIDNIGHT_WINDOW_FLAGS",
            "midnight: MIDNIGHT_WINDOW_FLAGS is not set; the window will run only headless\n",
            "can't capture: the program has no device",
        ),
        (
            "MIDNIGHT_GPU_FLAGS",
            "midnight: MIDNIGHT_GPU_FLAGS is not set; the window will run only headless, and capture nothing\n",
            "can't capture: the program was built without the GPU flags",
        ),
    ];
    let mut failures = Vec::new();
    let mut runs = 0;
    for (unset, line, capture_err) in cases {
        for source in ["tests/run/window_gpu.12am", "tests/run/frame_sizes.12am"] {
            for mode in MODES {
                runs += 1;
                let label = format!("{source} ({mode:?}) without {unset}");
                let exe = dir.join(format!("program-{runs}"));
                let mut command = midnight();
                command
                    .arg("build")
                    .arg(source)
                    .arg("-o")
                    .arg(&exe)
                    .env("MIDNIGHT_CFLAGS", STRICT_CFLAGS)
                    .env_remove(unset);
                if mode == Mode::Debug {
                    command.arg("--debug");
                }
                let output = command.output().expect("run midnight");
                let stderr = text(&output.stderr);
                if !output.status.success() || !stderr.ends_with(line) {
                    failures.push(format!("{label}: the build said\n{stderr}"));
                    continue;
                }
                let source = Path::new(source);
                let run = run_within(&mut on_cpu(&exe, source), RUN_LIMIT);
                let out = std::fs::read_to_string(source.with_extension("out")).unwrap();
                if run.status != Some(0) || run.stdout != out || !run.stderr.is_empty() {
                    failures.push(format!(
                        "{label}: exited with {:?}\n--- stdout\n{}--- stderr\n{}---",
                        run.status, run.stdout, run.stderr
                    ));
                }
                let commands = dir.join("capture.drive");
                std::fs::write(&commands, "capture frame.png\n").expect("write commands");
                let mut command = Command::new(&exe);
                command
                    .env("MIDNIGHT_GPU", "off")
                    .env("MIDNIGHT_WINDOW", "headless")
                    .env("MIDNIGHT_DRIVE", &commands)
                    .current_dir(&dir);
                let run = run_within(&mut command, PANIC_LIMIT);
                let expected = format!("{}:1: {capture_err}\n", commands.display());
                if run.status != Some(1) || run.drive != expected {
                    failures.push(format!(
                        "{label}: a capture exited with {:?}\n--- answers\n{}---",
                        run.status, run.drive
                    ));
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("programs built without the flags", runs, failures);
}

/// A program with a window reports each word of `MIDNIGHT_WINDOW` it does
/// not know, and goes on. A program without one reads neither that
/// variable nor `MIDNIGHT_DRIVE`.
#[test]
fn only_programs_with_a_window_read_the_window_variables() {
    let dir = scratch("window-variables");
    let exe = build_text(&dir, "driven", DRIVEN);
    let (run, _) = drive(&dir, &exe, "words", "bogus,headless,,info", "close\ntick\n");
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    assert_eq!(
        run.stderr,
        "midnight: MIDNIGHT_WINDOW: unknown word `bogus`\n\
         midnight: window: 100x100 points, 100x100 pixels, headless\n\
         midnight: window: input from commands\n"
    );
    let builds = Builds::enter();
    let hello = builds
        .exe(Path::new("examples/hello.12am"), Mode::Release)
        .unwrap_or_else(|message| panic!("{message}"));
    let mut command = Command::new(&hello);
    command
        .env("MIDNIGHT_WINDOW", "bogus")
        .env("MIDNIGHT_DRIVE", dir.join("missing").join("commands"));
    let run = run_within(&mut command, PANIC_LIMIT);
    let expected = format!(
        "can't open {}: No such file or directory\n",
        dir.join("missing").join("commands").display()
    );
    assert_eq!(run.status, Some(1));
    assert_eq!(
        (run.stderr.as_str(), run.drive.as_str()),
        ("", expected.as_str())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `MIDNIGHT_WINDOW=info` prints `, fixed` and JSON `"resizable":false` only
/// when a window is opened with `resizable: false`, and omits both for the
/// default `resizable: true`.
#[test]
fn window_resizable_info_and_json() {
    let dir = scratch("window-resizable-info");
    let fixed_exe = build_text(
        &dir,
        "fixed",
        "Window.open(\"Fixed\", 640, 400, resizable: false)\nWorld.run\n",
    );
    let (run, _) = drive(&dir, &fixed_exe, "fixed", "headless,info", "close\ntick\n");
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    assert_eq!(
        run.stderr,
        "midnight: window: 640x400 points, 640x400 pixels, headless, fixed\n\
         midnight: window: input from commands\n"
    );
    let mut cmd = Command::new(&fixed_exe);
    cmd.env("MIDNIGHT_WINDOW", "headless,info")
        .env("MIDNIGHT_FORMAT", "json")
        .env("MIDNIGHT_DRIVE", dir.join("fixed.drive"));
    no_display(&mut cmd);
    let json_run = run_within(&mut cmd, RUN_LIMIT);
    assert_eq!(json_run.status, Some(0), "{}", json_run.stderr);
    assert!(
        json_run.raw.contains(
            "{\"kind\":\"window_opened\",\"width\":640,\"height\":400,\"pixel_width\":640,\"pixel_height\":400,\"shown\":\"headless\",\"driven\":true,\"resizable\":false}"
        ),
        "raw JSON:\n{}",
        json_run.raw
    );
    // Undriven fixed window: `"driven":false,"resizable":false`
    let fixed_nodrive_exe = build_text(
        &dir,
        "fixed_nodrive",
        "Window.open(\"Fixed\", 320, 200, resizable: false)\n",
    );
    let mut cmd = Command::new(&fixed_nodrive_exe);
    cmd.env("MIDNIGHT_WINDOW", "headless,info")
        .env_remove("MIDNIGHT_DRIVE");
    no_display(&mut cmd);
    let both = run_both_forms(&mut cmd, RUN_LIMIT).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(both.status, Some(0), "{}", both.stderr);
    assert_eq!(
        both.stderr,
        "midnight: window: 320x200 points, 320x200 pixels, headless, fixed\n"
    );

    // Default resizable window omits `, fixed` and `"resizable"`.
    let res_exe = build_text(&dir, "resizable", "Window.open(\"Resizable\", 320, 200)\n");
    let mut cmd = Command::new(&res_exe);
    cmd.env("MIDNIGHT_WINDOW", "headless,info")
        .env("MIDNIGHT_FORMAT", "json")
        .env_remove("MIDNIGHT_DRIVE");
    no_display(&mut cmd);
    let res_json = run_within(&mut cmd, RUN_LIMIT);
    assert_eq!(res_json.status, Some(0), "{}", res_json.stderr);
    assert!(
        res_json.raw.contains(
            "{\"kind\":\"window_opened\",\"width\":320,\"height\":200,\"pixel_width\":320,\"pixel_height\":200,\"shown\":\"headless\",\"driven\":false}"
        ),
        "raw JSON:\n{}",
        res_json.raw
    );
    assert!(!res_json.raw.contains("resizable"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every error of `query` and `resource` stops the program with status 1
/// and the file and line of the command; when two apply, the first in the
/// line is reported.
#[test]
fn query_errors() {
    let dir = scratch("query-errors");
    let exe = build_text(
        &dir,
        "world",
        "component Body\n  x: Int\nend\n\ntag Frozen\n\nresource Score\n  points: Int = 0\nend\n\n\
         spawn Body(1), Frozen\nWorld.tick\n",
    );
    let not_component =
        "query: `Ghost` is not a component or tag of this program; it has Body, Frozen (tag)";
    let unreadable = "`query` takes the terms of an `every`";
    let no_resource = "`resource` takes the name of a resource";
    let cases = [
        ("query Ghost", not_component),
        ("query Body, without: Ghost", not_component),
        (
            "query Frozen",
            "query: tag `Frozen` can't be a term; filter with `with: Frozen`",
        ),
        (
            "query Body, with: Entity",
            "query: `Entity` can't be a filter",
        ),
        ("query Body, Body", "query: `Body` appears twice"),
        ("query Entity, Entity", "query: `Entity` appears twice"),
        (
            "query Body, with: Frozen, without: [Frozen]",
            "query: `Frozen` appears twice",
        ),
        (
            "query with: Frozen",
            "query: at least one component or `Entity` comes before `with:` and `without:`",
        ),
        (
            "query Body from",
            "query: `from` takes a row number from 0 up",
        ),
        (
            "query Body from -1",
            "query: `from` takes a row number from 0 up",
        ),
        ("query", unreadable),
        ("query Body;", unreadable),
        ("query Body,", unreadable),
        ("query Body with: Frozen", unreadable),
        ("query Body, with: Frozen, with: Frozen", unreadable),
        ("query Body, with: Frozen, Body", unreadable),
        ("query Body, with: [Frozen", unreadable),
        ("query Body from 1 2", unreadable),
        (
            "query Body, with : Frozen",
            "query: `with` is not a component or tag of this program; it has Body, Frozen (tag)",
        ),
        // Two apply: the first in the line.
        ("query Ghost, Frozen", not_component),
        ("query Body, Body, Ghost", "query: `Body` appears twice"),
        (
            "resource Ghost",
            "resource: `Ghost` is not a resource of this program; it has Score",
        ),
        (
            "resource Time",
            "resource: `Time` is built in; `resource` reads the program's own resources",
        ),
        (
            "resource Mouse",
            "resource: `Mouse` is built in; `resource` reads the program's own resources",
        ),
        (
            "resource View",
            "resource: `View` is built in; `resource` reads the program's own resources",
        ),
        ("resource", no_resource),
        ("resource Score Score", no_resource),
        ("resource Score!", no_resource),
    ];
    let mut failures = Vec::new();
    for (index, (command, message)) in cases.iter().enumerate() {
        let (run, file) = drive(
            &dir,
            &exe,
            &format!("case{index}"),
            "",
            &format!("tick\n{command}\n"),
        );
        let expected = format!("tick\n{file}:2: {message}\n");
        if run.status != Some(1) || run.drive != expected || !run.stderr.is_empty() {
            failures.push(format!(
                "{command}: exited with {:?}\n--- expected\n{expected}--- answers\n{}--- stderr\n{}---",
                run.status, run.drive, run.stderr
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("query and resource errors", cases.len(), failures);
}

/// A program without a window, driven: it runs no tick its commands did
/// not let run, then ticks freely once they run out; a pending `tick` is
/// answered and the commands up to the next one are carried out when it
/// ends; every command of the window stops it.
#[test]
fn a_program_without_a_window_is_driven() {
    let dir = scratch("windowless-driven");
    let exe = build_text(
        &dir,
        "count",
        "component Counter\n  n: Int\nend\n\n\
         system count\n  every Counter do |c|\n    c.n += 1\n    puts \"tick #{Time.tick}: #{c.n}\"\n  end\n  World.stop if Time.tick == 4\nend\n\n\
         spawn Counter(0)\nputs \"before\"\nWorld.run\nputs \"ended at #{Time.tick}\"\n",
    );
    let count: String = (0..5)
        .map(|tick| format!("tick {tick}: {}\n", tick + 1))
        .collect();
    let printed = format!("before\n{count}ended at 5\n");
    let mut failures = Vec::new();
    for (commands, status, answers) in [
        ("tick 2\ntick\n", 0, "tick 2\ntick\n".to_string()),
        (
            "tick 2\ntick 9\nresize 1 1\n",
            1,
            "tick 2\ntick 9: the program ended after 3 ticks\nFILE:3: can't `resize 1 1`: no window is open\n"
                .to_string(),
        ),
        ("", 0, String::new()),
    ] {
        let (run, file) = drive(&dir, &exe, "count", "", commands);
        let answers = answers.replace("FILE", &file);
        if run.status != Some(status)
            || run.stdout != printed
            || run.drive != answers
            || !run.stderr.is_empty()
        {
            failures.push(format!(
                "{commands:?}: exited with {:?}\n--- answers\n{}--- stdout\n{}--- stderr\n{}---",
                run.status, run.drive, run.stdout, run.stderr
            ));
        }
    }
    // A pending `tick` waits: one tick, then the program waits for no more.
    let (run, _) = drive(&dir, &exe, "one", "", "tick\n# then nothing\n");
    if run.stdout != printed || run.drive != "tick\n" {
        failures.push(format!("one tick: {}{}", run.stdout, run.drive));
    }
    // Every command of the window stops a program without one.
    for command in [
        "resize 10 10",
        "scale 2",
        "close",
        "key down A",
        "key A",
        "mouse move 1 1",
        "mouse down Left",
        "mouse leave",
        "scroll 0 1",
        "blur",
        "focus",
    ] {
        let (run, file) = drive(&dir, &exe, "window", "bogus", &format!("tick\n{command}\n"));
        let expected = format!("tick\n{file}:2: can't `{command}`: no window is open\n");
        if run.status != Some(1) || run.drive != expected || !run.stderr.is_empty() {
            failures.push(format!(
                "{command}: exited with {:?}\n--- answers\n{}--- stderr\n{}---",
                run.status, run.drive, run.stderr
            ));
        }
    }
    for (command, message) in [
        ("draws", "can't list the draws: no window is open"),
        ("capture x.png", "can't capture: no window is open"),
    ] {
        let (run, file) = drive(&dir, &exe, "window", "", &format!("{command}\n"));
        let expected = format!("{file}:1: {message}\n");
        if run.status != Some(1) || run.drive != expected {
            failures.push(format!("{command}: {:?}\n{}", run.status, run.drive));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("windowless driven runs", 17, failures);
}

// ---- Sessions ----

/// A command that runs `exe` in a session with no device: commands from
/// standard input, a window headless, the display variables naming
/// nothing.
fn in_session(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .env("MIDNIGHT_GPU", "off")
        .env("MIDNIGHT_WINDOW", "headless")
        .env("MIDNIGHT_DRIVE", "-");
    no_display(&mut command);
    command
}

/// What a session's standard error is compared with: the lines as written,
/// then `status N`, or `status none` when a signal or the limit ended it.
fn session_said(run: &TimedRun) -> String {
    let status = run
        .status
        .map_or("none".to_string(), |status| status.to_string());
    format!("{}status {status}\n", run.raw)
}

/// Every program of `tests/session`, in release and debug and in both
/// forms, with its `NAME.drive` as standard input and `MIDNIGHT_DRIVE=-`:
/// standard output must be `NAME.out`, and standard error `NAME.session`
/// followed by its status. `UPDATE_EXPECT=1` rewrites both from the
/// release run.
#[test]
fn session_programs() {
    let sources = programs("tests/session");
    assert!(
        !sources.is_empty(),
        "no program under tests/session of the working directory"
    );
    let builds = Builds::enter();
    let jobs: Vec<(&PathBuf, Mode)> = sources
        .iter()
        .flat_map(|source| MODES.map(|mode| (source, mode)))
        .collect();
    let failures = for_each_parallel(&jobs, |(source, mode)| {
        let label = format!("{} ({mode:?})", source.display());
        let exe = builds.exe(source, *mode)?;
        let input = source.with_extension("drive");
        let run = run_both_forms_with_input(&mut in_session(&exe), PANIC_LIMIT, Some(&input))
            .map_err(|message| format!("{label}: {message}"))?;
        if update_expect() && *mode == Mode::Debug {
            return Ok(());
        }
        expect(
            &source.with_extension("out"),
            &run.stdout,
            "standard output",
        )
        .and_then(|()| {
            expect(
                &source.with_extension("session"),
                &session_said(&run),
                "standard error",
            )
        })
        .map_err(|message| format!("{label}: {message}"))
    });
    report("session programs", jobs.len(), failures);
}

/// A program with a window of 100 by 100 points that prints the fields of
/// `Window`, `Keyboard` and `Mouse` each tick, and draws, lets ticks run
/// until its window is closed, and ticks twice more: `DRIVEN` with output.
const DRIVEN_SAYS: &str = "\
system report
  puts \"#{Time.tick}: #{Window.open?} #{Window.width}x#{Window.height} #{Window.pixel_width}x#{Window.pixel_height} focused #{Window.focused?} A #{Keyboard.down?(Key::A)} #{Keyboard.pressed?(Key::A)} #{Keyboard.released?(Key::A)} left #{Mouse.down?(MouseButton::Left)} #{Mouse.pressed?(MouseButton::Left)} right #{Mouse.down?(MouseButton::Right)} back #{Mouse.down?(MouseButton::Back)} at #{Mouse.x}, #{Mouse.y} #{Mouse.inside?} wheel #{Mouse.wheel_x}, #{Mouse.wheel_y}\"
end

render system show
  Draw.rect(1.0, 2.0, 3.0, 4.0, Color(5, 6, 7))
end

Window.open(\"driven\", 100, 100)
World.run
World.tick
World.tick
";

/// Every case of `drive_errors`, sent in a session and followed by `tick`,
/// `draws` and `tick` while the window is open, then `quit`: the wrong
/// command is refused with the message a file reports, and standard output
/// and every other answer are those of a file of the same commands
/// without the wrong one.
#[test]
fn session_refuses_every_drive_error() {
    let dir = scratch("session-refuses");
    let exe = build_text(&dir, "says", DRIVEN_SAYS);
    let mut failures = Vec::new();
    for (index, (commands, _, error)) in DRIVE_ERRORS.iter().enumerate() {
        let (_, message) = error.split_once(": ").expect("a line number");
        let lines: Vec<&str> = commands.lines().collect();
        let (wrong, before) = lines.split_last().expect("a command");
        let after = if commands.contains("close") {
            "quit\n"
        } else {
            "tick\ndraws\ntick\nquit\n"
        };
        let mut prefix = before.join("\n");
        if !prefix.is_empty() {
            prefix.push('\n');
        }
        let session_input = dir.join(format!("case{index}.session"));
        std::fs::write(&session_input, format!("{prefix}{wrong}\n{after}"))
            .expect("write commands");
        let mut command = in_session(&exe);
        let session =
            match run_both_forms_with_input(&mut command, PANIC_LIMIT, Some(&session_input)) {
                Ok(run) => run,
                Err(message) => {
                    failures.push(format!("{commands:?}: {message}"));
                    continue;
                }
            };
        let (file_run, _) = drive(
            &dir,
            &exe,
            &format!("case{index}"),
            "headless",
            &format!("{prefix}{after}"),
        );
        let refusal = format!("refused: {message}\n");
        let mut refused = 0;
        let answers: String = session
            .drive
            .split_inclusive('\n')
            .filter(|line| !line.starts_with("ready: "))
            .filter(|line| {
                let is_refusal = *line == refusal;
                refused += usize::from(is_refusal);
                !is_refusal
            })
            .collect();
        if refused != 1
            || session.status != Some(0)
            || file_run.status != Some(0)
            || session.stdout != file_run.stdout
            || answers != file_run.drive
            || !session.stderr.is_empty()
        {
            failures.push(format!(
                "{commands:?}: refused {refused} times, exited with {:?} and {:?} in a file\n\
                 --- session answers\n{}--- file answers\n{}--- session output\n{}--- file output\n{}--- stderr\n{}---",
                session.status,
                file_run.status,
                session.drive,
                file_run.drive,
                session.stdout,
                file_run.stdout,
                session.stderr
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("refused commands", DRIVE_ERRORS.len(), failures);
}

/// A program in a session, its three streams as pipes: standard output
/// gathered on a thread of its own, standard error read a line at a time.
struct Live {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<String>,
    out: std::sync::Arc<Mutex<Vec<u8>>>,
    out_read: Option<std::thread::JoinHandle<()>>,
    taken: usize,
}

impl Live {
    fn start(mut command: Command) -> Live {
        use std::io::{BufRead, Read};
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the program");
        let mut stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");
        let out = std::sync::Arc::new(Mutex::new(Vec::new()));
        let gathered = out.clone();
        let out_read = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 {
                    break;
                }
                gathered.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Live {
            stdin: child.stdin.take(),
            child,
            lines,
            out,
            out_read: Some(out_read),
            taken: 0,
        }
    }

    fn send(&mut self, command: &str) {
        let stdin = self.stdin.as_mut().expect("standard input is open");
        stdin
            .write_all(format!("{command}\n").as_bytes())
            .expect("write a command");
        stdin.flush().expect("write a command");
    }

    /// The lines of standard error up to the next `ready` line, which is
    /// returned apart, or up to its end; and the standard output the
    /// `ready` line's count of bytes gives since the last one.
    fn answer(&mut self) -> (Vec<String>, Option<String>, String) {
        let mut said = Vec::new();
        let mut ready = None;
        while let Ok(line) = self.lines.recv_timeout(Duration::from_secs(10)) {
            if let Some(rest) = line.strip_prefix("midnight: drive: ready: ") {
                ready = Some(rest.to_string());
                break;
            }
            said.push(line);
        }
        let Some(rest) = &ready else {
            return (said, None, String::new());
        };
        let bytes: usize = rest
            .split(", ")
            .nth(1)
            .and_then(|count| count.split(' ').next())
            .and_then(|count| count.parse().ok())
            .expect("a count of bytes");
        let started = Instant::now();
        loop {
            let out = self.out.lock().unwrap();
            if out.len() >= bytes {
                let chunk = text(&out[self.taken..bytes]);
                drop(out);
                self.taken = bytes;
                return (said, ready, chunk);
            }
            drop(out);
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "standard output never reached {bytes} bytes"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Closes standard input and waits up to `limit` for the program to
    /// end.
    fn end(&mut self, limit: Duration) -> Option<std::process::ExitStatus> {
        self.stdin = None;
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().expect("wait for the program") {
                if let Some(reader) = self.out_read.take() {
                    reader.join().expect("read standard output");
                }
                return Some(status);
            }
            if started.elapsed() >= limit {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// All the standard output the program has written.
    fn output(&self) -> String {
        text(&self.out.lock().unwrap())
    }
}

/// A program that prints in its systems and between its ticks.
const LIVE: &str = "\
system step
  puts \"in tick #{Time.tick}\"
end

puts \"before\"
i = 0
while i < 3
  World.tick
  puts \"between #{i}\"
  i += 1
end
puts \"after\"
";

/// Commands written one at a time, each once the `ready` of the one before
/// has come: each brings its answers before its `ready`, and the
/// `ready`'s count of bytes splits standard output exactly between them.
#[test]
fn session_live() {
    let dir = scratch("session-live");
    let exe = build_text(&dir, "live", LIVE);
    let mut live = Live::start(in_session(&exe));
    let steps: &[(Option<&str>, &[&str], &str, &str)] = &[
        (None, &[], "before\n", "0 ticks, 7 bytes out"),
        (
            Some("tick"),
            &["midnight: drive: tick"],
            "in tick 0\nbetween 0\n",
            "1 tick, 27 bytes out",
        ),
        (
            Some("query Ghost"),
            &[
                "midnight: drive: refused: query: `Ghost` is not a component or tag of this program; it has none",
            ],
            "",
            "1 tick, 27 bytes out",
        ),
        (Some("# nothing"), &[], "", "1 tick, 27 bytes out"),
        (
            Some("tick 2"),
            &["midnight: drive: tick 2"],
            "in tick 1\nbetween 1\nin tick 2\nbetween 2\nafter\n",
            "3 ticks, 73 bytes out, the program has ended",
        ),
        (
            Some("tick"),
            &["midnight: drive: tick: the program ended after 0 ticks"],
            "",
            "3 ticks, 73 bytes out, the program has ended",
        ),
    ];
    for (command, said, out, ready) in steps {
        if let Some(command) = command {
            live.send(command);
        }
        let (lines, got_ready, chunk) = live.answer();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert_eq!(
            (lines.as_slice(), got_ready.as_deref(), chunk.as_str()),
            (*said, Some(*ready), *out),
            "after {command:?}"
        );
    }
    live.send("quit");
    let (lines, ready, _) = live.answer();
    assert_eq!(
        (lines, ready),
        (vec!["midnight: drive: quit".to_string()], None)
    );
    let status = live.end(Duration::from_secs(5)).expect("the program ends");
    assert_eq!(status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The end of standard input ends a program in a session as `quit` does:
/// a windowless `World.run` that only `World.stop` would end, and one with
/// a headless window, input closed right after `tick 3`, end with status 0
/// within a second, and print nothing of a fourth tick.
#[test]
fn session_end_of_input() {
    let dir = scratch("session-end");
    let programs = [
        (
            "plain",
            "system step\n  puts \"tick #{Time.tick}\"\nend\n\nWorld.run\n",
        ),
        (
            "window",
            "system step\n  puts \"tick #{Time.tick}\"\nend\n\nWindow.open(\"w\", 8, 8)\nWorld.run\n",
        ),
    ];
    for (name, program) in programs {
        let exe = build_text(&dir, name, program);
        let mut live = Live::start(in_session(&exe));
        live.send("tick 3");
        let started = Instant::now();
        let status = live.end(Duration::from_secs(5));
        let took = started.elapsed();
        assert_eq!(
            status.and_then(|status| status.code()),
            Some(0),
            "{name}: the program did not end with status 0"
        );
        assert!(took < Duration::from_secs(1), "{name}: took {took:?}");
        assert_eq!(live.output(), "tick 0\ntick 1\ntick 2\n", "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// On the device, `tests/session/capture.12am` in a session answers its
/// captures as the same commands in a file do, without the capture the
/// session refuses.
#[test]
fn session_capture() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let source = Path::new("tests/session/capture.12am");
    let dir = std::path::absolute(scratch("session-capture")).expect("an absolute path");
    let commands = std::fs::read_to_string(source.with_extension("drive")).expect("read commands");
    let mut failures = Vec::new();
    let builds = Builds::enter();
    for mode in MODES {
        let exe = match builds.exe(source, mode) {
            Ok(exe) => exe,
            Err(message) => {
                failures.push(message);
                continue;
            }
        };
        let captures = |run: &TimedRun| -> Vec<String> {
            run.drive
                .lines()
                .filter(|line| line.starts_with("capture "))
                .map(str::to_string)
                .collect()
        };
        let files = dir.join(format!("{mode:?}"));
        std::fs::create_dir_all(&files).expect("create a directory");
        let input = dir.join(format!("{mode:?}.session"));
        std::fs::write(&input, &commands).expect("write commands");
        let mut command = Command::new(&exe);
        command
            .env("MIDNIGHT_WINDOW", "headless")
            .env("MIDNIGHT_DRIVE", "-")
            .current_dir(&files);
        no_display(&mut command);
        on_device(&mut command, device);
        let session = run_with_input(&mut command, RUN_LIMIT, Some(&input));
        let file = dir.join(format!("{mode:?}.drive"));
        let kept: String = commands
            .lines()
            .filter(|line| !line.contains("missing/"))
            .map(|line| format!("{line}\n"))
            .collect();
        std::fs::write(&file, kept).expect("write commands");
        command.env("MIDNIGHT_DRIVE", &file);
        let file_run = run_within(&mut command, RUN_LIMIT);
        let refused = session
            .drive
            .lines()
            .filter(|line| line.starts_with("refused: can't capture: can't write missing/two.png"))
            .count();
        if session.status != Some(0)
            || file_run.status != Some(0)
            || refused != 1
            || captures(&session) != captures(&file_run)
            || captures(&session).len() != 2
        {
            failures.push(format!(
                "{mode:?}: exited with {:?}, and {:?} in a file\n--- session\n{}--- file\n{}---",
                session.status, file_run.status, session.raw, file_run.raw
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("captures in a session", MODES.len(), failures);
}

/// A place for `midnight session` and `midnight drive` to keep sessions in
/// a test: an `XDG_RUNTIME_DIR` of its own, short enough for a socket, and
/// a directory for programs.
struct SessionPlace {
    runtime: PathBuf,
    dir: PathBuf,
}

impl SessionPlace {
    fn new(name: &str) -> SessionPlace {
        let runtime = std::env::temp_dir().join(format!("mn-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&runtime);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&runtime)
            .expect("make a runtime directory");
        SessionPlace {
            runtime,
            dir: scratch(&format!("session-{name}")),
        }
    }

    /// Writes `text` as `NAME.12am` and returns its path.
    fn program(&self, name: &str, text: &str) -> PathBuf {
        let source = self.dir.join(format!("{name}.12am"));
        std::fs::write(&source, text).expect("write a program");
        source
    }

    /// `midnight ARGS` with this place's runtime directory, no device, the
    /// display variables naming nothing, in the directory of programs.
    fn command(&self, args: &[&OsStr]) -> Command {
        let mut command = midnight();
        command.args(args);
        no_display(&mut command);
        command
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env("MIDNIGHT_GPU", "off")
            .env("MIDNIGHT_CFLAGS", STRICT_CFLAGS)
            .env_remove("MIDNIGHT_WINDOW")
            .env_remove("MIDNIGHT_FORMAT")
            .env_remove("MIDNIGHT_THREADS")
            .env_remove("MIDNIGHT_DRIVE")
            .current_dir(&self.dir);
        command
    }

    /// Runs `midnight ARGS`: its status, standard output and error.
    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
        let output = self.command(&args).output().expect("run midnight");
        (
            output.status.code(),
            text(&output.stdout),
            text(&output.stderr),
        )
    }

    fn sessions(&self) -> PathBuf {
        self.runtime.join("midnight").join("sessions")
    }
}

impl Drop for SessionPlace {
    fn drop(&mut self) {
        // Stops every session left, then removes both directories.
        if let Ok(entries) = std::fs::read_dir(self.sessions()) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let _ = self.run(&["session", "stop", &name]);
            }
        }
        let _ = std::fs::remove_dir_all(&self.runtime);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

use std::os::unix::fs::DirBuilderExt;

/// A program that prints each tick and lets ticks run until it is stopped.
const TICKER: &str = "\
resource Clock
  ticks: Int = 0
end

system count
  Clock.ticks += 1
  puts \"tick #{Clock.ticks}\"
end

World.run
";

/// `midnight session start`, `drive`, `stop` and `list`, and every message
/// of theirs, with sessions kept in a runtime directory of the test's own.
#[test]
fn session_commands() {
    let place = SessionPlace::new("commands");
    let ticker = place.program("ticker", TICKER);
    let ticker = ticker.to_str().unwrap();
    let ok = |result: (Option<i32>, String, String), status: i32, out: &str, err: &str| {
        assert_eq!(
            (result.0, result.1.as_str(), result.2.as_str()),
            (Some(status), out, err)
        );
    };
    let none = "midnight: no session is running; start one with `midnight session start FILE`\n";
    ok(place.run(&["session", "list"]), 0, "", "");
    ok(place.run(&["drive", "tick"]), 1, "", none);
    ok(place.run(&["session", "stop"]), 1, "", none);

    // Start, drive one command, several, `-`, a refusal and `quit`.
    ok(
        place.run(&["session", "start", ticker]),
        0,
        "",
        "midnight: session: started `ticker`\n",
    );
    ok(
        place.run(&["drive", "tick"]),
        0,
        "tick 1\n",
        "midnight: drive: tick\n",
    );
    ok(
        place.run(&["drive", "tick 2", "resource Clock"]),
        0,
        "tick 2\ntick 3\n",
        "midnight: drive: tick 2\nmidnight: drive: resource Clock: 3 ticks, Clock(ticks: 3)\n",
    );
    let mut command = place.command(&[OsStr::new("drive"), OsStr::new("-")]);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run midnight drive -");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"tick\n# a comment\nresource Clok\ntick\n")
        .unwrap();
    let output = child.wait_with_output().expect("wait for drive");
    assert_eq!(
        (output.status.code(), text(&output.stdout), text(&output.stderr)),
        (
            Some(1),
            "tick 4\ntick 5\n".to_string(),
            "midnight: drive: tick\n\
             midnight: drive: refused: resource: `Clok` is not a resource of this program; it has Clock\n\
             midnight: drive: tick\n"
                .to_string()
        )
    );
    ok(
        place.run(&["drive", "a\nb"]),
        2,
        "",
        &format!(
            "midnight: a command is one line; give each as its own argument\n\n{}\n",
            usage()
        ),
    );
    ok(
        place.run(&["drive"]),
        2,
        "",
        &format!(
            "midnight: `drive` needs a command, or `-` for commands on standard input\n\n{}\n",
            usage()
        ),
    );
    for (args, message) in [
        (vec!["session"], "`session` needs `start`, `stop` or `list`"),
        (vec!["session", "pause"], "unknown command `session pause`"),
        (vec!["session", "start"], "`session start` needs a file"),
        (
            vec!["session", "start", "a.12am", "--speed"],
            "unknown option `--speed` for `session start`",
        ),
        (
            vec!["session", "start", "a.12am", "b.12am"],
            "unexpected argument `b.12am`",
        ),
        (
            vec!["session", "start", "a.12am", "--name"],
            "`--name` needs a value",
        ),
        (
            vec!["session", "list", "--format", "xml"],
            "`--format` takes `text` or `json`, not `xml`",
        ),
        (
            vec!["session", "stop", "--format", "json", "--format", "json"],
            "`--format` is given twice",
        ),
        (vec!["session", "stop", "a", "b"], "unexpected argument `b`"),
        (
            vec!["drive", "--format"],
            "`--format` needs `text` or `json`",
        ),
        (
            vec!["drive", "--nope", "tick"],
            "unknown option `--nope` for `drive`",
        ),
        (
            vec!["drive", "-", "tick"],
            "`drive -` takes its commands from standard input alone",
        ),
    ] {
        ok(
            place.run(&args),
            2,
            "",
            &format!("midnight: {message}\n\n{}\n", usage()),
        );
    }

    // Two sessions: `list`, and no `--session`.
    let other = place.program("other-one", TICKER);
    ok(
        place.run(&["session", "start", other.to_str().unwrap(), "--name", "b"]),
        0,
        "",
        "midnight: session: started `b`\n",
    );
    ok(
        place.run(&["drive", "--session", "b", "tick"]),
        0,
        "tick 1\n",
        "midnight: drive: tick\n",
    );
    let list = format!(
        "b       {other}  1 tick   running\nticker  {ticker}     5 ticks  running\n",
        other = other.display()
    );
    ok(place.run(&["session", "list"]), 0, &list, "");
    ok(
        place.run(&["drive", "tick"]),
        1,
        "",
        "midnight: 2 sessions are running (b, ticker); name one with `--session`\n",
    );
    ok(
        place.run(&["session", "start", ticker]),
        1,
        "",
        "midnight: session `ticker` is already running; stop it, or give another `--name`\n",
    );
    ok(
        place.run(&["session", "stop", "b"]),
        0,
        "",
        "midnight: session: `b` stopped with status 0\n",
    );
    ok(
        place.run(&["drive", "--session", "b", "tick"]),
        1,
        "",
        "midnight: no session `b` is running; `midnight session list` lists those that are\n",
    );

    // `quit` stops the program with status 0, and so does `drive`.
    ok(
        place.run(&["drive", "tick", "quit", "tick"]),
        0,
        "tick 6\n",
        "midnight: drive: tick\nmidnight: drive: quit\nmidnight: session: `ticker` stopped with status 0\n",
    );
    assert!(!place.sessions().join("ticker").exists());

    // A program that stops with an error.
    let failing = place.program(
        "failing",
        "system step\n  values = [1]\n  puts values[Time.tick]\nend\n\nWorld.run\n",
    );
    ok(
        place.run(&["session", "start", failing.to_str().unwrap()]),
        0,
        "",
        "midnight: session: started `failing`\n",
    );
    ok(
        place.run(&["drive", "tick 3", "tick"]),
        1,
        "1\n",
        &format!(
            "{}:3: runtime error: index 1 out of range for a list of length 1\n\
             midnight: session: `failing` stopped with status 1\n",
            failing.display()
        ),
    );

    // Names, `awake`, and a program that writes no `ready`.
    ok(
        place.run(&["session", "start", ticker, "--name", "my.game"]),
        1,
        "",
        "midnight: `my.game` can't name a session: a name is 1 to 32 ASCII letters, digits, `-` and `_`; give one with `--name`\n",
    );
    let dotted = place.program("my.game", TICKER);
    ok(
        place.run(&["session", "start", dotted.to_str().unwrap()]),
        1,
        "",
        "midnight: `my.game` can't name a session: a name is 1 to 32 ASCII letters, digits, `-` and `_`; give one with `--name`\n",
    );
    let mut command = place.command(&[
        OsStr::new("session"),
        OsStr::new("start"),
        OsStr::new(ticker),
    ]);
    let output = command
        .env("MIDNIGHT_THREADS", "4,awake")
        .output()
        .expect("run midnight");
    assert_eq!(
        (output.status.code(), text(&output.stderr)),
        (
            Some(1),
            "midnight: MIDNIGHT_THREADS has `awake`, which keeps every thread busy while a session waits\n"
                .to_string()
        )
    );
    let busy = place.program("busy", "puts \"busy\"\nsleep(30.0)\nWorld.tick\n");
    let mut command =
        place.command(&[OsStr::new("session"), OsStr::new("start"), busy.as_os_str()]);
    let started = Instant::now();
    let output = command
        .env("MIDNIGHT_SESSION_START_SECONDS", "2")
        .output()
        .expect("run midnight");
    assert_eq!(
        (output.status.code(), text(&output.stdout), text(&output.stderr)),
        (
            Some(1),
            "busy\n".to_string(),
            "midnight: the program wrote no `ready` within 2 seconds; a program reads its first command at its first tick, or at its end\n"
                .to_string()
        )
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    ok(place.run(&["session", "list"]), 0, "", "");

    // A caller with MIDNIGHT_FORMAT=json and no `--format` holds a text
    // session.
    let mut command = place.command(&[
        OsStr::new("session"),
        OsStr::new("start"),
        OsStr::new(ticker),
    ]);
    let output = command
        .env("MIDNIGHT_FORMAT", "json")
        .output()
        .expect("run midnight");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    ok(
        place.run(&["drive", "tick"]),
        0,
        "tick 1\n",
        "midnight: drive: tick\n",
    );

    // JSON forms.
    let first = json_first_line();
    ok(
        place.run(&["drive", "--format", "json", "tick", "resource Nope"]),
        1,
        "tick 2\n",
        &format!(
            "{first}midnight: drive: tick\nmidnight: drive: refused: resource: `Nope` is not a resource of this program; it has Clock\n"
        ),
    );
    ok(
        place.run(&["session", "list", "--format", "json"]),
        0,
        &format!(
            "{first}{{\"kind\":\"session_listed\",\"name\":\"ticker\",\"file\":{},\"tick\":2,\"ended\":false}}\n",
            quoted(ticker)
        ),
        "",
    );
    ok(
        place.run(&["session", "stop", "--format", "json"]),
        0,
        "",
        &format!(
            "{first}{{\"kind\":\"session\",\"name\":\"ticker\",\"event\":\"stopped\",\"status\":0}}\n"
        ),
    );
    ok(
        place.run(&["drive", "--format", "json", "tick"]),
        1,
        "",
        &format!(
            "{first}{{\"kind\":\"session_error\",\"message\":\"no session is running; start one with `midnight session start FILE`\"}}\n"
        ),
    );
    let (status, out, err) = place.run(&["session", "start", ticker, "--format", "json"]);
    assert_eq!((status, out.as_str()), (Some(0), ""));
    assert_eq!(
        err,
        format!(
            "{first}{first}{{\"kind\":\"session\",\"name\":\"ticker\",\"event\":\"started\"}}\n"
        )
    );
    ok(
        place.run(&["drive", "tick"]),
        0,
        "tick 1\n",
        "{\"kind\":\"answer\",\"name\":\"tick\",\"command\":\"tick\",\"line\":1,\"tick\":1,\"ran\":1,\"ended\":false}\n",
    );

    // `session stop` of a program in a long `tick` ends it within six
    // seconds, and the `drive` that sent the `tick` says so.
    ok(
        place.run(&["session", "stop"]),
        0,
        "",
        "midnight: session: `ticker` stopped with status 0\n",
    );
    let quiet = place.program(
        "quiet",
        "resource Clock\n  ticks: Int = 0\nend\n\nsystem count\n  i = 0\n  while i < 100000\n    Clock.ticks += i % 7\n    i += 1\n  end\nend\n\nWorld.run\n",
    );
    ok(
        place.run(&["session", "start", quiet.to_str().unwrap()]),
        0,
        "",
        "midnight: session: started `quiet`\n",
    );
    let mut command = place.command(&[OsStr::new("drive"), OsStr::new("tick 1000000000")]);
    let driving = command
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run midnight drive");
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    let (status, _, err) = place.run(&["session", "stop"]);
    assert!(
        started.elapsed() < Duration::from_secs(6),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(status, Some(0), "{err}");
    assert!(
        err.ends_with("midnight: session: `quiet` stopped with status 137\n"),
        "{err}"
    );
    let driven = driving.wait_with_output().expect("wait for drive");
    assert_eq!(driven.status.code(), Some(1), "{}", text(&driven.stderr));
    ok(place.run(&["session", "list"]), 0, "", "");

    // Idle: `--idle 1`, with the holder's minute made two seconds.
    let mut command = place.command(&[
        OsStr::new("session"),
        OsStr::new("start"),
        OsStr::new(ticker),
        OsStr::new("--idle"),
        OsStr::new("1"),
    ]);
    let output = command
        .env("MIDNIGHT_SESSION_IDLE_SECONDS", "2")
        .output()
        .expect("run midnight");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    ok(
        place.run(&["drive", "tick"]),
        0,
        "tick 1\n",
        "midnight: drive: tick\n",
    );
    let started = Instant::now();
    while place.sessions().join("ticker").exists() && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let idle = started.elapsed();
    assert!(
        idle >= Duration::from_millis(1500) && idle < Duration::from_secs(5),
        "stopped after {idle:?}"
    );
    for minutes in ["0", "1441", "x"] {
        let (status, _, err) = place.run(&["session", "start", ticker, "--idle", minutes]);
        assert_eq!(status, Some(2));
        assert!(err.starts_with(&format!(
            "midnight: `--idle` takes a number of minutes from 1 to 1440, not `{minutes}`\n"
        )));
    }

    // A stale session: its holder killed. Its program ends within a
    // second, and every command treats the session as not running.
    ok(
        place.run(&["session", "start", ticker]),
        0,
        "",
        "midnight: session: started `ticker`\n",
    );
    let session = place.sessions().join("ticker");
    let program = session.join("program");
    if cfg!(target_os = "linux") {
        let holder = holder_of(&session).expect("the holder is running");
        let programs = processes_running(&program);
        assert_eq!(programs.len(), 1, "{programs:?}");
        let killed = Command::new("sh")
            .args(["-c", &format!("kill -KILL {holder}")])
            .status()
            .expect("run sh");
        assert!(killed.success());
        let started = Instant::now();
        while !processes_running(&program).is_empty() && started.elapsed() < Duration::from_secs(5)
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "the program ran {:?} after its holder was killed",
            started.elapsed()
        );
        assert!(place.sessions().join("ticker").exists());
        ok(place.run(&["session", "list"]), 0, "", "");
        assert!(!place.sessions().join("ticker").exists());
    } else {
        let (status, _, _) = place.run(&["session", "stop", "ticker"]);
        assert_eq!(status, Some(0));
    }

    // A window program: `info` from the caller gives a `headless` line, an
    // empty MIDNIGHT_WINDOW runs headless too, and LD_LIBRARY_PATH is
    // removed.
    let window = place.program(
        "window",
        "Window.open(\"w\", 8, 8)\nsystem s\n  puts \"tick #{Time.tick}\"\nend\nWorld.run\n",
    );
    let broken = place.dir.join("broken");
    std::fs::create_dir_all(&broken).expect("make a directory");
    for library in ["libasound.so.2", "libSDL3.so.0"] {
        std::fs::write(broken.join(library), b"").expect("write a library");
    }
    for (words, library_path, line) in [
        (
            "info",
            false,
            "midnight: window: 8x8 points, 8x8 pixels, headless\nmidnight: window: input from commands\n",
        ),
        ("", true, ""),
    ] {
        let mut command = place.command(&[
            OsStr::new("session"),
            OsStr::new("start"),
            window.as_os_str(),
        ]);
        command.env("MIDNIGHT_WINDOW", words);
        if library_path {
            command.env("LD_LIBRARY_PATH", &broken);
        }
        let output = command.output().expect("run midnight");
        let err = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{err}");
        assert!(
            err.starts_with(line) && err.ends_with("midnight: session: started `window`\n"),
            "{err}"
        );
        ok(
            place.run(&["drive", "tick"]),
            0,
            "tick 0\n",
            "midnight: drive: tick\n",
        );
        let (status, _, _) = place.run(&["session", "stop"]);
        assert_eq!(status, Some(0));
    }

    // Where sessions live: a directory of mode 0755 is refused, and so is
    // a socket path of 101 bytes.
    let open = SessionPlace::new("open");
    std::fs::DirBuilder::new()
        .mode(0o755)
        .create(open.runtime.join("midnight"))
        .expect("make a directory");
    std::fs::set_permissions(
        open.runtime.join("midnight"),
        std::fs::Permissions::from_mode(0o755),
    )
    .expect("set a mode");
    ok(
        open.run(&["session", "start", ticker]),
        1,
        "",
        &format!(
            "midnight: can't keep sessions in `{}`: it must be the user's own, with mode 0700\n",
            open.runtime.join("midnight").display()
        ),
    );
    let (status, out, err) = open.run(&["session", "list", "--format", "json"]);
    assert_eq!(status, Some(1), "{err}");
    assert!(out.starts_with("{\"kind\":\"midnight\","), "{out}");
    assert!(
        err.starts_with("{\"kind\":\"midnight\",") && err.contains("\"kind\":\"session_error\""),
        "{err}"
    );

    // Rapid stop and immediate restart with the same name must not let the
    // exiting holder delete the new session's directory.
    for _ in 0..5 {
        ok(
            place.run(&["session", "start", ticker, "--name", "reuse"]),
            0,
            "",
            "midnight: session: started `reuse`\n",
        );
        ok(
            place.run(&["drive", "--session", "reuse", "tick"]),
            0,
            "tick 1\n",
            "midnight: drive: tick\n",
        );
        let (status, _, _) = place.run(&["session", "stop", "reuse"]);
        assert_eq!(status, Some(0));
    }

    // A program that crashes before its first tick still reports its actual
    // error instead of losing it to an early holder exit.
    let crash = place.program("crash", "n = 0\nputs 1 / n\n");
    let (status, _, err) = place.run(&["session", "start", crash.to_str().unwrap()]);
    assert_eq!(status, Some(1), "{err}");
    assert!(
        err.contains("division by zero"),
        "expected crash diagnostic, got: {err}"
    );
    let long = SessionPlace::new("long");
    let fixed = long.runtime.as_os_str().len() + "/midnight/sessions/n/socket".len();
    if fixed + 1 < 101 {
        let deeper = long.runtime.join("a".repeat(101 - fixed - 1));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&deeper)
            .expect("make a directory");
        let socket = deeper.join("midnight/sessions/n/socket");
        assert_eq!(socket.as_os_str().len(), 101);
        let mut command = long.command(&[
            OsStr::new("session"),
            OsStr::new("start"),
            OsStr::new(ticker),
            OsStr::new("--name"),
            OsStr::new("n"),
        ]);
        let output = command
            .env("XDG_RUNTIME_DIR", &deeper)
            .output()
            .expect("run midnight");
        assert_eq!(
            (output.status.code(), text(&output.stderr)),
            (
                Some(1),
                format!(
                    "midnight: the socket `{}` would be longer than 100 bytes; set XDG_RUNTIME_DIR to a shorter directory\n",
                    socket.display()
                )
            )
        );
    }
}

/// `skills/midnight/SKILL.md` is an Agent Skill: frontmatter with `name:
/// midnight` and a `description`, and a body of at most 150 lines. Every
/// line of its `sh` code blocks, run in order in a directory that has
/// `examples/`, with sessions kept in a runtime directory of the test's
/// own, exits with status 0: on the device of GPU mode, or on `llvmpipe`
/// when `MIDNIGHT_TEST_SOFTWARE_ICD` names it, since the skill captures a
/// frame. With neither, only the form is checked.
#[test]
fn skill_is_short_and_works() {
    let skill = std::fs::read_to_string("skills/midnight/SKILL.md").expect("read the skill");
    let mut parts = skill.splitn(3, "---\n");
    assert_eq!(parts.next(), Some(""), "the skill begins with frontmatter");
    let front = parts.next().expect("frontmatter");
    let body = parts.next().expect("a body");
    assert!(
        front.lines().any(|line| line == "name: midnight"),
        "{front}"
    );
    assert!(
        front.lines().any(|line| line
            .strip_prefix("description: ")
            .is_some_and(|text| text.len() > 40)),
        "{front}"
    );
    let lines = body.lines().count();
    assert!(lines <= 150, "the body has {lines} lines");

    let device = Device::from_env()
        .or_else(|| std::env::var_os("MIDNIGHT_TEST_SOFTWARE_ICD").map(|_| Device::Software));
    let Some(device) = device else {
        note("skill_is_short_and_works: no device, the commands not run");
        return;
    };
    let mut commands = Vec::new();
    let mut in_block = false;
    for line in body.lines() {
        match line {
            "```sh" => in_block = true,
            "```" => in_block = false,
            line if in_block && !line.trim().is_empty() && !line.starts_with('#') => {
                commands.push(line.to_string())
            }
            _ => {}
        }
    }
    assert!(
        commands
            .iter()
            .any(|line| line.starts_with("midnight session start")),
        "{commands:?}"
    );
    let place = SessionPlace::new("skill");
    std::os::unix::fs::symlink(
        std::path::absolute("examples").expect("an absolute path"),
        place.dir.join("examples"),
    )
    .expect("link examples");
    let compiler = PathBuf::from(
        std::env::var_os("MIDNIGHT_BIN")
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_midnight").into()),
    );
    let compiler_dir =
        std::path::absolute(compiler.parent().expect("a directory")).expect("an absolute path");
    let mut path = OsString::from(compiler_dir.as_os_str());
    if let Some(rest) = std::env::var_os("PATH") {
        path.push(":");
        path.push(rest);
    }
    for line in &commands {
        let mut command = Command::new("sh");
        command.args(["-c", line]);
        no_display(&mut command);
        on_device(&mut command, device);
        command
            .env("PATH", &path)
            .env("XDG_RUNTIME_DIR", &place.runtime)
            .env("MIDNIGHT_CFLAGS", STRICT_CFLAGS)
            .env_remove("MIDNIGHT_WINDOW")
            .env_remove("MIDNIGHT_FORMAT")
            .env_remove("MIDNIGHT_THREADS")
            .env_remove("MIDNIGHT_DRIVE")
            .current_dir(&place.dir);
        let output = command.output().expect("run sh");
        assert_eq!(
            output.status.code(),
            Some(0),
            "{line}\n--- stdout\n{}--- stderr\n{}",
            text(&output.stdout),
            text(&output.stderr)
        );
    }
}

use std::os::unix::fs::PermissionsExt;

/// The ids of the processes whose executable is `exe`.
fn processes_running(exe: &Path) -> Vec<u32> {
    let Ok(exe) = std::fs::canonicalize(exe) else {
        return Vec::new();
    };
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let target = std::fs::read_link(entry.path().join("exe")).ok()?;
            (target == exe).then_some(pid)
        })
        .collect()
}

/// The id of the holder of the session in `session`: the process whose
/// arguments are the holder's word and that directory.
fn holder_of(session: &Path) -> Option<u32> {
    let wanted = session.to_string_lossy().into_owned();
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .find_map(|entry| {
            let entry = entry.ok()?;
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let args = std::fs::read(entry.path().join("cmdline")).ok()?;
            let args: Vec<String> = args
                .split(|&byte| byte == 0)
                .map(|arg| String::from_utf8_lossy(arg).into_owned())
                .collect();
            (args.get(1).map(String::as_str) == Some("session-holder")
                && args.get(2) == Some(&wanted))
            .then_some(pid)
        })
}

/// The usage text `midnight` prints after a usage error.
fn usage() -> String {
    let output = midnight().arg("--help").output().expect("run midnight");
    text(&output.stdout)
}

/// `text` as a JSON string.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A program with a loop that can be split reports a word of
/// `MIDNIGHT_THREADS` it does not know, and goes on. A program with no
/// such loop does not read the variable.
#[test]
fn only_programs_that_split_read_the_threads_variable() {
    let builds = Builds::enter();
    assert_eq!(
        threads_said(
            &builds,
            Path::new("tests/run/cores_gpu_rand.12am"),
            "2,bogus,0,300"
        ),
        "midnight: MIDNIGHT_THREADS: unknown word `bogus`\n\
         midnight: MIDNIGHT_THREADS: unknown word `0`\n\
         midnight: MIDNIGHT_THREADS: unknown word `300`\n"
    );
    assert_eq!(
        threads_said(&builds, Path::new("examples/hello.12am"), "2,bogus,info"),
        ""
    );
}

// ---- Window mode -----------------------------------------------------------

/// The device the window tests draw on, when `MIDNIGHT_TEST_WINDOW` asks
/// for them: the one `MIDNIGHT_TEST_GPU` names, or the hardware device.
/// They must run inside `tests/window/compositor.sh`.
fn window_device() -> Option<Device> {
    if std::env::var_os("MIDNIGHT_TEST_WINDOW").is_none_or(|value| value.is_empty()) {
        return None;
    }
    assert!(
        std::env::var_os("SWAYSOCK").is_some(),
        "MIDNIGHT_TEST_WINDOW is set: run the window tests inside tests/window/compositor.sh"
    );
    Some(Device::from_env().unwrap_or(Device::Hardware))
}

/// Held by each window test: they share one compositor and its output.
static COMPOSITOR: Mutex<()> = Mutex::new(());

/// Runs `swaymsg` with `args` on the compositor and returns what it says.
fn sway(args: &[&str]) -> String {
    let output = Command::new("swaymsg")
        .args(args)
        .output()
        .expect("run swaymsg");
    assert!(
        output.status.success(),
        "swaymsg {args:?}: {}",
        text(&output.stdout)
    );
    text(&output.stdout)
}

/// Whether the compositor shows the window titled `title`.
fn sway_shows(title: &str) -> Option<bool> {
    let tree: String = sway(&["-t", "get_tree"])
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let title: String = title.chars().filter(|c| !c.is_whitespace()).collect();
    let at = tree.find(&format!("\"name\":\"{title}\""))?;
    let node = &tree[at..];
    let node = &node[..node.find('{').unwrap_or(node.len())];
    Some(node.contains("\"visible\":true"))
}

/// A program running with a window in the compositor.
struct Shown {
    child: std::process::Child,
    stderr: std::sync::mpsc::Receiver<String>,
    said: String,
    stdout: Option<std::thread::JoinHandle<Vec<u8>>>,
}

impl Shown {
    /// Starts `exe` in `dir` with `MIDNIGHT_WINDOW=info` on `device`, with
    /// `MIDNIGHT_DRIVE` set to `drive` when that is given.
    fn start(exe: &Path, dir: &Path, drive: Option<&Path>, device: Device) -> Shown {
        use std::io::{BufRead, Read};
        let mut command = Command::new(exe);
        command
            .env("MIDNIGHT_WINDOW", "info")
            .env_remove("MIDNIGHT_DRIVE")
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        on_device(&mut command, device);
        if let Some(drive) = drive {
            command.env("MIDNIGHT_DRIVE", drive);
        }
        let mut child = command.spawn().expect("run program");
        let mut stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");
        let (send, stderr_lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let stdout = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stdout.read_to_end(&mut bytes);
            bytes
        });
        Shown {
            child,
            stderr: stderr_lines,
            said: String::new(),
            stdout: Some(stdout),
        }
    }

    /// Waits until what the program has written to standard error passes
    /// `done`, or the program ends, or `limit` passes. Returns whether it
    /// passed.
    fn wait_for(&mut self, limit: Duration, mut done: impl FnMut(&str) -> bool) -> bool {
        let started = Instant::now();
        while !done(&self.said) {
            let left = limit.saturating_sub(started.elapsed());
            match self
                .stderr
                .recv_timeout(left.min(Duration::from_millis(50)))
            {
                Ok(line) => {
                    self.said.push_str(&line);
                    self.said.push('\n');
                    while let Ok(more) = self.stderr.try_recv() {
                        self.said.push_str(&more);
                        self.said.push('\n');
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if left.is_zero() {
                        return false;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return false,
            }
        }
        true
    }

    /// Waits for the program to end, and kills it when it has not ended
    /// within `limit`. Returns its run.
    fn finish(mut self, limit: Duration) -> TimedRun {
        let started = Instant::now();
        let mut timed_out = false;
        let status = loop {
            if let Some(status) = self.child.try_wait().expect("wait for program") {
                break status;
            }
            if started.elapsed() >= limit {
                timed_out = true;
                let _ = self.child.kill();
                break self.child.wait().expect("wait for program");
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        while let Ok(line) = self.stderr.recv() {
            self.said.push_str(&line);
            self.said.push('\n');
        }
        let stdout = self
            .stdout
            .take()
            .unwrap()
            .join()
            .expect("read standard output");
        let (drive, stderr) = split_drive(&self.said);
        TimedRun {
            status: if timed_out { None } else { status.code() },
            stdout: text(&stdout),
            stderr,
            drive,
            raw: self.said.clone(),
            timed_out,
        }
    }
}

/// Takes the `info` lines of a shown window out of a run's standard error:
/// the device's, the window's, and the one that says a driven window takes
/// its input from its commands. The window's must say it is shown on
/// Wayland. Returns the window's.
fn window_said(run: &mut TimedRun, device: Device) -> Result<String, String> {
    device_said(run, device)?;
    let mut said = None;
    let mut rest = String::new();
    for line in run.stderr.split_inclusive('\n') {
        match line.strip_prefix("midnight: window: ") {
            Some(window) if said.is_none() => said = Some(window.trim_end().to_string()),
            Some("input from commands\n") => {}
            _ => rest.push_str(line),
        }
    }
    run.stderr = rest;
    let said = said.ok_or("no `info` line for the window")?;
    if !said.contains(", wayland, ") {
        return Err(format!("the window is not shown on Wayland: {said}"));
    }
    Ok(said)
}

/// The pixels of a binary PPM file of 8-bit samples: width, height and
/// three bytes a pixel.
fn ppm_pixels(bytes: &[u8]) -> Result<(usize, usize, &[u8]), String> {
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let start = at;
        while bytes
            .get(at)
            .is_some_and(|byte| !byte.is_ascii_whitespace())
        {
            at += 1;
        }
        fields.push(String::from_utf8_lossy(&bytes[start..at]).into_owned());
    }
    let number = |field: &str| {
        field
            .parse::<usize>()
            .map_err(|_| "not a PPM file".to_string())
    };
    if fields[0] != "P6" || fields[3] != "255" {
        return Err("not a binary PPM file of 8-bit samples".to_string());
    }
    let (width, height) = (number(&fields[1])?, number(&fields[2])?);
    let pixels = bytes.get(at + 1..).ok_or("the file is cut short")?;
    if pixels.len() != width * height * 3 {
        return Err("the file is cut short".to_string());
    }
    Ok((width, height, pixels))
}

/// The programs with a `.frames` file, and those `window_drawn` runs, whose
/// commands a shown window can carry out: none of them is `resize` or
/// `scale`.
fn shown_frame_programs() -> Vec<PathBuf> {
    let mut sources = frame_programs();
    sources.extend(drawn_programs());
    sources.sort();
    sources.dedup();
    sources
        .into_iter()
        .filter(|source| {
            let commands =
                std::fs::read_to_string(source.with_extension("drive")).unwrap_or_default();
            !commands.lines().any(|line| {
                let line = line.trim_start();
                line.starts_with("resize") || line.starts_with("scale")
            })
        })
        .collect()
}

/// Window mode: the frame programs and the programs of `window_drawn` that
/// need neither `resize` nor `scale` run with a window on Wayland and
/// their commands from a pipe, in release and debug builds. Their output
/// must be that of the headless run, and so must their answers when they
/// have a `.frames` file; each capture after a `draws` must agree with the
/// reference renderer; and a picture of the compositor taken after the
/// last command must hold the pixels of the last capture at the window's
/// place.
#[test]
fn window_shown() {
    let Some(device) = window_device() else {
        return;
    };
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let sources = shown_frame_programs();
    assert!(
        !sources.is_empty(),
        "no frame program a shown window can run"
    );
    let dir = scratch("window-shown");
    let mut failures = Vec::new();
    for source in &sources {
        for mode in MODES {
            let label = format!("{} ({mode:?}) with a window", source.display());
            if let Err(message) = shown_frames(&dir, source, mode, device) {
                failures.push(format!("{label}: {message}"));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("runs with a window", sources.len() * MODES.len(), failures);
}

/// One run of `window_shown`.
fn shown_frames(dir: &Path, source: &Path, mode: Mode, device: Device) -> Result<(), String> {
    let stem = source.file_stem().unwrap().to_string_lossy();
    let files = dir.join(format!("{stem}-{mode:?}"));
    std::fs::create_dir_all(&files).expect("create a directory for captures");
    let exe = files.join("program");
    build(source, &exe, mode)?;
    let pipe = files.join("commands");
    let made = Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo {}", pipe.display());
    let commands = std::fs::read(source.with_extension("drive")).expect("read commands");
    let expected = std::fs::read_to_string(source.with_extension("frames")).ok();
    let captures = String::from_utf8_lossy(&commands)
        .lines()
        .filter(|line| line.trim_start().starts_with("capture"))
        .count();
    // Without a `.frames` file the commands end at the last capture, so
    // that the window is still shown when the picture is taken.
    let commands = if expected.is_none() {
        let text = String::from_utf8_lossy(&commands).into_owned();
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let last = lines
            .iter()
            .rposition(|line| line.trim_start().starts_with("capture"))
            .map_or(lines.len(), |at| at + 1);
        lines[..last].concat().into_bytes()
    } else {
        commands
    };
    // A frame of more than one page is listed whole: its count comes from
    // a run with no device.
    let counted = run_within(&mut on_cpu(&exe, source), RUN_LIMIT);
    let commands = match with_pages(&String::from_utf8_lossy(&commands), &counted.drive) {
        Some(paged) => paged.into_bytes(),
        None => commands,
    };

    let mut shown = Shown::start(&exe, &files, Some(&pipe), device);
    // The program opens the pipe when its first tick begins; the commands
    // are written, and the pipe stays open until the picture is taken.
    let (close, closed) = std::sync::mpsc::channel::<()>();
    let writer = {
        let pipe = pipe.clone();
        std::thread::spawn(move || {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .open(&pipe)
                .expect("open the pipe");
            let _ = file.write_all(&commands);
            let _ = closed.recv();
        })
    };
    let mut scanned = 0usize;
    let mut seen_captures = 0usize;
    let answered = shown.wait_for(Duration::from_secs(120), |said| {
        let added = &said[scanned..];
        scanned = said.len();
        match &expected {
            Some(expected) => {
                if added.is_empty() && !expected.is_empty() {
                    return false;
                }
                let answers = split_drive(said).0;
                other_answers(&answers) == *expected
            }
            None => {
                seen_captures += added
                    .lines()
                    .filter_map(|line| line.strip_prefix("midnight: drive: "))
                    .filter_map(capture_answer)
                    .count();
                seen_captures == captures
            }
        }
    });
    let picture = files.join("screen.ppm");
    let taken = answered && {
        std::thread::sleep(Duration::from_millis(300));
        Command::new("grim")
            .args(["-t", "ppm"])
            .arg(&picture)
            .status()
            .is_ok_and(|status| status.success())
    };
    let _ = close.send(());
    if !answered {
        // Opening read+write never blocks on a FIFO and unblocks the writer
        // if the program never opened the pipe.
        let _ = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pipe);
    }
    let _ = writer.join();
    let mut run = shown.finish(Duration::from_secs(30));
    let said = window_said(&mut run, device);
    run.stderr = cpu_runs_as_stated(&run.stderr, cpu_reason_of(source).as_deref(), false)?;
    if run.status != Some(0) || !run.stderr.is_empty() || !taken {
        return Err(format!(
            "exited with {:?}, picture taken {taken}, {said:?}\n--- answers\n{}--- stderr\n{}---",
            run.status, run.drive, run.stderr
        ));
    }
    said?;
    if let Some(expected) = &expected
        && other_answers(&run.drive) != *expected
    {
        return Err(format!(
            "the answers differ from the headless run's\n--- expected\n{expected}--- actual\n{}---",
            run.drive
        ));
    }
    let out = std::fs::read_to_string(source.with_extension("out")).unwrap_or_default();
    if run.stdout != out {
        return Err(format!(
            "standard output differs from the .out file\n--- actual\n{}---",
            run.stdout
        ));
    }
    check_captures(&run.drive, &files)?;
    let assets = load_program_assets(source, &files.join("assets"))?;
    check_drawn(&run.drive, &files, &assets)?;

    let last = run
        .drive
        .lines()
        .filter_map(capture_answer)
        .next_back()
        .ok_or("no capture")?;
    let capture = std::fs::read(files.join(last.0)).expect("read the capture");
    let (width, height, pixels) = png_pixels(&capture)?;
    let (width, height) = (width as usize, height as usize);
    let screen = std::fs::read(&picture).expect("read the picture");
    let (screen_width, screen_height, screen) = ppm_pixels(&screen)?;
    if width > screen_width || height > screen_height {
        return Err(format!(
            "a capture of {width}x{height} is larger than the picture"
        ));
    }
    let wrong = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let captured = &pixels[(y * width + x) * 4..][..3];
            let seen = &screen[(y * screen_width + x) * 3..][..3];
            captured != seen
        })
        .count();
    if wrong != 0 {
        return Err(format!(
            "{wrong} of {} pixels of the picture are not those of {}",
            width * height,
            last.0
        ));
    }
    Ok(())
}

/// A program that opens a window titled `TITLE`, runs 120 ticks and prints
/// how many seconds they took.
const KEEPS_TIME: &str = "\
Window.open(\"TITLE\", 320, 200)
start = clock
while Time.tick < 120
  World.tick
end
puts clock - start
";

/// `KEEPS_TIME` with a system that draws ten thousand shapes a tick, of
/// the four kinds.
const KEEPS_TIME_DRAWING: &str = "\
render system show
  i = 0
  while i < 2500
    x = (i * 37) % 320
    y = (i * 53) % 200
    c = Color(i % 256, (i * 3) % 256, 200)
    Draw.rect(x, y, 6, 4, c)
    Draw.circle(x + 3, y + 2, 2.5, c)
    Draw.line(x, y, x + 9, y + 5, 1.5, c)
    Draw.triangle(x, y, x + 5, y + 1, x + 2, y + 6, Color(0, 0, 0, 128))
    i += 1
  end
end

Window.open(\"TITLE\", 320, 200)
start = clock
while Time.tick < 120
  World.tick
end
puts clock - start
";

const KEEPS_TIME_RUN: &str = "\
component Dot
  x: Float
  prev_x: Float
end

system step
  every Dot do |d|
    d.prev_x = d.x
    d.x += 1.0
  end
  World.stop if Time.tick >= 119
end

render system show
  every Dot do |d|
    rx = Math.lerp(d.prev_x, d.x, Time.alpha)
    Draw.circle(rx, 100.0, 6.0, Color(255, 200, 0))
  end
end

spawn Dot(10.0, 10.0)
Window.open(\"TITLE\", 320, 200)
start = clock
World.run
puts clock - start
";

/// Window mode: 120 ticks of a window take 1.9 to 2.3 seconds with the
/// output at 60 Hz, at 144 Hz, and with the window on a workspace that is
/// not shown, in release and debug builds, for manual `World.tick` (empty
/// and drawing 10,000 shapes) and decoupled `World.run` with `Time.alpha`.
#[test]
fn window_keeps_time() {
    let Some(device) = window_device() else {
        return;
    };
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = scratch("window-keeps-time");
    let cases = [
        ("at 60 Hz", "midnight keeps time", "1280x720@60Hz"),
        ("at 144 Hz", "midnight keeps time", "1280x720@144Hz"),
        ("not shown", "midnight hidden", "1280x720@60Hz"),
    ];
    let mut failures = Vec::new();
    let mut again = Vec::new();
    let mut times = Vec::new();
    let programs = [
        ("", KEEPS_TIME),
        (", drawing", KEEPS_TIME_DRAWING),
        (", run", KEEPS_TIME_RUN),
    ];
    // Runs `exe` on an output of `output`; on a miss, whether its only
    // miss is taking longer than 2.3 seconds, and what went wrong.
    let mut keep_time = |exe: &Path, label: &str, title: &str, output: &str| {
        sway(&["output", "HEADLESS-1", "mode", output]);
        let mut shown = Shown::start(exe, &dir, None, device);
        let opened = shown.wait_for(Duration::from_secs(30), |said| {
            said.contains("midnight: window: ")
        });
        let visible = if opened { sway_shows(title) } else { None };
        let mut run = shown.finish(Duration::from_secs(30));
        let said = window_said(&mut run, device);
        let seconds = run.stdout.trim().parse::<f64>().ok();
        times.push(format!("{label} {seconds:?}"));
        let shown_as_asked = visible == Some(title != "midnight hidden");
        let ran = run.status == Some(0) && run.stderr.is_empty() && said.is_ok() && shown_as_asked;
        if ran && seconds.is_some_and(|seconds| (1.9..=2.3).contains(&seconds)) {
            return Ok(());
        }
        let slow = ran && seconds.is_some_and(|seconds| seconds > 2.3);
        Err((
            slow,
            format!(
                "{label}: exited with {:?}, {said:?}, shown {visible:?}, took {seconds:?} s\n\
                 --- stdout\n{}--- stderr\n{}---",
                run.status, run.stdout, run.stderr
            ),
        ))
    };
    for mode in MODES {
        for ((what, title, output), (drawing, program)) in cases
            .iter()
            .flat_map(|case| programs.iter().map(move |program| (*case, *program)))
        {
            let label = format!("{what}{drawing} ({mode:?})");
            let name = format!(
                "{}{}",
                title.replace(' ', "_"),
                drawing.replace([',', ' '], "_")
            );
            let source = dir.join(format!("{name}.12am"));
            std::fs::write(&source, program.replace("TITLE", title)).expect("write a program");
            let exe = dir.join(format!("{name}-{mode:?}"));
            if let Err(message) = build(&source, &exe, mode) {
                failures.push(message);
                continue;
            }
            match keep_time(&exe, &label, title, output) {
                Ok(()) => {}
                Err((true, _)) => again.push((exe, label, title, output)),
                Err((false, failure)) => failures.push(failure),
            }
        }
    }
    // A run whose only miss is taking longer than 2.3 seconds runs once
    // more after all the others: the machine may have been busy with
    // other work.
    for (exe, label, title, output) in again {
        if let Err((_, failure)) = keep_time(&exe, &label, title, output) {
            failures.push(failure);
        }
    }
    sway(&["output", "HEADLESS-1", "mode", "1280x720@60Hz"]);
    let _ = std::fs::remove_dir_all(&dir);
    note(&format!("window_keeps_time: {}", times.join(", ")));
    report(
        "runs that keep time",
        cases.len() * programs.len() * MODES.len(),
        failures,
    );
}

/// A program with a window that says what happens to it and ends when it
/// is closed.
const WATCHED: &str = "\
Window.open(\"midnight watched\", 320, 200)

system report
  on WindowResized do |size|
    puts \"#{size.width}x#{size.height} points, #{size.pixel_width}x#{size.pixel_height} pixels\"
  end
  on WindowClosed do
    puts \"closed, open #{Window.open?}\"
  end
end

World.run
puts \"World.run ended\"
";

/// Runs `WATCHED` in both build modes with a window, gives the compositor
/// the commands in `act` once it is shown, and requires `printed` on
/// standard output.
fn watched(name: &str, act: &[&[&str]], printed: &str) {
    let Some(device) = window_device() else {
        return;
    };
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = scratch(name);
    let source = dir.join("watched.12am");
    std::fs::write(&source, WATCHED).expect("write a program");
    let mut failures = Vec::new();
    for mode in MODES {
        let exe = exe_path(&dir, &source, mode);
        if let Err(message) = build(&source, &exe, mode) {
            failures.push(message);
            continue;
        }
        let mut shown = Shown::start(&exe, &dir, None, device);
        let opened = shown.wait_for(Duration::from_secs(30), |said| {
            said.contains("midnight: window: ")
        });
        if opened {
            for args in act {
                std::thread::sleep(Duration::from_millis(300));
                sway(args);
            }
        }
        let mut run = shown.finish(Duration::from_secs(10));
        let said = window_said(&mut run, device);
        if run.status != Some(0) || !run.stderr.is_empty() || said.is_err() || run.stdout != printed
        {
            failures.push(format!(
                "{mode:?}: exited with {:?}, {said:?}\n--- expected\n{printed}--- stdout\n{}--- stderr\n{}---",
                run.status, run.stdout, run.stderr
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("runs with a window", MODES.len(), failures);
}

/// Window mode: a shown window takes no `resize` or `scale`, which need
/// `MIDNIGHT_WINDOW=headless`.
#[test]
fn window_shown_takes_no_resize() {
    let Some(device) = window_device() else {
        return;
    };
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = scratch("window-no-resize");
    let exe = build_text(&dir, "driven", DRIVEN);
    let mut failures = Vec::new();
    for name in ["resize 10 10", "scale 2"] {
        let commands = dir.join("commands.drive");
        std::fs::write(&commands, format!("tick\n{name}\n")).expect("write commands");
        let mut run = Shown::start(&exe, &dir, Some(&commands), device).finish(RUN_LIMIT);
        let word = name.split(' ').next().unwrap();
        let expected = format!(
            "tick\n{}:2: `{word}` needs MIDNIGHT_WINDOW=headless\n",
            commands.display()
        );
        let said = window_said(&mut run, device);
        if run.status != Some(1) || run.drive != expected || said.is_err() {
            failures.push(format!(
                "{name}: exited with {:?}, {said:?}\n--- expected\n{expected}--- answers\n{}---",
                run.status, run.drive
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("shown windows given resize or scale", 2, failures);
}

/// Window mode: a close by the compositor ends `World.run`, after a tick
/// in which `WindowClosed` is seen.
#[test]
fn window_closes() {
    watched(
        "window-closes",
        &[&["[title=\"midnight watched\"]", "kill"]],
        "closed, open false\nWorld.run ended\n",
    );
}

/// Window mode: a resize by the compositor arrives as one `WindowResized`
/// with the new sizes.
#[test]
fn window_resized() {
    watched(
        "window-resized",
        &[
            &[
                "[title=\"midnight watched\"]",
                "resize",
                "set",
                "400",
                "300",
            ],
            &["[title=\"midnight watched\"]", "kill"],
        ],
        "400x300 points, 400x300 pixels\nclosed, open false\nWorld.run ended\n",
    );
}

/// Parses pretty-printed JSON (such as `swaymsg -t get_tree`) into
/// `json_lines::Value`.
fn parse_pretty_json(input: &str) -> Result<json_lines::Value, String> {
    struct Reader<'a> {
        bytes: &'a [u8],
        pos: usize,
    }
    impl<'a> Reader<'a> {
        fn ws(&mut self) {
            while self
                .bytes
                .get(self.pos)
                .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
            {
                self.pos += 1;
            }
        }
        fn peek(&self) -> Option<u8> {
            self.bytes.get(self.pos).copied()
        }
        fn value(&mut self) -> Result<json_lines::Value, String> {
            self.ws();
            match self.peek() {
                Some(b'{') => self.object(),
                Some(b'[') => self.array(),
                Some(b'"') => self.string().map(json_lines::Value::Str),
                Some(b't') => {
                    self.expect(b"true")?;
                    Ok(json_lines::Value::Bool(true))
                }
                Some(b'f') => {
                    self.expect(b"false")?;
                    Ok(json_lines::Value::Bool(false))
                }
                Some(b'n') => {
                    self.expect(b"null")?;
                    Ok(json_lines::Value::Null)
                }
                Some(b'-' | b'0'..=b'9') => self.number(),
                other => Err(format!("unexpected byte {other:?} at {}", self.pos)),
            }
        }
        fn expect(&mut self, word: &[u8]) -> Result<(), String> {
            if self.bytes.get(self.pos..self.pos + word.len()) == Some(word) {
                self.pos += word.len();
                Ok(())
            } else {
                Err(format!("expected {:?} at {}", word, self.pos))
            }
        }
        fn string(&mut self) -> Result<String, String> {
            if self.peek() != Some(b'"') {
                return Err(format!("expected '\"' at {}", self.pos));
            }
            self.pos += 1;
            let mut out = String::new();
            while let Some(b) = self.peek() {
                self.pos += 1;
                if b == b'"' {
                    return Ok(out);
                }
                if b == b'\\' {
                    let esc = self.peek().ok_or("truncated escape")?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(
                                self.bytes
                                    .get(self.pos..self.pos + 4)
                                    .ok_or("truncated \\u")?,
                            )
                            .map_err(|_| "invalid utf8 in \\u")?;
                            self.pos += 4;
                            let code =
                                u32::from_str_radix(hex, 16).map_err(|_| "bad hex in \\u")?;
                            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        }
                        _ => return Err(format!("bad escape \\{}", esc as char)),
                    }
                } else {
                    let start = self.pos - 1;
                    let s =
                        std::str::from_utf8(&self.bytes[start..]).map_err(|_| "invalid utf8")?;
                    let ch = s.chars().next().ok_or("eof")?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
            Err("unterminated string".to_string())
        }
        fn number(&mut self) -> Result<json_lines::Value, String> {
            let start = self.pos;
            while self
                .bytes
                .get(self.pos)
                .is_some_and(|b| matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
            {
                self.pos += 1;
            }
            let text =
                std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "bad number")?;
            Ok(json_lines::Value::Number(text.to_string()))
        }
        fn array(&mut self) -> Result<json_lines::Value, String> {
            self.pos += 1;
            let mut items = Vec::new();
            self.ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(json_lines::Value::Array(items));
            }
            loop {
                items.push(self.value()?);
                self.ws();
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b']') => {
                        self.pos += 1;
                        return Ok(json_lines::Value::Array(items));
                    }
                    other => return Err(format!("array expected ',' or ']', got {other:?}")),
                }
            }
        }
        fn object(&mut self) -> Result<json_lines::Value, String> {
            self.pos += 1;
            let mut members = Vec::new();
            self.ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(json_lines::Value::Object(members));
            }
            loop {
                self.ws();
                let key = self.string()?;
                self.ws();
                if self.peek() != Some(b':') {
                    return Err(format!("expected ':' at {}", self.pos));
                }
                self.pos += 1;
                let val = self.value()?;
                members.push((key, val));
                self.ws();
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b'}') => {
                        self.pos += 1;
                        return Ok(json_lines::Value::Object(members));
                    }
                    other => return Err(format!("object expected ',' or '}}', got {other:?}")),
                }
            }
        }
    }
    let mut reader = Reader {
        bytes: input.as_bytes(),
        pos: 0,
    };
    let val = reader.value()?;
    reader.ws();
    if reader.pos != reader.bytes.len() {
        return Err(format!("trailing bytes at {}", reader.pos));
    }
    Ok(val)
}

#[derive(Debug, PartialEq, Eq)]
struct SwayWindowGeom {
    floating: bool,
    rect: (i64, i64),
    geometry: (i64, i64),
}

/// Finds a window titled `title` in Sway's `get_tree` JSON and returns its
/// floating state, container `rect`, and client `geometry`.
fn sway_window_geometry(title: &str) -> Option<SwayWindowGeom> {
    fn dims(node: &json_lines::Value, key: &str) -> Option<(i64, i64)> {
        let obj = node.get(key)?;
        Some((
            obj.get("width").and_then(json_lines::Value::as_i64)?,
            obj.get("height").and_then(json_lines::Value::as_i64)?,
        ))
    }
    fn walk(node: &json_lines::Value, floating: bool, title: &str) -> Option<SwayWindowGeom> {
        if node.get("name").and_then(json_lines::Value::as_str) == Some(title)
            && let (Some(rect), Some(geometry)) = (dims(node, "rect"), dims(node, "geometry"))
        {
            return Some(SwayWindowGeom {
                floating,
                rect,
                geometry,
            });
        }
        if let Some(nodes) = node.get("nodes").and_then(json_lines::Value::as_array) {
            for child in nodes {
                if let Some(found) = walk(child, floating, title) {
                    return Some(found);
                }
            }
        }
        if let Some(nodes) = node
            .get("floating_nodes")
            .and_then(json_lines::Value::as_array)
        {
            for child in nodes {
                if let Some(found) = walk(child, true, title) {
                    return Some(found);
                }
            }
        }
        None
    }
    let tree = parse_pretty_json(&sway(&["-t", "get_tree"])).expect("parse sway tree");
    walk(&tree, false, title)
}

/// Window mode (tiling compositor): under `MIDNIGHT_COMPOSITOR_TILE=1` (no
/// catch-all `floating enable` rule), a resizable 320x200 window tiles to the
/// output size inside `nodes`, while a `resizable: false` 320x200 window
/// auto-floats inside `floating_nodes` at 320x200 and keeps its 320x200
/// surface geometry and `Window` sizes after `swaymsg resize set 400 300`.
#[test]
fn window_fixed_floats_in_tiling_wm() {
    let Some(device) = window_device() else {
        return;
    };
    assert!(
        std::env::var_os("MIDNIGHT_COMPOSITOR_TILE").is_some(),
        "window_fixed_floats_in_tiling_wm must run under MIDNIGHT_COMPOSITOR_TILE=1"
    );
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = scratch("window-tiling");
    let wait_geom = |title: &str| {
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(geom) = sway_window_geometry(title) {
                return Some(geom);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    };

    let resizable_src = "\
Window.open(\"midnight tiled\", 320, 200)
puts \"resizable=#{Window.resizable?}\"
system report
  on WindowClosed do
    puts \"closed #{Window.width}x#{Window.height} resizable=#{Window.resizable?}\"
  end
end
World.run
";
    let fixed_src = "\
Window.open(\"midnight fixed\", 320, 200, resizable: false)
puts \"resizable=#{Window.resizable?}\"
system report
  on WindowResized do |s|
    puts \"resized #{s.width}x#{s.height}\"
  end
  on WindowClosed do
    puts \"closed #{Window.width}x#{Window.height} resizable=#{Window.resizable?}\"
  end
end
World.run
";
    let resizable_path = dir.join("tiled.12am");
    let fixed_path = dir.join("fixed.12am");
    std::fs::write(&resizable_path, resizable_src).expect("write tiled");
    std::fs::write(&fixed_path, fixed_src).expect("write fixed");

    let mut failures = Vec::new();
    for mode in MODES {
        let res_exe = exe_path(&dir, &resizable_path, mode);
        let fix_exe = exe_path(&dir, &fixed_path, mode);
        if let Err(m) = build(&resizable_path, &res_exe, mode) {
            failures.push(m);
            continue;
        }
        if let Err(m) = build(&fixed_path, &fix_exe, mode) {
            failures.push(m);
            continue;
        }

        // 1. Default resizable window tiles into `nodes` at output size (1280x720).
        let mut shown = Shown::start(&res_exe, &dir, None, device);
        let opened = shown.wait_for(Duration::from_secs(30), |said| {
            said.contains("midnight: window: ")
        });
        let res_geom = if opened {
            let geom = wait_geom("midnight tiled");
            std::thread::sleep(Duration::from_millis(200));
            sway(&["[title=\"midnight tiled\"]", "kill"]);
            geom
        } else {
            None
        };
        let mut run = shown.finish(Duration::from_secs(10));
        let said = window_said(&mut run, device);
        if !matches!(
            res_geom,
            Some(SwayWindowGeom {
                floating: false,
                rect: (1280, 720),
                ..
            })
        ) {
            failures.push(format!(
                "{mode:?} tiled: expected (floating=false, rect=1280x720), got {res_geom:?}"
            ));
        }
        if let Ok(ref line) = said
            && line.ends_with(", fixed")
        {
            failures.push(format!(
                "{mode:?} tiled: info line unexpectedly had `, fixed`: {line}"
            ));
        }
        if run.status != Some(0)
            || !run.stderr.is_empty()
            || said.is_err()
            || run.stdout != "resizable=true\nclosed 1280x720 resizable=true\n"
        {
            failures.push(format!(
                "{mode:?} tiled: status={:?} said={said:?}\nstdout:\n{}\nstderr:\n{}",
                run.status, run.stdout, run.stderr
            ));
        }

        // 2. Non-resizable window auto-floats into `floating_nodes` at 320x200
        //    and keeps its 320x200 geometry and sizes after `swaymsg resize set 400 300`.
        let mut shown = Shown::start(&fix_exe, &dir, None, device);
        let opened = shown.wait_for(Duration::from_secs(30), |said| {
            said.contains("midnight: window: ")
        });
        let before_geom = if opened {
            wait_geom("midnight fixed")
        } else {
            None
        };
        let after_geom = if opened {
            let _ = Command::new("swaymsg")
                .args(["[title=\"midnight fixed\"]", "resize", "set", "400", "300"])
                .output()
                .expect("run swaymsg resize");
            std::thread::sleep(Duration::from_millis(300));
            let geom = sway_window_geometry("midnight fixed");
            sway(&["[title=\"midnight fixed\"]", "kill"]);
            geom
        } else {
            None
        };
        let mut run = shown.finish(Duration::from_secs(10));
        let said = window_said(&mut run, device);
        if before_geom
            != Some(SwayWindowGeom {
                floating: true,
                rect: (320, 200),
                geometry: (320, 200),
            })
        {
            failures.push(format!(
                "{mode:?} fixed before resize: expected (floating=true, rect=320x200, geom=320x200), got {before_geom:?}"
            ));
        }
        if !matches!(
            after_geom,
            Some(SwayWindowGeom {
                floating: true,
                geometry: (320, 200),
                ..
            })
        ) {
            failures.push(format!(
                "{mode:?} fixed after resize: expected floating with geometry 320x200, got {after_geom:?}"
            ));
        }
        if let Ok(ref line) = said
            && !line.ends_with(", fixed")
        {
            failures.push(format!(
                "{mode:?} fixed: info line missing `, fixed`: {line}"
            ));
        }
        if run.status != Some(0)
            || !run.stderr.is_empty()
            || said.is_err()
            || run.stdout != "resizable=false\nclosed 320x200 resizable=false\n"
        {
            failures.push(format!(
                "{mode:?} fixed: status={:?} said={said:?}\nstdout:\n{}\nstderr:\n{}",
                run.status, run.stdout, run.stderr
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    report(
        "tiling-WM resizable vs fixed windows",
        MODES.len() * 2,
        failures,
    );
}

// ---- Input from a compositor -----------------------------------------------

/// The evdev code of the key at each position `Key` names, in the order of
/// `Key`.
const KEY_CODES: [(&str, u32); 105] = [
    ("A", 30),
    ("B", 48),
    ("C", 46),
    ("D", 32),
    ("E", 18),
    ("F", 33),
    ("G", 34),
    ("H", 35),
    ("I", 23),
    ("J", 36),
    ("K", 37),
    ("L", 38),
    ("M", 50),
    ("N", 49),
    ("O", 24),
    ("P", 25),
    ("Q", 16),
    ("R", 19),
    ("S", 31),
    ("T", 20),
    ("U", 22),
    ("V", 47),
    ("W", 17),
    ("X", 45),
    ("Y", 21),
    ("Z", 44),
    ("Digit1", 2),
    ("Digit2", 3),
    ("Digit3", 4),
    ("Digit4", 5),
    ("Digit5", 6),
    ("Digit6", 7),
    ("Digit7", 8),
    ("Digit8", 9),
    ("Digit9", 10),
    ("Digit0", 11),
    ("Enter", 28),
    ("Escape", 1),
    ("Backspace", 14),
    ("Tab", 15),
    ("Space", 57),
    ("Minus", 12),
    ("Equal", 13),
    ("BracketLeft", 26),
    ("BracketRight", 27),
    ("Backslash", 43),
    ("Semicolon", 39),
    ("Quote", 40),
    ("Backquote", 41),
    ("Comma", 51),
    ("Period", 52),
    ("Slash", 53),
    ("CapsLock", 58),
    ("F1", 59),
    ("F2", 60),
    ("F3", 61),
    ("F4", 62),
    ("F5", 63),
    ("F6", 64),
    ("F7", 65),
    ("F8", 66),
    ("F9", 67),
    ("F10", 68),
    ("F11", 87),
    ("F12", 88),
    ("PrintScreen", 99),
    ("ScrollLock", 70),
    ("Pause", 119),
    ("Insert", 110),
    ("Home", 102),
    ("PageUp", 104),
    ("Delete", 111),
    ("End", 107),
    ("PageDown", 109),
    ("ArrowRight", 106),
    ("ArrowLeft", 105),
    ("ArrowDown", 108),
    ("ArrowUp", 103),
    ("NumLock", 69),
    ("NumpadDivide", 98),
    ("NumpadMultiply", 55),
    ("NumpadSubtract", 74),
    ("NumpadAdd", 78),
    ("NumpadEnter", 96),
    ("Numpad1", 79),
    ("Numpad2", 80),
    ("Numpad3", 81),
    ("Numpad4", 75),
    ("Numpad5", 76),
    ("Numpad6", 77),
    ("Numpad7", 71),
    ("Numpad8", 72),
    ("Numpad9", 73),
    ("Numpad0", 82),
    ("NumpadDecimal", 83),
    ("IntlBackslash", 86),
    ("ContextMenu", 127),
    ("ControlLeft", 29),
    ("ShiftLeft", 42),
    ("AltLeft", 56),
    ("MetaLeft", 125),
    ("ControlRight", 97),
    ("ShiftRight", 54),
    ("AltRight", 100),
    ("MetaRight", 126),
];

/// The evdev code of each `MouseButton`, in the order of `MouseButton`.
const BUTTON_CODES: [(&str, u32); 5] = [
    ("Left", 272),
    ("Middle", 274),
    ("Right", 273),
    ("Back", 275),
    ("Forward", 276),
];

/// The evdev code of the key `Key::name`.
fn key_code(name: &str) -> Option<u32> {
    KEY_CODES
        .iter()
        .find(|(key, _)| *key == name)
        .map(|&(_, code)| code)
}

/// The evdev code of the button `MouseButton::name`.
fn button_code(name: &str) -> Option<u32> {
    BUTTON_CODES
        .iter()
        .find(|(button, _)| *button == name)
        .map(|&(_, code)| code)
}

/// `tests/window/input.c`, built: the program `MIDNIGHT_TEST_INPUT_CLIENT`
/// names, when it is set.
fn input_client_path() -> Option<PathBuf> {
    std::env::var_os("MIDNIGHT_TEST_INPUT_CLIENT")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

/// The socket of the compositor of `tests/window/compositor.sh`.
fn compositor_socket() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR inside compositor.sh");
    let display =
        std::env::var_os("WAYLAND_DISPLAY").expect("WAYLAND_DISPLAY inside compositor.sh");
    Path::new(&dir).join(display)
}

/// `tests/window/input.c` connected to a compositor: a virtual keyboard and
/// pointer. While it runs, every window in that compositor gets the focus
/// and the pointer. It is stopped when dropped.
struct InputClient {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    answers: std::sync::mpsc::Receiver<String>,
    stderr: Option<std::thread::JoinHandle<String>>,
}

impl InputClient {
    /// Starts the client on the compositor whose socket is `socket`, an
    /// absolute path, and waits until it says its devices are ready.
    fn start(socket: &Path) -> Result<InputClient, String> {
        use std::io::{BufRead, Read};
        let path = input_client_path().ok_or("MIDNIGHT_TEST_INPUT_CLIENT is not set")?;
        let mut child = Command::new(&path)
            .arg(socket)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("can't run {}: {error}", path.display()))?;
        let stdout = child.stdout.take().expect("piped");
        let mut stderr = child.stderr.take().expect("piped");
        let (send, answers) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let stderr = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        });
        let mut client = InputClient {
            stdin: child.stdin.take(),
            child,
            answers,
            stderr: Some(stderr),
        };
        client.answer("ready")?;
        Ok(client)
    }

    /// Waits up to ten seconds for the line `expected`.
    fn answer(&mut self, expected: &str) -> Result<(), String> {
        match self.answers.recv_timeout(Duration::from_secs(10)) {
            Ok(line) if line == expected => Ok(()),
            Ok(line) => Err(format!("the input client said {line:?}, not {expected:?}")),
            Err(_) => Err(format!(
                "the input client did not say {expected:?}: {}",
                self.stop()
            )),
        }
    }

    /// Sends one command and waits until the compositor has handled it.
    fn send(&mut self, command: &str) -> Result<(), String> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err("the input client is stopped".to_string());
        };
        if let Err(error) = writeln!(stdin, "{command}").and_then(|()| stdin.flush()) {
            return Err(format!("`{command}`: {error}: {}", self.stop()));
        }
        self.answer("ok")
            .map_err(|error| format!("`{command}`: {error}"))
    }

    /// Ends the client's input, waits up to five seconds for it to end and
    /// kills it otherwise. Returns its status and what it wrote to
    /// standard error.
    fn stop(&mut self) -> String {
        self.stdin = None;
        let started = Instant::now();
        let status = loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                break status.code();
            }
            if started.elapsed() > Duration::from_secs(5) {
                let _ = self.child.kill();
                let _ = self.child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let said = self
            .stderr
            .take()
            .map(|thread| thread.join().unwrap_or_default())
            .unwrap_or_default();
        format!("status {status:?}, said {said:?}")
    }
}

impl Drop for InputClient {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Runs the input client with `args` and `input`, and returns its status
/// and what it wrote to standard error, or `None` for the status when it
/// ran for more than ten seconds.
fn input_client_run(args: &[&OsStr], input: &str) -> (Option<i32>, String) {
    use std::io::Read;
    let path = input_client_path().expect("MIDNIGHT_TEST_INPUT_CLIENT is set");
    let mut child = Command::new(path)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run the input client");
    let mut stdin = child.stdin.take().expect("piped");
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait for the input client") {
            break status.code();
        }
        if started.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut said = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut said);
    }
    (status, said)
}

/// The input client connects only to an absolute socket path given as its
/// one argument: with none, two, a relative path or a path where no
/// socket is, it stops with status 1 and says why. It runs when
/// `MIDNIGHT_TEST_INPUT_CLIENT` names the client, and needs no compositor.
#[test]
fn input_client_needs_an_absolute_socket() {
    if input_client_path().is_none() {
        return;
    }
    let missing = std::env::temp_dir().join("midnight-no-socket-here");
    let usage = "input: usage: input /ABSOLUTE/PATH/OF/THE/SOCKET\n";
    let cases: [(Vec<&OsStr>, &str); 4] = [
        (vec![], usage),
        (vec![OsStr::new("/a"), OsStr::new("/b")], usage),
        (
            vec![OsStr::new("wayland-0")],
            "input: the socket must be an absolute path: wayland-0\n",
        ),
        (vec![missing.as_os_str()], "input: can't connect to "),
    ];
    let mut failures = Vec::new();
    for (args, said) in &cases {
        let run = input_client_run(args, "");
        if run.0 != Some(1) || !run.1.starts_with(said) {
            failures.push(format!("{args:?}: {run:?}, expected status 1 and {said:?}"));
        }
    }
    report("runs of the input client", cases.len(), failures);
}

/// Window mode: the input client refuses a compositor whose output is not
/// headless. Inside the test compositor a second sway runs with the Wayland
/// backend, whose output is `WL-1`; the client pointed at it stops with
/// status 1 and says so, and that sway lists no virtual device.
#[test]
fn input_client_refuses_a_desktop() {
    if window_device().is_none() {
        return;
    }
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    assert!(
        input_client_path().is_some(),
        "MIDNIGHT_TEST_INPUT_CLIENT is not set"
    );
    let dir = scratch("input-refuses");
    std::fs::write(dir.join("config"), "xwayland disable\n").expect("write sway's config");
    let mut sway = Command::new("sway")
        .arg("-c")
        .arg(dir.join("config"))
        .env_remove("SWAYSOCK")
        .env_remove("WLR_LIBINPUT_NO_DEVICES")
        .env("XDG_RUNTIME_DIR", &dir)
        .env("WAYLAND_DISPLAY", compositor_socket())
        .env("WLR_BACKENDS", "wayland")
        .env("WLR_RENDERER", "pixman")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(dir.join("sway.log")).expect("create sway's log"))
        .spawn()
        .expect("run sway");
    let found = |prefix: &str, suffix: &str| {
        std::fs::read_dir(&dir).ok()?.flatten().find_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name.starts_with(prefix) && name.ends_with(suffix) && !name.ends_with(".lock"))
                .then(|| entry.path())
        })
    };
    let started = Instant::now();
    let (socket, ipc) = loop {
        if let (Some(socket), Some(ipc)) = (found("wayland-", ""), found("sway-ipc.", ".sock")) {
            break (socket, ipc);
        }
        if started.elapsed() > Duration::from_secs(10)
            || sway.try_wait().is_ok_and(|status| status.is_some())
        {
            let _ = sway.kill();
            let _ = sway.wait();
            panic!(
                "the second sway did not start:\n{}",
                std::fs::read_to_string(dir.join("sway.log")).unwrap_or_default()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let swaymsg = |kind: &str| {
        let output = Command::new("swaymsg")
            .arg("-s")
            .arg(&ipc)
            .args(["-t", kind])
            .output()
            .expect("run swaymsg");
        text(&output.stdout)
    };
    let outputs = swaymsg("get_outputs");
    let run = input_client_run(&[socket.as_os_str()], "key down 30\nkey up 30\n");
    let inputs = swaymsg("get_inputs");
    let _ = sway.kill();
    let _ = sway.wait();
    let mut failures = Vec::new();
    if !outputs.contains("\"name\": \"WL-1\"") {
        failures.push(format!("the second sway's output is not WL-1: {outputs}"));
    }
    let refused = "input: output WL-1 is not headless; nothing was sent\n";
    if run.0 != Some(1) || run.1 != refused {
        failures.push(format!("the input client did not refuse: {run:?}"));
    }
    if inputs.trim() != "[]" {
        failures.push(format!("the second sway has an input device: {inputs}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
    report("refusals", 1, failures);
}

/// Window mode: the input client on the test compositor carries out a
/// key command for every `Key`, a button command for every `MouseButton`
/// and turns of the wheel, and stops with status 1 at a command it does
/// not know or a number out of range.
#[test]
fn input_client_takes_its_commands() {
    if window_device().is_none() {
        return;
    }
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let socket = compositor_socket();
    let mut failures = Vec::new();
    let mut good = vec!["sync".to_string(), "scroll 0 0".to_string()];
    for (name, _) in KEY_CODES {
        let code = key_code(name).expect("a key of the table");
        good.push(format!("key down {code}"));
        good.push(format!("key up {code}"));
    }
    for (name, _) in BUTTON_CODES {
        let code = button_code(name).expect("a button of the table");
        good.push(format!("button down {code}"));
        good.push(format!("button up {code}"));
    }
    good.extend(["scroll 1 -2", "scroll -0.5 0.25", "scroll 1000 -1000"].map(String::from));
    match InputClient::start(&socket) {
        Ok(mut client) => {
            for command in &good {
                if let Err(message) = client.send(command) {
                    failures.push(message);
                    break;
                }
            }
            let said = client.stop();
            if said != "status Some(0), said \"\"" {
                failures.push(format!("at the end of its input: {said}"));
            }
        }
        Err(message) => failures.push(message),
    }
    let bad = [
        ("bogus", "unknown command `bogus`"),
        ("", "unknown command ``"),
        ("key down 0", "a key's code is from 1 to 767, not `0`"),
        ("key down 768", "a key's code is from 1 to 767, not `768`"),
        ("key down +30", "a key's code is from 1 to 767, not `+30`"),
        (
            "key sideways 30",
            "`key` takes `down` or `up`, not `sideways`",
        ),
        ("key down 30 31", "unknown command `key`"),
        (
            "button up 271",
            "a button's code is from 272 to 279, not `271`",
        ),
        (
            "button up 280",
            "a button's code is from 272 to 279, not `280`",
        ),
        ("scroll 0 1000.5", "`scroll` takes two numbers"),
        ("scroll 0 0.0001", "`scroll` takes two numbers"),
        ("scroll 1 .5", "`scroll` takes two numbers"),
        ("scroll 1", "unknown command `scroll`"),
    ];
    for (command, said) in bad {
        let run = input_client_run(&[socket.as_os_str()], &format!("{command}\n"));
        if run.0 != Some(1) || !run.1.starts_with(&format!("input: {said}")) {
            failures.push(format!(
                "{command:?}: {run:?}, expected status 1 and {said:?}"
            ));
        }
    }
    report("runs of the input client", 1 + bad.len(), failures);
}

/// The commands of a `.drive` file in groups that each end with a `tick`,
/// with the lines the headless run of `exe` prints in the tick that ends
/// each group.
fn tick_groups(exe: &Path, source: &Path) -> Vec<(Vec<String>, Vec<String>)> {
    let commands = std::fs::read_to_string(source.with_extension("drive")).expect("read commands");
    let mut groups = Vec::new();
    let mut group = Vec::new();
    for line in commands.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "tick" {
            groups.push(std::mem::take(&mut group));
        } else {
            group.push(line.to_string());
        }
    }
    assert!(
        group.is_empty(),
        "{}: commands after the last `tick`",
        source.display()
    );
    // Standard output and error in one pipe: the runtime flushes standard
    // output before each answer, so a `tick` answer follows what its tick
    // printed.
    let mut command = Command::new("bash");
    command
        .args(["-c", "exec \"$0\" 2>&1"])
        .arg(exe)
        .env("MIDNIGHT_GPU", "off");
    headless(&mut command, source, false);
    let output = command.output().expect("run the program headless");
    assert!(output.status.success(), "{}", text(&output.stdout));
    let mut printed = Vec::new();
    let mut lines = Vec::new();
    for line in text(&output.stdout).lines() {
        match line.strip_prefix(DRIVE_SAID) {
            Some("tick") => printed.push(std::mem::take(&mut lines)),
            Some(_) => {}
            None => lines.push(line.to_string()),
        }
    }
    assert_eq!(
        printed.len(),
        groups.len(),
        "{}: a `tick` was not answered",
        source.display()
    );
    groups.into_iter().zip(printed).collect()
}

/// A line a program printed, and where.
enum Said {
    Out(String),
    Err(String),
}

/// What a running program has printed so far.
struct Printed {
    lines: std::sync::mpsc::Receiver<Said>,
    stdout: Vec<String>,
    stderr: Vec<String>,
}

impl Printed {
    /// Takes what the program prints until `done` passes, for up to
    /// `limit`. Returns whether it passed.
    fn until(&mut self, limit: Duration, done: impl Fn(&Printed) -> bool) -> bool {
        let started = Instant::now();
        while !done(self) {
            let left = limit.saturating_sub(started.elapsed());
            match self.lines.recv_timeout(left) {
                Ok(Said::Out(line)) => self.stdout.push(line),
                Ok(Said::Err(line)) => self.stderr.push(line),
                Err(_) => return false,
            }
        }
        true
    }
}

/// One run of `window_input`: the program with a window, undriven, with
/// the keyboard and the pointer of `tests/window/input.c` and the
/// compositor's cursor and workspaces. Sends each group of commands, then
/// waits for what the headless run printed in the group's tick.
fn input_from_compositor(
    exe: &Path,
    groups: &[(Vec<String>, Vec<String>)],
    device: Device,
) -> Result<(), String> {
    use std::io::BufRead;
    sway(&["seat", "-", "cursor", "set", "100", "100"]);
    let mut client = InputClient::start(&compositor_socket())?;
    let mut command = Command::new(exe);
    command
        .env("MIDNIGHT_WINDOW", "info")
        .env_remove("MIDNIGHT_DRIVE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    on_device(&mut command, device);
    let mut child = command.spawn().expect("run program");
    let (send, lines) = std::sync::mpsc::channel();
    let out = child.stdout.take().expect("piped");
    let err = child.stderr.take().expect("piped");
    let send_err = send.clone();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            let _ = send.send(Said::Out(line));
        }
    });
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(err).lines().map_while(Result::ok) {
            let _ = send_err.send(Said::Err(line));
        }
    });
    let mut printed = Printed {
        lines,
        stdout: Vec::new(),
        stderr: Vec::new(),
    };
    let limit = Duration::from_secs(10);
    let mut sent = || -> Result<(), String> {
        let ready = printed.until(limit, |p| {
            [
                "midnight: window: focused",
                "midnight: window: pointer inside",
            ]
            .iter()
            .all(|line| p.stderr.iter().any(|said| said == line))
        });
        if !ready {
            return Err(format!(
                "the window got no focus or no pointer: {:?}",
                printed.stderr
            ));
        }
        let mut expected: Vec<String> = Vec::new();
        for (commands, lines) in groups {
            for line in commands {
                let words: Vec<&str> = line.split_whitespace().collect();
                match words.as_slice() {
                    ["key", way @ ("down" | "up"), name] => {
                        let code = key_code(name).ok_or(format!("no code for `{name}`"))?;
                        client.send(&format!("key {way} {code}"))?;
                    }
                    ["mouse", way @ ("down" | "up"), name] => {
                        let code = button_code(name).ok_or(format!("no code for `{name}`"))?;
                        client.send(&format!("button {way} {code}"))?;
                    }
                    ["mouse", "move", x, y] => {
                        sway(&["seat", "-", "cursor", "set", x, y]);
                    }
                    ["mouse", "leave"] => {}
                    ["scroll", dx, dy] => client.send(&format!("scroll {dx} {dy}"))?,
                    ["blur"] => {
                        sway(&["workspace", "2"]);
                    }
                    ["focus"] => {
                        sway(&["workspace", "1"]);
                    }
                    _ => return Err(format!("`{line}` can't be sent from a compositor")),
                }
            }
            expected.extend(lines.iter().cloned());
            let count = expected.len();
            printed.until(limit, |p| p.stdout.len() >= count);
            if printed.stdout != expected {
                return Err(format!(
                    "after {commands:?}\n--- expected\n{}\n--- printed\n{}",
                    expected.join("\n"),
                    printed.stdout.join("\n")
                ));
            }
        }
        Ok(())
    };
    let result = sent();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait for program") {
            break status.code();
        }
        if started.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    printed.until(Duration::from_secs(5), |_| false);
    let client_said = client.stop();
    result?;
    let mut stderr = printed.stderr;
    let device_line = stderr
        .iter()
        .any(|line| line.starts_with("midnight: gpu: "));
    let wayland = stderr
        .iter()
        .any(|line| line.starts_with("midnight: window: ") && line.contains(", wayland, "));
    stderr.retain(|line| {
        !line.starts_with("midnight: window: ") && !line.starts_with("midnight: gpu: ")
    });
    let total: usize = groups.iter().map(|(_, lines)| lines.len()).sum();
    if status != Some(0)
        || !stderr.is_empty()
        || !device_line
        || !wayland
        || printed.stdout.len() != total
    {
        return Err(format!(
            "exited with {status:?}, device line {device_line}, on Wayland {wayland}, input client {client_said}\n--- stdout\n{}\n--- stderr\n{}",
            printed.stdout.join("\n"),
            stderr.join("\n")
        ));
    }
    Ok(())
}

/// `tests/run/input_events.12am` with a window, undriven, at a scale of
/// 1.5, with the keyboard and the pointer of `tests/window/input.c` and the
/// compositor's cursor and workspaces sending the input of its `.drive`
/// file one group at a time: it must print what the headless run prints,
/// 20 times in each build mode.
#[test]
fn window_input() {
    let Some(device) = window_device() else {
        return;
    };
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let source = Path::new("tests/run/input_events.12am");
    let dir = scratch("window-input");
    sway(&["output", "HEADLESS-1", "scale", "1.5"]);
    let mut failures = Vec::new();
    const RUNS: usize = 20;
    for mode in MODES {
        let exe = dir.join(format!("input-{mode:?}"));
        build(source, &exe, mode).unwrap_or_else(|message| panic!("{message}"));
        let groups = tick_groups(&exe, source);
        for run in 0..RUNS {
            if let Err(message) = input_from_compositor(&exe, &groups, device) {
                failures.push(format!(
                    "{} ({mode:?}), run {run}: {message}",
                    source.display()
                ));
            }
        }
    }
    sway(&["output", "HEADLESS-1", "scale", "1"]);
    let _ = std::fs::remove_dir_all(&dir);
    report(
        "runs with input from a compositor",
        RUNS * MODES.len(),
        failures,
    );
}

/// Encodes one PNG chunk with its length, type, body and CRC-32.
fn png_chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut typed = Vec::with_capacity(4 + body.len());
    typed.extend_from_slice(kind);
    typed.extend_from_slice(body);
    let mut out = Vec::with_capacity(12 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&typed);
    out.extend_from_slice(&crc32(&typed).to_be_bytes());
    out
}

/// Wraps `raw` in a valid zlib stream using uncompressed deflate stored blocks.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + raw.len() / 65535 * 5 + 16);
    out.extend_from_slice(&[0x78, 0x01]);
    if raw.is_empty() {
        out.extend_from_slice(&[0x01, 0, 0, 0xff, 0xff]);
    } else {
        let chunks: Vec<&[u8]> = raw.chunks(65535).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            let final_flag = if i + 1 == chunks.len() { 0x01 } else { 0x00 };
            let len = chunk.len() as u16;
            out.push(final_flag);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

/// Writes an 8-bit RGBA PNG file with unfiltered rows.
fn write_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    assert_eq!(rgba.len(), width as usize * height as usize * 4);
    let row_bytes = width as usize * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * row_bytes..(y + 1) * row_bytes]);
    }
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    png.extend_from_slice(&png_chunk(b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(b"IEND", &[]));
    std::fs::write(path, png).expect("write RGBA PNG");
}

/// Writes a 1-bit indexed PNG of `width` (a multiple of 8) by `height` with a
/// two-color palette; every pixel uses index 0 except, when `last_pixel_index1`
/// is true, the bottom-right texel `(width - 1, height - 1)` which uses index 1.
fn write_palette1_png(
    path: &Path,
    width: u32,
    height: u32,
    palette: [[u8; 3]; 2],
    last_pixel_index1: bool,
) {
    assert_eq!(width % 8, 0);
    let row_stride = 1 + (width / 8) as usize;
    let mut raw = vec![0u8; row_stride * height as usize];
    if last_pixel_index1 && width > 0 && height > 0 {
        let last = raw.len() - 1;
        raw[last] = 0x01;
    }
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[1, 3, 0, 0, 0]);
    let plte = [
        palette[0][0],
        palette[0][1],
        palette[0][2],
        palette[1][0],
        palette[1][1],
        palette[1][2],
    ];
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    png.extend_from_slice(&png_chunk(b"PLTE", &plte));
    png.extend_from_slice(&png_chunk(b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(b"IEND", &[]));
    std::fs::write(path, png).expect("write 1-bit palette PNG");
}

/// `tests/png/` holds PngSuite (2017jul19), its license, and `expected.txt`:
/// `midnight assets --format json` gives the recorded size and CRC-32 for each
/// of the 162 valid PNGs, and `midnight check` gives the recorded diagnostic
/// message for each of the 14 corrupt PNGs.
#[test]
fn png_suite_is_read() {
    assert!(
        Path::new("tests/png/PngSuite.LICENSE").is_file(),
        "tests/png/PngSuite.LICENSE is missing"
    );
    let expected =
        std::fs::read_to_string("tests/png/expected.txt").expect("read tests/png/expected.txt");
    let header: String = expected
        .lines()
        .take_while(|line| line.starts_with("# "))
        .collect::<Vec<_>>()
        .join("\n");
    for needed in [
        "PngSuite (2017jul19)",
        "ImageMagick 7.1.2-32",
        "-depth 8 rgba:",
    ] {
        assert!(
            header.contains(needed),
            "tests/png/expected.txt header does not name {needed}"
        );
    }

    let mut valid: Vec<(String, u32, u32, String)> = Vec::new();
    let mut corrupt: Vec<(String, String)> = Vec::new();
    let mut listed: BTreeSet<String> = BTreeSet::new();
    for line in expected.lines() {
        if line.is_empty() || line.starts_with("# ") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("ok ") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            assert_eq!(parts.len(), 4, "bad `ok` line in expected.txt: {line}");
            let name = parts[0].to_string();
            let width: u32 = parts[1].parse().expect("width");
            let height: u32 = parts[2].parse().expect("height");
            let crc = parts[3].to_string();
            assert!(listed.insert(name.clone()), "duplicate entry `{name}`");
            valid.push((name, width, height, crc));
        } else if let Some(rest) = line.strip_prefix("err ") {
            let (name, msg) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("bad `err` line in expected.txt: {line}"));
            assert!(listed.insert(name.to_string()), "duplicate entry `{name}`");
            corrupt.push((name.to_string(), msg.to_string()));
        } else {
            panic!("unexpected line in tests/png/expected.txt: {line}");
        }
    }
    assert_eq!(valid.len(), 162, "expected 162 valid PNGs");
    assert_eq!(corrupt.len(), 14, "expected 14 corrupt PNGs");

    let on_disk: BTreeSet<String> = std::fs::read_dir("tests/png")
        .expect("read tests/png")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension().and_then(OsStr::to_str) == Some("png"))
                .then(|| path.file_name().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    assert_eq!(on_disk.len(), 176, "expected 176 PNGs in tests/png");
    assert_eq!(
        listed, on_disk,
        "expected.txt does not match tests/png/*.png"
    );

    let dir = scratch("png-suite");
    for name in &on_disk {
        std::fs::copy(Path::new("tests/png").join(name), dir.join(name))
            .expect("copy PngSuite PNG");
    }

    let mut source = String::new();
    for (i, (name, _, _, _)) in valid.iter().enumerate() {
        source.push_str(&format!("P{:03} = Image(\"{name}\")\n", i + 1));
    }
    std::fs::write(dir.join("all.12am"), source).expect("write all.12am");

    let output = midnight()
        .args(["assets", "--format", "json", "all.12am"])
        .current_dir(&dir)
        .output()
        .expect("run midnight assets");
    assert_eq!(
        output.status.code(),
        Some(0),
        "midnight assets failed:\n{}",
        text(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "unexpected stderr:\n{}",
        text(&output.stderr)
    );
    let lines = json_lines::parse_form(&text(&output.stdout)).expect("parse assets JSON");
    let mut got: HashMap<String, (u32, u32, String)> = HashMap::new();
    let mut summary_count = None;
    for line in &lines {
        match line.kind() {
            "asset" => {
                let path = line.str("path").unwrap().to_string();
                let w = line.int("width").unwrap() as u32;
                let h = line.int("height").unwrap() as u32;
                let crc = line.str("crc").unwrap().to_string();
                got.insert(path, (w, h, crc));
            }
            "assets" => summary_count = Some(line.int("count").unwrap()),
            other => panic!("unexpected JSON kind `{other}`"),
        }
    }
    assert_eq!(summary_count, Some(162));
    assert_eq!(got.len(), 162);
    for (name, width, height, crc) in &valid {
        let actual = got
            .get(name)
            .unwrap_or_else(|| panic!("missing `{name}` in assets output"));
        assert_eq!(
            actual,
            &(*width, *height, crc.clone()),
            "{name}: size or CRC differs"
        );
    }

    for (name, expected_msg) in &corrupt {
        std::fs::write(dir.join("bad.12am"), format!("X = Image(\"{name}\")\n"))
            .expect("write bad.12am");
        let output = midnight()
            .args(["check", "--format", "json", "bad.12am"])
            .current_dir(&dir)
            .output()
            .expect("run midnight check");
        assert_eq!(
            output.status.code(),
            Some(1),
            "{name}: expected exit 1, got {:?}",
            output.status
        );
        let lines = json_lines::parse_form(&text(&output.stderr))
            .unwrap_or_else(|e| panic!("{name}: bad JSON: {e}"));
        let errors: Vec<_> = lines.iter().filter(|l| l.kind() == "error").collect();
        assert_eq!(errors.len(), 1, "{name}: expected 1 error, got {errors:?}");
        assert_eq!(
            errors[0].str("message"),
            Ok(expected_msg.as_str()),
            "{name}: diagnostic message differs"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// `tests/assets/NAME.12am`: `midnight assets` prints `NAME.assets` and
/// `midnight assets --format json` round-trips back to the same text.
#[test]
fn assets_match_expected() {
    let sources = programs("tests/assets");
    let failures = for_each_parallel(&sources, |source| {
        let label = |message: String| format!("{}: {message}", source.display());
        let output = output_of(midnight().arg("assets").arg(source)).expect("run midnight assets");
        if output.status.code() != Some(0) || !output.stderr.is_empty() {
            return Err(label(format!(
                "`midnight assets` exited with {:?}, expected 0 and no diagnostics\n{}",
                output.status,
                text(&output.stderr)
            )));
        }
        let actual = text(&output.stdout);
        expect(&source.with_extension("assets"), &actual, "assets").map_err(&label)?;

        let (stdout, stderr) =
            midnight_json(&[OsStr::new("assets"), source.as_os_str()], 0).map_err(&label)?;
        if !stderr.is_empty() {
            return Err(label(format!("wrote to standard error\n{stderr}")));
        }
        let lines = json_lines::parse_form(&stdout).map_err(&label)?;
        let from_json = json_lines::assets_text(&lines).map_err(&label)?;
        if from_json != actual {
            return Err(label(format!(
                "the JSON says\n{from_json}but the text says\n{actual}"
            )));
        }
        Ok(())
    });
    report("assets", sources.len(), failures);
}

/// `midnight assets --write` writes declared texels at scale 1 and scale 3,
/// gives identical bytes twice, and reports case collisions, scale overflow
/// and invalid `--scale` usage.
#[test]
fn assets_writes_its_images() {
    let dir = scratch("assets-write");
    let pic_rgba: [u8; 16] = [
        255, 0, 0, 255, 0, 255, 0, 255, // row 0
        0, 0, 255, 128, 0, 0, 0, 0, // row 1
    ];
    let sheet_rgba: [u8; 32] = [
        10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255, // row 0
        130, 140, 150, 255, 160, 170, 180, 255, 190, 200, 210, 255, 220, 230, 240,
        255, // row 1
    ];
    let written_rgba: [u8; 16] = [
        255, 128, 0, 255, 0, 0, 0, 0, // row 0
        0, 0, 0, 0, 10, 20, 30, 200, // row 1
    ];
    write_rgba_png(&dir.join("pic.png"), 2, 2, &pic_rgba);
    write_rgba_png(&dir.join("sheet.png"), 4, 2, &sheet_rgba);

    let prog = dir.join("prog.12am");
    std::fs::write(
        &prog,
        "\
PIC = Image(\"pic.png\")
SHEET = Sheet(\"sheet.png\", 2, 2)
ART = Image(2, 2, [Color(255, 128, 0), Color(10, 20, 30, 200)], [\"0.\", \".1\"])
",
    )
    .unwrap();

    let out1 = dir.join("out1");
    let run = midnight()
        .arg("assets")
        .arg(&prog)
        .arg("--write")
        .arg(&out1)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(run.stderr.is_empty());

    let expected_assets: [(&str, u32, u32, &[u8]); 3] = [
        ("PIC", 2, 2, &pic_rgba),
        ("SHEET", 4, 2, &sheet_rgba),
        ("ART", 2, 2, &written_rgba),
    ];
    let mut first_bytes: Vec<(&str, Vec<u8>)> = Vec::new();
    for (name, w, h, rgba) in expected_assets {
        let bytes = std::fs::read(out1.join(format!("{name}.png"))).expect("read written PNG");
        let (pw, ph, pixels) = png_pixels(&bytes).expect("decode written PNG");
        assert_eq!((pw, ph), (w, h), "{name} size");
        assert_eq!(pixels.as_slice(), rgba, "{name} texels");
        first_bytes.push((name, bytes));
    }

    // Running `--write` a second time produces byte-identical files.
    let out1_again = dir.join("out1-again");
    let run2 = midnight()
        .arg("assets")
        .arg(&prog)
        .arg("--write")
        .arg(&out1_again)
        .output()
        .unwrap();
    assert_eq!(run2.status.code(), Some(0), "{}", text(&run2.stderr));
    for (name, bytes) in &first_bytes {
        let second = std::fs::read(out1_again.join(format!("{name}.png"))).unwrap();
        assert_eq!(bytes, &second, "{name}: `--write` is not reproducible");
    }

    // `--scale 3` makes every texel 3x3 pixels.
    let out3 = dir.join("out3");
    let run3 = midnight()
        .arg("assets")
        .arg(&prog)
        .arg("--write")
        .arg(&out3)
        .args(["--scale", "3"])
        .output()
        .unwrap();
    assert_eq!(run3.status.code(), Some(0), "{}", text(&run3.stderr));
    assert!(run3.stderr.is_empty());
    for (name, w, h, rgba) in expected_assets {
        let bytes = std::fs::read(out3.join(format!("{name}.png"))).unwrap();
        let (pw, ph, pixels) = png_pixels(&bytes).unwrap();
        assert_eq!((pw, ph), (w * 3, h * 3), "{name} scaled size");
        for ty in 0..h {
            for tx in 0..w {
                let src = &rgba[(ty * w + tx) as usize * 4..][..4];
                for dy in 0..3 {
                    for dx in 0..3 {
                        let px = tx * 3 + dx;
                        let py = ty * 3 + dy;
                        let dst = &pixels[(py * pw + px) as usize * 4..][..4];
                        assert_eq!(dst, src, "{name} scaled pixel ({px}, {py})");
                    }
                }
            }
        }
    }

    // ASCII-case collision refuses to write and creates no directory.
    let case_prog = dir.join("case.12am");
    std::fs::write(
        &case_prog,
        "\
HERO = Image(1, 1, [Color(255, 0, 0)], [\"0\"])
Hero = Image(1, 1, [Color(0, 255, 0)], [\"0\"])
",
    )
    .unwrap();
    let out_case = dir.join("out-case");
    let run_case = midnight()
        .arg("assets")
        .arg(&case_prog)
        .arg("--write")
        .arg(&out_case)
        .output()
        .unwrap();
    assert_eq!(run_case.status.code(), Some(1));
    let case_err = text(&run_case.stderr);
    assert!(
        case_err.contains("`HERO`") && case_err.contains("`Hero`"),
        "expected case-collision names in stderr: {case_err}"
    );
    assert!(!out_case.exists(), "should not create output dir on error");

    // `--scale` overflow names the image and the largest scale that fits.
    write_rgba_png(&dir.join("wide.png"), 200, 10, &vec![255u8; 200 * 10 * 4]);
    let wide_prog = dir.join("wide.12am");
    std::fs::write(&wide_prog, "WIDE = Image(\"wide.png\")\n").unwrap();
    let out_over = dir.join("out-over");
    let run_over = midnight()
        .arg("assets")
        .arg(&wide_prog)
        .arg("--write")
        .arg(&out_over)
        .args(["--scale", "50"])
        .output()
        .unwrap();
    assert_eq!(run_over.status.code(), Some(1));
    let over_err = text(&run_over.stderr);
    assert!(
        over_err.contains("`WIDE`") && over_err.contains("40"),
        "expected image name and largest scale 40 in stderr: {over_err}"
    );
    assert!(
        !out_over.exists(),
        "should not create output dir on overflow"
    );

    // `--scale` without `--write`, and invalid `--scale` values are usage errors.
    for args in [
        vec![
            "assets".into(),
            prog.as_os_str().to_owned(),
            "--scale".into(),
            "2".into(),
        ],
        vec![
            "assets".into(),
            prog.as_os_str().to_owned(),
            "--write".into(),
            dir.join("bad0").into_os_string(),
            "--scale".into(),
            "0".into(),
        ],
        vec![
            "assets".into(),
            prog.as_os_str().to_owned(),
            "--write".into(),
            dir.join("bad65").into_os_string(),
            "--scale".into(),
            "65".into(),
        ],
        vec![
            "assets".into(),
            prog.as_os_str().to_owned(),
            "--write".into(),
            dir.join("badabc").into_os_string(),
            "--scale".into(),
            "abc".into(),
        ],
        vec![
            "assets".into(),
            prog.as_os_str().to_owned(),
            "--write".into(),
            dir.join("badnone").into_os_string(),
            "--scale".into(),
        ],
    ] {
        let out = midnight().args(&args).output().unwrap();
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {err}");
        assert!(
            err.starts_with("midnight: ") && err.contains("Usage:"),
            "{args:?}: {err}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// The bytes of `midnight_images.bin` the driver writes equal the concatenated
/// RGBA texels `midnight assets --write` reports in declaration order; a
/// program with `Draw.image` and 0 declarations writes 4 zero bytes; a program
/// with no `Draw.image` writes no `midnight_images.bin`.
#[test]
fn images_are_the_files() {
    let dir = scratch("images-files");
    std::fs::copy("tests/png/s02n3p01.png", dir.join("pic.png")).expect("copy s02n3p01.png");
    let sheet_rgba: Vec<u8> = (0..32u8).map(|i| i.wrapping_mul(7)).collect();
    write_rgba_png(&dir.join("sheet.png"), 4, 2, &sheet_rgba);

    let keep_build_dir = |source: &Path, out: &Path| -> PathBuf {
        let output = midnight()
            .arg("build")
            .arg(source)
            .args(["--format", "json", "-o"])
            .arg(out)
            .env("MIDNIGHT_CC", "false")
            .env("MIDNIGHT_GPU_FLAGS", "-lm")
            .env("MIDNIGHT_WINDOW_FLAGS", "-lm")
            .output()
            .unwrap();
        let lines = json_lines::parse_form(&text(&output.stderr)).unwrap();
        let kept = lines
            .iter()
            .find(|line| line.kind() == "c_compiler")
            .and_then(|line| line.str("kept").ok())
            .unwrap_or_else(|| panic!("no kept build: {}", text(&output.stderr)))
            .to_string();
        Path::new(&kept).parent().unwrap().to_path_buf()
    };

    // 1. Declared image, sheet, and written picture with `Draw.image`.
    let with_images = dir.join("with_images.12am");
    std::fs::write(
        &with_images,
        "\
PIC = Image(\"pic.png\")
SHEET = Sheet(\"sheet.png\", 2, 2)
ART = Image(2, 1, [Color(12, 34, 56, 78)], [\"0.\"])
render system show
  Draw.image(0, 0, PIC, 1, Color(255, 255, 255))
  Draw.image(4, 0, SHEET[1], 1, Color(255, 255, 255))
  Draw.image(8, 0, ART, 1, Color(255, 255, 255))
end
Window.open(\"img\", 32, 32)
World.tick
",
    )
    .unwrap();
    let written_dir = dir.join("written");
    let assets_out = midnight()
        .arg("assets")
        .arg(&with_images)
        .args(["--format", "json", "--write"])
        .arg(&written_dir)
        .output()
        .unwrap();
    assert_eq!(
        assets_out.status.code(),
        Some(0),
        "{}",
        text(&assets_out.stderr)
    );
    let asset_lines = json_lines::parse_form(&text(&assets_out.stdout)).unwrap();
    let mut expected_bytes = Vec::new();
    for line in &asset_lines {
        if line.kind() == "asset" {
            let name = line.str("name").unwrap();
            let png = std::fs::read(written_dir.join(format!("{name}.png"))).unwrap();
            let (_, _, rgba) = png_pixels(&png).unwrap();
            expected_bytes.extend_from_slice(&rgba);
        }
    }
    assert!(!expected_bytes.is_empty());

    let build_with = keep_build_dir(&with_images, &dir.join("with_images"));
    let got_bytes =
        std::fs::read(build_with.join("midnight_images.bin")).expect("read midnight_images.bin");
    let _ = std::fs::remove_dir_all(&build_with);
    assert_eq!(got_bytes, expected_bytes);

    // 2. Zero declarations + `Draw.image(..., Image(), ...)` writes 4 zero bytes.
    let empty_img = dir.join("empty_img.12am");
    std::fs::write(
        &empty_img,
        "\
render system show
  Draw.image(0, 0, Image(), 1, Color(255, 255, 255))
end
Window.open(\"empty\", 32, 32)
World.tick
",
    )
    .unwrap();
    let build_empty = keep_build_dir(&empty_img, &dir.join("empty_img"));
    let empty_bytes = std::fs::read(build_empty.join("midnight_images.bin"))
        .expect("read midnight_images.bin for 0 declarations");
    let _ = std::fs::remove_dir_all(&build_empty);
    assert_eq!(empty_bytes, vec![0u8; 4]);

    // 3. No `Draw.image` writes no `midnight_images.bin`.
    let no_draw = dir.join("no_draw.12am");
    std::fs::write(
        &no_draw,
        "\
PIC = Image(\"pic.png\")
render system show
  Draw.rect(0, 0, PIC.width, PIC.height, Color(255, 255, 255))
end
Window.open(\"nodraw\", 32, 32)
World.tick
",
    )
    .unwrap();
    let build_nodraw = keep_build_dir(&no_draw, &dir.join("no_draw"));
    let exists = build_nodraw.join("midnight_images.bin").exists();
    let _ = std::fs::remove_dir_all(&build_nodraw);
    assert!(
        !exists,
        "midnight_images.bin should not be written when the program has no Draw.image"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Two 4096x4096 images fill the 33,554,432-texel limit, report the total in
/// `midnight assets`, draw the last texel on the GPU device (when GPU mode is
/// enabled), and fail `midnight check` when one 1x1 image more is added.
#[test]
fn the_limit_of_texels() {
    let dir = scratch("texel-limit");
    let palette = [[10u8, 20, 30], [200, 100, 50]];
    write_palette1_png(&dir.join("a.png"), 4096, 4096, palette, false);
    write_palette1_png(&dir.join("b.png"), 4096, 4096, palette, true);

    let limit_prog = dir.join("limit.12am");
    std::fs::write(
        &limit_prog,
        "\
A = Image(\"a.png\")
B = Image(\"b.png\")

render system show
  Draw.image(-4095, -4095, B, 1, Color(255, 255, 255))
end

Window.background = Color(0, 0, 0)
Window.open(\"Limit\", 4, 4)
World.tick
",
    )
    .unwrap();

    let assets = midnight()
        .arg("assets")
        .arg(&limit_prog)
        .output()
        .expect("run midnight assets");
    assert_eq!(assets.status.code(), Some(0), "{}", text(&assets.stderr));
    let stdout = text(&assets.stdout);
    assert!(
        stdout.ends_with("2 declarations, 33554432 texels of 33554432\n"),
        "unexpected assets output:\n{stdout}"
    );

    let over_prog = dir.join("over.12am");
    std::fs::write(
        &over_prog,
        "\
A = Image(\"a.png\")
B = Image(\"b.png\")
C = Image(1, 1, [Color(255, 255, 255)], [\"0\"])
",
    )
    .unwrap();
    let over = midnight()
        .arg("check")
        .arg(&over_prog)
        .args(["--format", "json"])
        .output()
        .expect("run midnight check");
    assert_eq!(over.status.code(), Some(1), "{}", text(&over.stderr));
    let lines = json_lines::parse_form(&text(&over.stderr)).unwrap();
    let err = lines
        .iter()
        .find(|line| line.kind() == "error")
        .expect("error line");
    assert_eq!(
        err.str("message"),
        Ok("the program's images hold 33554433 texels")
    );
    assert_eq!(err.str("label"), Ok("a program has at most 33554432"));

    if let Some(device) = Device::from_env() {
        let drive = dir.join("limit.drive");
        std::fs::write(&drive, "tick\ncapture last.png\n").unwrap();
        let exe = dir.join("limit");
        build(&limit_prog, &exe, Mode::Release).expect("build 33,554,432-texel program");
        let captures = dir.join("captures");
        std::fs::create_dir_all(&captures).unwrap();
        let mut command = Command::new(&exe);
        command
            .env("MIDNIGHT_WINDOW", "headless")
            .env("MIDNIGHT_DRIVE", &drive)
            .current_dir(&captures);
        no_display(&mut command);
        on_device(&mut command, device);
        let mut run = run_within(&mut command, Duration::from_secs(60));
        let said = device_said(&mut run, device).expect("device info");
        assert_eq!(
            run.status,
            Some(0),
            "exited with {:?}\n--- answers\n{}--- stderr\n{}",
            run.status,
            run.drive,
            run.stderr
        );
        assert!(run.stderr.is_empty(), "stderr: {}", run.stderr);
        let bytes = std::fs::read(captures.join("last.png")).expect("read last.png");
        let (w, h, pixels) = png_pixels(&bytes).expect("decode last.png");
        assert_eq!((w, h), (4, 4));
        assert_eq!(&pixels[0..4], &[200, 100, 50, 255], "last texel at (0, 0)");
        assert_eq!(&pixels[4..8], &[0, 0, 0, 255], "background at (1, 0)");
        note(&format!("the_limit_of_texels: on {said}"));
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// A program declaring 65,536 images fails `midnight check` with the
/// declaration limit diagnostic.
#[test]
fn the_limit_of_image_declarations() {
    let dir = scratch("image-decl-limit");
    let prog = dir.join("many.12am");
    let mut source = String::with_capacity(65_536 * 32);
    source.push_str("PAL = [Color(255, 0, 0)]\n");
    for i in 0..65_536u32 {
        source.push_str(&format!("I{i} = Image(1, 1, PAL, [\"0\"])\n"));
    }
    std::fs::write(&prog, source).unwrap();

    let output = midnight()
        .arg("check")
        .arg(&prog)
        .args(["--format", "json"])
        .output()
        .expect("run midnight check");
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    let lines = json_lines::parse_form(&text(&output.stderr)).unwrap();
    let err = lines
        .iter()
        .find(|line| line.kind() == "error")
        .expect("error line");
    assert_eq!(
        err.str("message"),
        Ok("a program has at most 65535 images and sheets")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A missing image file produces the exact same diagnostic on every compiler
/// command that checks a program.
#[test]
fn missing_image_same_error_on_every_command() {
    let dir = scratch("missing-image");
    let prog = dir.join("prog.12am");
    std::fs::write(&prog, "A = Image(\"missing.png\")\n").unwrap();
    let out_bin = dir.join("prog");
    let xdg = dir.join("xdg");
    std::fs::create_dir_all(&xdg).unwrap();

    let cases: Vec<(&str, Vec<OsString>)> = vec![
        ("check", vec!["check".into(), prog.as_os_str().to_owned()]),
        ("plan", vec!["plan".into(), prog.as_os_str().to_owned()]),
        ("loops", vec!["loops".into(), prog.as_os_str().to_owned()]),
        ("emit-c", vec!["emit-c".into(), prog.as_os_str().to_owned()]),
        (
            "emit-wgsl",
            vec!["emit-wgsl".into(), prog.as_os_str().to_owned()],
        ),
        ("assets", vec!["assets".into(), prog.as_os_str().to_owned()]),
        (
            "build",
            vec![
                "build".into(),
                prog.as_os_str().to_owned(),
                "-o".into(),
                out_bin.as_os_str().to_owned(),
            ],
        ),
        (
            "session start",
            vec![
                "session".into(),
                "start".into(),
                prog.as_os_str().to_owned(),
            ],
        ),
    ];

    let mut expected_err: Option<String> = None;
    for (name, args) in cases {
        let mut command = midnight();
        command.args(&args);
        no_display(&mut command);
        command.env("XDG_RUNTIME_DIR", &xdg);
        let output = command.output().expect("run midnight");
        let stdout = text(&output.stdout);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{name}: {stderr}");
        assert!(stdout.is_empty(), "{name} wrote to stdout: {stdout}");
        assert!(
            stderr.contains("can't find") && stderr.contains("missing.png"),
            "{name}: unexpected stderr:\n{stderr}"
        );
        match &expected_err {
            None => expected_err = Some(stderr),
            Some(first) => assert_eq!(&stderr, first, "`{name}` diagnostic differed from `check`"),
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Symbolic links in image and `require` paths: links escaping the program's
/// directory are refused, links staying inside are accepted, a root file named
/// through a linked directory is accepted, and `check` gives the same
/// diagnostics from the repository's root and from the program's directory.
#[test]
fn image_path_symlinks_and_cwd() {
    use std::os::unix::fs::symlink;

    let dir = scratch("image-symlinks");
    let prog_dir = dir.join("prog");
    let sub = prog_dir.join("sub");
    std::fs::create_dir_all(&sub).unwrap();

    let outside_png = dir.join("outside.png");
    std::fs::copy("tests/png/s01n3p01.png", &outside_png).unwrap();
    let outside_mod = dir.join("outside_mod.12am");
    std::fs::write(&outside_mod, "OUTSIDE = 1\n").unwrap();

    let inside_png = sub.join("inside.png");
    std::fs::copy("tests/png/s01n3p01.png", &inside_png).unwrap();

    symlink("../outside.png", prog_dir.join("escape.png")).unwrap();
    symlink("../outside_mod.12am", prog_dir.join("escape_mod.12am")).unwrap();
    symlink("sub/inside.png", prog_dir.join("local.png")).unwrap();
    let linked_dir = dir.join("linked_prog");
    symlink(&prog_dir, &linked_dir).unwrap();

    let escape_img = prog_dir.join("escape.12am");
    std::fs::write(&escape_img, "A = Image(\"escape.png\")\n").unwrap();
    let escape_req = prog_dir.join("escape_req.12am");
    std::fs::write(&escape_req, "require \"escape_mod\"\n").unwrap();
    let local_img = prog_dir.join("local.12am");
    std::fs::write(&local_img, "A = Image(\"local.png\")\n").unwrap();
    let missing_img = prog_dir.join("missing.12am");
    std::fs::write(&missing_img, "A = Image(\"no_such.png\")\n").unwrap();

    // Symlink escaping program dir is refused for both Image and require.
    for path in [&escape_img, &escape_req] {
        let out = midnight()
            .arg("check")
            .arg(path)
            .args(["--format", "json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{}", path.display());
        let lines = json_lines::parse_form(&text(&out.stderr)).unwrap();
        let err = lines.iter().find(|l| l.kind() == "error").unwrap();
        assert!(
            err.str("message")
                .unwrap()
                .ends_with("is outside the program's directory"),
            "{}: {}",
            path.display(),
            err.text()
        );
        assert!(
            err.str("label")
                .unwrap()
                .starts_with("a symbolic link on the way leads out of "),
            "{}: {}",
            path.display(),
            err.text()
        );
    }

    // Symlink staying inside program dir is accepted.
    let out = midnight().arg("check").arg(&local_img).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));

    // Root file named through a symlinked directory: inside link accepted, outside still refused.
    let out = midnight()
        .arg("check")
        .arg(linked_dir.join("local.12am"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));

    let out = midnight()
        .arg("check")
        .arg(linked_dir.join("escape.12am"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("is outside the program's directory"),
        "{}",
        text(&out.stderr)
    );

    // `check` from the repository root and from the program's directory gives
    // the same diagnostics.
    for file in [&escape_img, &missing_img] {
        let from_repo = midnight().arg("check").arg(file).output().unwrap();
        let from_prog_abs = midnight()
            .arg("check")
            .arg(file)
            .current_dir(&prog_dir)
            .output()
            .unwrap();
        assert_eq!(from_repo.status, from_prog_abs.status);
        assert_eq!(
            text(&from_repo.stderr),
            text(&from_prog_abs.stderr),
            "{}: stderr differed across working directories",
            file.display()
        );

        let name = file.file_name().unwrap();
        let rel_from_parent = midnight()
            .args(["check", "--format", "json"])
            .arg(Path::new("prog").join(name))
            .current_dir(&dir)
            .output()
            .unwrap();
        let rel_from_prog = midnight()
            .args(["check", "--format", "json"])
            .arg(name)
            .current_dir(&prog_dir)
            .output()
            .unwrap();
        assert_eq!(rel_from_parent.status, rel_from_prog.status);
        let a = json_lines::parse_form(&text(&rel_from_parent.stderr)).unwrap();
        let b = json_lines::parse_form(&text(&rel_from_prog.stderr)).unwrap();
        let ea = a.iter().find(|l| l.kind() == "error").unwrap();
        let eb = b.iter().find(|l| l.kind() == "error").unwrap();
        assert_eq!(ea.get("start"), eb.get("start"));
        assert_eq!(ea.get("end"), eb.get("end"));
        if file == &missing_img {
            assert_eq!(ea.str("label"), eb.str("label"));
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// A program that declares images and sheets without opening a window or
/// drawing builds cleanly without `MIDNIGHT_WINDOW_FLAGS` or
/// `MIDNIGHT_GPU_FLAGS` and reads no `MIDNIGHT_WINDOW` variable.
#[test]
fn image_no_window_built_without_window_flags() {
    let dir = scratch("image-no-window");
    std::fs::copy("tests/png/s02n3p01.png", dir.join("pic.png")).unwrap();
    write_rgba_png(&dir.join("sheet.png"), 4, 2, &[255u8; 4 * 2 * 4]);
    let prog = dir.join("prog.12am");
    std::fs::write(
        &prog,
        "\
PIC = Image(\"pic.png\")
SHEET = Sheet(\"sheet.png\", 2, 2)
DOT = Image(1, 1, [Color(255, 0, 0)], [\"0\"])
puts \"#{PIC.width}x#{PIC.height} #{SHEET.frames} #{DOT}\"
",
    )
    .unwrap();

    for mode in MODES {
        let exe = exe_path(&dir, &prog, mode);
        let mut build_cmd = midnight();
        build_cmd
            .arg("build")
            .arg(&prog)
            .arg("-o")
            .arg(&exe)
            .env("MIDNIGHT_CFLAGS", STRICT_CFLAGS)
            .env_remove("MIDNIGHT_WINDOW_FLAGS")
            .env_remove("MIDNIGHT_GPU_FLAGS");
        if mode == Mode::Debug {
            build_cmd.arg("--debug");
        }
        let built = build_cmd.output().expect("run midnight build");
        assert_eq!(
            built.status.code(),
            Some(0),
            "{mode:?}: build failed:\n{}",
            text(&built.stderr)
        );
        assert!(
            built.stderr.is_empty(),
            "{mode:?}: unexpected build stderr:\n{}",
            text(&built.stderr)
        );

        let mut run_cmd = Command::new(&exe);
        run_cmd.env("MIDNIGHT_WINDOW", "nonsense");
        no_display(&mut run_cmd);
        let run = run_within(&mut run_cmd, RUN_LIMIT);
        assert_eq!(run.status, Some(0), "{mode:?}: stderr={}", run.stderr);
        assert!(
            run.stderr.is_empty(),
            "{mode:?}: program read MIDNIGHT_WINDOW or wrote stderr:\n{}",
            run.stderr
        );
        assert_eq!(run.stdout, "2x2 2 DOT\n", "{mode:?}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Post-mid-tick-`exit` `render` is rejected in file and session modes, and a
/// `gpu render system` runtime error during lazy `draws` or explicit `render`
/// stops cleanly with status 1 in session mode.
#[test]
fn render_post_exit_and_gpu_error_in_session() {
    let dir = scratch("render-exit-gpu-err");
    let builds = Builds::enter();

    // 1. Mid-tick `exit` rejects post-exit `render` in file and session modes.
    let exit_src = Path::new("tests/run/render_exit_unrendered.12am");
    let exit_exe = builds
        .exe(exit_src, Mode::Debug)
        .expect("build render_exit_unrendered");

    let drive_file = dir.join("post_exit.drive");
    std::fs::write(&drive_file, "tick\ntick\nrender 0.5\n").unwrap();
    let mut file_cmd = Command::new(&exit_exe);
    file_cmd
        .env("MIDNIGHT_GPU", "off")
        .env("MIDNIGHT_WINDOW", "headless")
        .env("MIDNIGHT_DRIVE", &drive_file);
    no_display(&mut file_cmd);
    let file_run = run_within(&mut file_cmd, RUN_LIMIT);
    assert_eq!(file_run.status, Some(1), "raw={}", file_run.raw);
    assert!(
        file_run
            .raw
            .contains("can't `render`: the program exited during a tick"),
        "file raw={}",
        file_run.raw
    );

    let session_in = dir.join("post_exit.session");
    std::fs::write(&session_in, "tick\ntick\nrender 0.5\nquit\n").unwrap();
    let sess_run = run_with_input(&mut in_session(&exit_exe), RUN_LIMIT, Some(&session_in));
    assert_eq!(sess_run.status, Some(0), "raw={}", sess_run.raw);
    assert!(
        sess_run
            .raw
            .contains("refused: can't `render`: the program exited during a tick"),
        "session raw={}",
        sess_run.raw
    );

    // 2. GPU render system runtime error stops cleanly with status 1 in session mode
    //    for both lazy `draws` and explicit `render 0.5`.
    let err_src = Path::new("tests/panic/render_gpu_error_draws.12am");
    let err_exe = builds
        .exe(err_src, Mode::Debug)
        .expect("build render_gpu_error_draws");

    for (name, cmds) in [("draws", "tick\ndraws\n"), ("render", "render 0.5\n")] {
        let input = dir.join(format!("gpu_err_{name}.session"));
        std::fs::write(&input, cmds).unwrap();
        let run = run_with_input(&mut in_session(&err_exe), RUN_LIMIT, Some(&input));
        assert_eq!(run.status, Some(1), "{name}: stderr={}", run.stderr);
        assert!(
            run.stderr
                .contains("runtime error: index out of range for WALK"),
            "{name}: stderr={}",
            run.stderr
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// GPU test: a program built with `MIDNIGHT_GPU_FLAGS` set and
/// `MIDNIGHT_WINDOW_FLAGS` unset links zero SDL 3, emits the headless-only
/// `no_flags` warning, captures a PNG matching the reference renderer when run
/// headless, and fails cleanly when run without `MIDNIGHT_WINDOW=headless`.
#[test]
fn window_headless_capture_without_sdl() {
    let Some(device) = Device::from_env() else {
        return;
    };
    let dir = scratch("headless-capture-no-sdl");
    let source = Path::new("tests/run/rotate_all.12am");
    let assets_dir = dir.join("assets");
    std::fs::create_dir_all(&assets_dir).unwrap();
    let assets = load_program_assets(source, &assets_dir).expect("load rotate_all assets");
    let drive_path = dir.join("cap.drive");
    std::fs::write(&drive_path, "tick\ndraws\ncapture out.png\n").unwrap();

    for mode in MODES {
        let exe = exe_path(&dir, source, mode);
        let mut build_cmd = midnight();
        build_cmd
            .arg("build")
            .arg(source)
            .arg("-o")
            .arg(&exe)
            .env("MIDNIGHT_CFLAGS", STRICT_CFLAGS)
            // Empty rather than removed so Nix's `wrapProgram --set-default`
            // does not refill `MIDNIGHT_WINDOW_FLAGS`.
            .env("MIDNIGHT_WINDOW_FLAGS", "");
        if mode == Mode::Debug {
            build_cmd.arg("--debug");
        }
        let built = build_cmd.output().expect("build without window flags");
        let build_err = text(&built.stderr);
        assert!(
            built.status.success(),
            "{mode:?}: build failed:\n{build_err}"
        );
        assert_eq!(
            build_err,
            "midnight: MIDNIGHT_WINDOW_FLAGS is not set; the window will run only headless\n",
            "{mode:?}"
        );

        // 1. Headless capture works and matches the reference renderer.
        let run_dir = dir.join(format!("{mode:?}"));
        std::fs::create_dir_all(&run_dir).unwrap();
        let mut cap_cmd = Command::new(&exe);
        cap_cmd
            .env("MIDNIGHT_WINDOW", "headless")
            .env("MIDNIGHT_DRIVE", &drive_path)
            .current_dir(&run_dir);
        no_display(&mut cap_cmd);
        on_device(&mut cap_cmd, device);
        let cap_run = run_within(&mut cap_cmd, RUN_LIMIT);
        assert_eq!(
            cap_run.status,
            Some(0),
            "{mode:?}: capture failed: stderr={}\ndrive={}",
            cap_run.stderr,
            cap_run.drive
        );
        let frame_lines: Vec<&str> = cap_run
            .drive
            .lines()
            .skip_while(|line| !line.starts_with("draws: "))
            .take_while(|line| !line.starts_with("capture "))
            .collect();
        let frame = render::parse(&frame_lines.join("\n")).expect("parse draws");
        let png_bytes = std::fs::read(run_dir.join("out.png")).expect("read out.png");
        let (width, height, pixels) = png_pixels(&png_bytes).expect("decode out.png");
        let expected = render::render_with_images(&frame, width, height, &assets);
        render::agrees(&expected, &pixels)
            .unwrap_or_else(|msg| panic!("{mode:?}: capture mismatch: {msg}"));

        // 2. Showing a window without `headless` fails cleanly.
        let mut show_cmd = Command::new(&exe);
        show_cmd.env_remove("MIDNIGHT_WINDOW");
        no_display(&mut show_cmd);
        on_device(&mut show_cmd, device);
        let show_run = run_within(&mut show_cmd, RUN_LIMIT);
        assert_eq!(
            show_run.status,
            Some(1),
            "{mode:?}: stderr={}",
            show_run.stderr
        );
        assert!(
            show_run
                .stderr
                .contains("the program was built without the window flags"),
            "{mode:?}: stderr={}",
            show_run.stderr
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Window mode: decoupled `World.run` with `Time.dt = 1.0 / 30` (30 Hz sim)
/// and `Time.alpha` interpolation completes ~30 simulation ticks in ~1 s at
/// 60 Hz, 144 Hz, and on the hidden workspace, and responds promptly to close.
#[test]
fn window_decoupled_run() {
    let Some(device) = window_device() else {
        return;
    };
    let _compositor = COMPOSITOR
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = scratch("window-decoupled-run");

    let prog_src = "\
component Dot
  x: Float
  prev_x: Float
end

system step
  every Dot do |d|
    d.prev_x = d.x
    d.x += 4.0
  end
  World.stop if Time.tick >= 29
end

render system show
  every Dot do |d|
    rx = Math.lerp(d.prev_x, d.x, Time.alpha)
    Draw.circle(rx, 80.0, 8.0, Color(240, 180, 40))
  end
end

Time.dt = 1.0 / 30
spawn Dot(10.0, 10.0)
Window.open(\"TITLE\", 320, 200)
start = clock
World.run
puts \"#{Time.tick} #{clock - start}\"
";

    let cases = [
        ("at 60 Hz", "midnight decoupled", "1280x720@60Hz"),
        ("at 144 Hz", "midnight decoupled", "1280x720@144Hz"),
        ("not shown", "midnight hidden", "1280x720@60Hz"),
    ];
    let mut failures = Vec::new();
    for mode in MODES {
        for (what, title, output) in cases {
            let label = format!("{what} ({mode:?})");
            let source = dir.join(format!("{}.12am", title.replace(' ', "_")));
            std::fs::write(&source, prog_src.replace("TITLE", title)).unwrap();
            let exe = dir.join(format!("{}-{mode:?}", title.replace(' ', "_")));
            if let Err(msg) = build(&source, &exe, mode) {
                failures.push(msg);
                continue;
            }
            sway(&["output", "HEADLESS-1", "mode", output]);
            let mut shown = Shown::start(&exe, &dir, None, device);
            let opened = shown.wait_for(Duration::from_secs(30), |said| {
                said.contains("midnight: window: ")
            });
            let visible = if opened { sway_shows(title) } else { None };
            let mut run = shown.finish(Duration::from_secs(30));
            let said = window_said(&mut run, device);
            let parts: Vec<&str> = run.stdout.split_whitespace().collect();
            let ticks = parts.first().and_then(|s| s.parse::<u64>().ok());
            let seconds = parts.get(1).and_then(|s| s.parse::<f64>().ok());
            let shown_as_asked = visible == Some(title != "midnight hidden");
            if run.status != Some(0)
                || !run.stderr.is_empty()
                || said.is_err()
                || !shown_as_asked
                || ticks != Some(30)
                || !seconds.is_some_and(|s| (0.85..=1.4).contains(&s))
            {
                failures.push(format!(
                    "{label}: status={:?}, said={said:?}, shown={visible:?}, ticks={ticks:?}, secs={seconds:?}\n--- stdout\n{}--- stderr\n{}---",
                    run.status, run.stdout, run.stderr
                ));
            }
        }
    }

    sway(&["output", "HEADLESS-1", "mode", "1280x720@60Hz"]);
    let _ = std::fs::remove_dir_all(&dir);
    report(
        "decoupled World.run runs",
        cases.len() * MODES.len(),
        failures,
    );
}

/// A temporary scratch directory removed automatically on drop.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(name: &str) -> Self {
        Self(scratch(name))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Marks a file read-only (`0o444`) and restores writable mode (`0o644`) on drop.
struct ReadOnlyFile(PathBuf);

impl ReadOnlyFile {
    fn set(path: PathBuf) -> Self {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
        Self(path)
    }
}

impl Drop for ReadOnlyFile {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o644));
    }
}

/// `midnight tidy` fixes every `def_parens`, `call_parens`, and `command_parens`
/// rule, preserves comments, blank lines, indentation, LF/CRLF endings, and UTF-8,
/// passes `midnight check` afterward, and is idempotent.
#[test]
fn tidy_fixes_every_rule_and_is_idempotent() {
    let dir = ScratchDir::new("tidy-every-rule");
    write_rgba_png(&dir.path().join("walk.png"), 4, 2, &[255u8; 4 * 2 * 4]);

    let before = "\
# Preserves comments, blank lines, indentation, and UTF-8: é→😀

component Pos
  x: Int
end

tag Tag

event Ping
end

resource Score
  points: Int = 1
end

struct Vec2
  x: Float
  y: Float

  def length() -> Float
    Math.sqrt(x * x + y * y)
  end

  def -@() -> Vec2
    Vec2(-x, -y)
  end
end

struct Chain
  n: Int

  def b() -> Chain
    Chain(n + 1)
  end

  def c() -> Int
    n
  end
end

HERO = Image(2, 2, [Color(255, 0, 0)], [\"0.\", \".0\"])
WALK = Sheet(\"walk.png\", 2, 2)
COPY = Image(HERO.width(), HERO.height(), [Color(0, 255, 0)], [\"0.\", \".0\"])
FLIP = HERO.flip_x()
FRAME = WALK.first()
FRAMES = WALK.frames()
NONE = Entity.none()

def foo()
  \"é→😀\"
end

def bar () -> Int
  Score.points()
end

def active?() -> Bool
  true
end

def make_one() -> Entity
  return spawn(Pos(1))
end

system step, when: active?()
  emit(Ping)
  every Entity, Pos do |e, p|
    if p.x() > 10
      World.stop()
    end
  end
end

render system show, when: Time.alpha() >= 0.0
  a = Time.alpha()
  Draw.image(a, 0.0, FLIP, 1.0, Color(255, 255, 255))
  Draw.image(2.0, 0.0, FRAME, 1.0, Color(255, 255, 255))
end

# Calls and commands
Window.open(\"Tidy\", 32, 32)
srand()
r = rand()
t = clock()
v = Vec2(3.0, 4.0)
len = v.length()
neg = -v
a = Chain(1)
chained = a.b().c()
n = -5
f = 3.5
s = \"42\"
flag = true
xs = [1, 2, 3]

n_vals = [n.abs(), n.to_f().to_i()]
f_abs = f.abs()
f_ints = [f.to_i(), f.floor(), f.ceil(), f.round()]
f_nan = f.nan?()
s_vals = [s.length(), s.bytesize(), s.to_i()]
s_empty = s.empty?()
s_case = [s.upcase(), s.downcase(), s.to_s()]
s_f = s.to_f()
xs_len = xs.length()
xs_empty = xs.empty?()
xs_first = xs.first()
xs_last = xs.last()
xs_pop = xs.pop()
xs_str = xs.to_s()
b_str = flag.to_s()
n_str = n.to_s()
f_str = f.to_s()
img_w = HERO.width()
img_fx = HERO.flip_x()
walk_n = WALK.frames()
walk_f = WALK.first()

3.times() do |i|
  xs.push(i)
end
xs.each() do |x|
  print(x)
end
xs.each_with_index() do |x, i|
  puts(x + i)
end
xs.clear()

e0 = spawn()
spawn(Pos(1))
spawn((Pos(1)), Tag)
e1 = spawn(Pos(1))
e2 = make_one()
alive = e1.alive?()
e_str = e1.to_s()
puts(e1.alive?())
e0.despawn()
e1.despawn()
e2.despawn()

puts()
puts(bar())
puts(\"#hello\")
puts(\"#{foo()}\")
puts(Time.tick(), World.count(), Window.open?(), Window.focused?(), Window.resizable?(), Mouse.inside?(), Window.width(), Mouse.x(), View.width(), View.height(), View.scale(), View.letterbox(), View.filter())
puts(Camera2D())
View.reset()
puts(r, t, len, neg, chained, n_vals, f_abs, f_ints, f_nan, s_vals, s_empty, s_case, s_f)
puts(xs_len, xs_empty, xs_first, xs_last, xs_pop, xs_str, b_str, n_str, f_str)
puts(img_w, img_fx, walk_n, walk_f, alive, e_str, COPY, FRAMES, NONE)

World.tick()
if false
  World.run()
  exit()
end
";

    let expected = "\
# Preserves comments, blank lines, indentation, and UTF-8: é→😀

component Pos
  x: Int
end

tag Tag

event Ping
end

resource Score
  points: Int = 1
end

struct Vec2
  x: Float
  y: Float

  def length -> Float
    Math.sqrt(x * x + y * y)
  end

  def -@ -> Vec2
    Vec2(-x, -y)
  end
end

struct Chain
  n: Int

  def b -> Chain
    Chain(n + 1)
  end

  def c -> Int
    n
  end
end

HERO = Image(2, 2, [Color(255, 0, 0)], [\"0.\", \".0\"])
WALK = Sheet(\"walk.png\", 2, 2)
COPY = Image(HERO.width, HERO.height, [Color(0, 255, 0)], [\"0.\", \".0\"])
FLIP = HERO.flip_x
FRAME = WALK.first
FRAMES = WALK.frames
NONE = Entity.none

def foo
  \"é→😀\"
end

def bar -> Int
  Score.points
end

def active? -> Bool
  true
end

def make_one -> Entity
  return spawn Pos(1)
end

system step, when: active?
  emit Ping
  every Entity, Pos do |e, p|
    if p.x > 10
      World.stop
    end
  end
end

render system show, when: Time.alpha >= 0.0
  a = Time.alpha
  Draw.image(a, 0.0, FLIP, 1.0, Color(255, 255, 255))
  Draw.image(2.0, 0.0, FRAME, 1.0, Color(255, 255, 255))
end

# Calls and commands
Window.open(\"Tidy\", 32, 32)
srand
r = rand
t = clock
v = Vec2(3.0, 4.0)
len = v.length
neg = -v
a = Chain(1)
chained = a.b.c
n = -5
f = 3.5
s = \"42\"
flag = true
xs = [1, 2, 3]

n_vals = [n.abs, n.to_f.to_i]
f_abs = f.abs
f_ints = [f.to_i, f.floor, f.ceil, f.round]
f_nan = f.nan?
s_vals = [s.length, s.bytesize, s.to_i]
s_empty = s.empty?
s_case = [s.upcase, s.downcase, s.to_s]
s_f = s.to_f
xs_len = xs.length
xs_empty = xs.empty?
xs_first = xs.first
xs_last = xs.last
xs_pop = xs.pop
xs_str = xs.to_s
b_str = flag.to_s
n_str = n.to_s
f_str = f.to_s
img_w = HERO.width
img_fx = HERO.flip_x
walk_n = WALK.frames
walk_f = WALK.first

3.times do |i|
  xs.push(i)
end
xs.each do |x|
  print x
end
xs.each_with_index do |x, i|
  puts x + i
end
xs.clear

e0 = spawn
spawn Pos(1)
spawn (Pos(1)), Tag
e1 = spawn Pos(1)
e2 = make_one
alive = e1.alive?
e_str = e1.to_s
puts e1.alive?
e0.despawn
e1.despawn
e2.despawn

puts
puts bar
puts \"#hello\"
puts \"#{foo}\"
puts Time.tick, World.count, Window.open?, Window.focused?, Window.resizable?, Mouse.inside?, Window.width, Mouse.x, View.width, View.height, View.scale, View.letterbox, View.filter
puts Camera2D()
View.reset
puts r, t, len, neg, chained, n_vals, f_abs, f_ints, f_nan, s_vals, s_empty, s_case, s_f
puts xs_len, xs_empty, xs_first, xs_last, xs_pop, xs_str, b_str, n_str, f_str
puts img_w, img_fx, walk_n, walk_f, alive, e_str, COPY, FRAMES, NONE

World.tick
if false
  World.run
  exit
end
";

    let prog = dir.path().join("all_rules.12am");
    std::fs::write(&prog, before).unwrap();

    // `--check` exits 1 without modifying the file.
    let check_dirty = midnight()
        .args(["tidy", "--check"])
        .arg(&prog)
        .output()
        .unwrap();
    assert_eq!(
        check_dirty.status.code(),
        Some(1),
        "{}",
        text(&check_dirty.stderr)
    );
    assert!(check_dirty.stderr.is_empty());
    assert!(
        text(&check_dirty.stdout).contains("1 file would change,"),
        "{}",
        text(&check_dirty.stdout)
    );
    assert_eq!(std::fs::read_to_string(&prog).unwrap(), before);

    // Default `tidy` exits 0 and writes the exact expected file.
    let tidy_run = midnight().arg("tidy").arg(&prog).output().unwrap();
    assert_eq!(
        tidy_run.status.code(),
        Some(0),
        "{}",
        text(&tidy_run.stderr)
    );
    assert!(tidy_run.stderr.is_empty());
    assert!(
        text(&tidy_run.stdout).contains("tidied 1 file,"),
        "{}",
        text(&tidy_run.stdout)
    );
    assert_eq!(std::fs::read_to_string(&prog).unwrap(), expected);

    // The tidied program compiles cleanly with `midnight check`.
    let checked = midnight().arg("check").arg(&prog).output().unwrap();
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));
    assert!(checked.stderr.is_empty());

    // Idempotent: second `tidy` and `tidy --check` print nothing and exit 0.
    let tidy_again = midnight().arg("tidy").arg(&prog).output().unwrap();
    assert_eq!(tidy_again.status.code(), Some(0));
    assert!(tidy_again.stdout.is_empty(), "{}", text(&tidy_again.stdout));
    assert!(tidy_again.stderr.is_empty(), "{}", text(&tidy_again.stderr));

    let check_clean = midnight()
        .args(["tidy", "--check"])
        .arg(&prog)
        .output()
        .unwrap();
    assert_eq!(check_clean.status.code(), Some(0));
    assert!(
        check_clean.stdout.is_empty(),
        "{}",
        text(&check_clean.stdout)
    );
    assert!(
        check_clean.stderr.is_empty(),
        "{}",
        text(&check_clean.stderr)
    );

    // CRLF line endings and UTF-8 content are preserved byte-for-byte.
    let crlf_path = dir.path().join("crlf.12am");
    let crlf_before = "# café\r\ndef hi()\r\n  \"é→😀\"\r\nend\r\nputs(hi())\r\n";
    let crlf_expected = "# café\r\ndef hi\r\n  \"é→😀\"\r\nend\r\nputs hi\r\n";
    std::fs::write(&crlf_path, crlf_before).unwrap();
    let crlf_out = midnight().arg("tidy").arg(&crlf_path).output().unwrap();
    assert_eq!(
        crlf_out.status.code(),
        Some(0),
        "{}",
        text(&crlf_out.stderr)
    );
    assert_eq!(std::fs::read_to_string(&crlf_path).unwrap(), crlf_expected);
    let crlf_check = midnight().arg("check").arg(&crlf_path).output().unwrap();
    assert_eq!(
        crlf_check.status.code(),
        Some(0),
        "{}",
        text(&crlf_check.stderr)
    );
}

/// `midnight tidy` inserts a separating space only where deleting `()` would
/// otherwise glue adjacent tokens together, and leaves valid unspaced token
/// boundaries untouched.
#[test]
fn tidy_token_gluing_boundaries() {
    let dir = ScratchDir::new("tidy-gluing");

    let gluing_before = "\
def flag() -> Bool
  true
end

def ready?() -> Bool
  true
end

def foo() -> Int
  1
end

c = true
xs = [1, 2]
a = flag()? 1 : 2
xs.each()do |x| end
ready?()if c
puts(foo())if c
b = flag()!= true
s = ready?().to_s()
t = \"#{foo()}\"
puts a, b, s, t
";
    let gluing_expected = "\
def flag -> Bool
  true
end

def ready? -> Bool
  true
end

def foo -> Int
  1
end

c = true
xs = [1, 2]
a = flag ? 1 : 2
xs.each do |x| end
ready? if c
puts foo if c
b = flag!= true
s = ready?.to_s
t = \"#{foo}\"
puts a, b, s, t
";
    let gluing = dir.path().join("gluing.12am");
    std::fs::write(&gluing, gluing_before).unwrap();
    let run = midnight().arg("tidy").arg(&gluing).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(run.stderr.is_empty());
    assert_eq!(std::fs::read_to_string(&gluing).unwrap(), gluing_expected);
    let checked = midnight().arg("check").arg(&gluing).output().unwrap();
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));

    // One-line empty `def foo()end` and `def -@()end` separate `def` header from `end`.
    let defs_before = "\
def foo()end

struct S
  x: Int
  def -@()end
end
";
    let defs_expected = "\
def foo end

struct S
  x: Int
  def -@ end
end
";
    let defs = dir.path().join("defs.12am");
    std::fs::write(&defs, defs_before).unwrap();
    let run_defs = midnight().arg("tidy").arg(&defs).output().unwrap();
    assert_eq!(
        run_defs.status.code(),
        Some(0),
        "{}",
        text(&run_defs.stderr)
    );
    assert!(run_defs.stderr.is_empty());
    assert_eq!(std::fs::read_to_string(&defs).unwrap(), defs_expected);
}

/// `midnight tidy` never rewrites unsafe, ambiguous, shadowed, or non-fixable
/// forms, still exits 0 when unrelated errors remain (so `tidy && check` works),
/// and never modifies a file that fails to parse.
#[test]
fn tidy_safety_skips_and_check_pipeline() {
    let dir = ScratchDir::new("tidy-safety");

    // 1. Every safety-skip construct is left untouched with 0 changes.
    let skips_src = "\
component Pos
  x: Int
end

tag Tag

event Alert
end

event Ping
end

struct Vec2
  x: Float = 0.0
  y: Float = 0.0
end

struct BadOp
  x: Int

  def +() -> BadOp
    BadOp(x)
  end
end

def total -> Int
  1
end

def x -> Int
  1
end

def m -> Int
  1
end

def foo -> Int
  1
end

def greet -> Int
  1
end

struct WithField
  x: Int

  def f -> Int
    x()
  end
end

struct WithMethod
  v: Int

  def m -> Int
    v
  end

  def f -> Int
    m()
  end
end

X = greet()
Y = spawn()
Z = spawn(Pos(1))

a = 1
b = 2
xs = [1]
units: [Entity] = []

min()
xs.push()
Color.hex()
1.upto() do |i|
  puts i
end
missing()

img = Image()
v2 = Vec2()
col = Color()
al = Alert()
puts (1 + 2) * 3
puts (a), b

total = 5
total()

puts(
  1
)
spawn(
  Pos(1)
)
puts(if true then 1 else 2 end)
print(if true then 1 else 2 end)
emit(if true then Ping else Ping end)
spawn(if true then Pos(1) else Pos(2) end)
spawn(-1)
spawn() [Pos]
units.push(spawn(Pos(1)))
(spawn(Pos(1)))
spawn(Pos(1)).add(Tag)
foo(
  # c
)
";
    let skips = dir.path().join("skips.12am");
    std::fs::write(&skips, skips_src).unwrap();

    let skips_check = midnight()
        .args(["tidy", "--check"])
        .arg(&skips)
        .output()
        .unwrap();
    assert_eq!(
        skips_check.status.code(),
        Some(0),
        "stdout={}\nstderr={}",
        text(&skips_check.stdout),
        text(&skips_check.stderr)
    );
    assert!(skips_check.stdout.is_empty());
    assert!(skips_check.stderr.is_empty());

    let skips_tidy = midnight().arg("tidy").arg(&skips).output().unwrap();
    assert_eq!(skips_tidy.status.code(), Some(0));
    assert!(skips_tidy.stdout.is_empty());
    assert!(skips_tidy.stderr.is_empty());
    assert_eq!(std::fs::read_to_string(&skips).unwrap(), skips_src);

    // 2. `tidy` fixes mechanical slips and exits 0 even when type errors or
    //    nested `spawn(…)` remain; `check` then surfaces the remaining errors.
    let pipeline_before = "\
component Pos
  x: Int
end

def helper()
  e = spawn(Pos(1))
  puts(e.despawn())
end

helper()
bad: Int = \"oops\"
units: [Entity] = []
units.push(spawn(Pos(1)))
";
    let pipeline_expected = "\
component Pos
  x: Int
end

def helper
  e = spawn Pos(1)
  puts e.despawn
end

helper
bad: Int = \"oops\"
units: [Entity] = []
units.push(spawn(Pos(1)))
";
    let pipeline = dir.path().join("pipeline.12am");
    std::fs::write(&pipeline, pipeline_before).unwrap();

    let run_tidy = midnight().arg("tidy").arg(&pipeline).output().unwrap();
    assert_eq!(
        run_tidy.status.code(),
        Some(0),
        "{}",
        text(&run_tidy.stderr)
    );
    assert!(run_tidy.stderr.is_empty());
    assert_eq!(
        std::fs::read_to_string(&pipeline).unwrap(),
        pipeline_expected
    );

    let run_check = midnight().arg("check").arg(&pipeline).output().unwrap();
    assert_eq!(run_check.status.code(), Some(1));
    let check_err = text(&run_check.stderr);
    assert!(
        check_err.contains("expected `Int`, found `String`"),
        "{check_err}"
    );
    assert!(
        check_err.contains("`spawn` with arguments can't appear inside a larger expression"),
        "{check_err}"
    );
    assert!(!check_err.contains("takes no parameters"), "{check_err}");
    assert!(!check_err.contains("takes no parentheses"), "{check_err}");

    // 3. Parse error exits 1 without modifying the file on disk.
    let parse_err_src = "def foo()\nend\ndef (bad\n";
    let parse_err = dir.path().join("parse_err.12am");
    std::fs::write(&parse_err, parse_err_src).unwrap();

    let run_parse = midnight().arg("tidy").arg(&parse_err).output().unwrap();
    assert_eq!(run_parse.status.code(), Some(1));
    assert!(run_parse.stdout.is_empty());
    assert!(!run_parse.stderr.is_empty());
    assert_eq!(std::fs::read_to_string(&parse_err).unwrap(), parse_err_src);
}

/// `midnight tidy` traverses transitive `require`s in `FileId` order, updates
/// symlink targets without replacing the symlink, never writes untouched files
/// (verified via read-only `0o444` permissions and mtime), and aligns text
/// prefixes in Unicode scalar columns.
#[test]
fn tidy_multifile_require_symlinks_and_mtime() {
    use std::os::unix::fs::symlink;

    let dir = ScratchDir::new("tidy-multifile");
    let sub = dir.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();

    let root = dir.path().join("café.12am");
    let helper = dir.path().join("helper.12am");
    let clean = dir.path().join("clean_helper.12am");
    let real_helper = sub.join("real_helper.12am");
    let link_helper = dir.path().join("linked_helper.12am");

    std::fs::write(
        &root,
        "\
require \"helper\"
require \"clean_helper\"
require \"linked_helper\"

puts(helper_val() + clean_val + linked_val())
",
    )
    .unwrap();
    std::fs::write(&helper, "def helper_val() -> Int\n  10\nend\n").unwrap();
    let clean_src = "def clean_val -> Int\n  20\nend\n";
    std::fs::write(&clean, clean_src).unwrap();
    std::fs::write(&real_helper, "def linked_val() -> Int\n  30\nend\n").unwrap();
    symlink("sub/real_helper.12am", &link_helper).unwrap();

    let _ro_clean = ReadOnlyFile::set(clean.clone());
    let clean_mtime_before = std::fs::metadata(&clean).unwrap().modified().unwrap();

    let out = midnight()
        .current_dir(dir.path())
        .args(["tidy", "café.12am"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(out.stderr.is_empty());

    let expected_stdout = concat!(
        "café.12am:5:5            removed parentheses on `puts`\n",
        "café.12am:5:16           removed `()` on `helper_val`\n",
        "café.12am:5:43           removed `()` on `linked_val`\n",
        "helper.12am:1:15         removed `()` on `def helper_val`\n",
        "linked_helper.12am:1:15  removed `()` on `def linked_val`\n",
        "tidied 3 files, 5 changes\n",
    );
    assert_eq!(text(&out.stdout), expected_stdout);

    // Root, required helper, and symlink target are updated; symlink is preserved.
    assert_eq!(
        std::fs::read_to_string(&root).unwrap(),
        "\
require \"helper\"
require \"clean_helper\"
require \"linked_helper\"

puts helper_val + clean_val + linked_val
"
    );
    assert_eq!(
        std::fs::read_to_string(&helper).unwrap(),
        "def helper_val -> Int\n  10\nend\n"
    );
    assert!(
        std::fs::symlink_metadata(&link_helper)
            .unwrap()
            .file_type()
            .is_symlink(),
        "symlink should remain a symlink"
    );
    assert_eq!(
        std::fs::read_to_string(&real_helper).unwrap(),
        "def linked_val -> Int\n  30\nend\n"
    );

    // Clean required file was never written and keeps its mtime.
    assert_eq!(std::fs::read_to_string(&clean).unwrap(), clean_src);
    assert_eq!(
        std::fs::metadata(&clean).unwrap().modified().unwrap(),
        clean_mtime_before
    );

    // The tidied multi-file program checks cleanly and reports 0 changes on re-run.
    let checked = midnight()
        .current_dir(dir.path())
        .args(["check", "café.12am"])
        .output()
        .unwrap();
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));
    let recheck = midnight()
        .current_dir(dir.path())
        .args(["tidy", "--check", "café.12am"])
        .output()
        .unwrap();
    assert_eq!(recheck.status.code(), Some(0));
    assert!(recheck.stdout.is_empty());
    assert!(recheck.stderr.is_empty());
}

/// `midnight tidy --format json` and `--check --format json` conform strictly to
/// `docs/json.md` across dirty, clean, missing-file (`cant_read`), parse-error,
/// and unwritable-file (`cant_write`) outcomes.
#[test]
fn tidy_json_contract_and_errors() {
    let dir = ScratchDir::new("tidy-json");
    let first = json_first_line();

    let dirty_src = "def reset()\n  puts(\"hi\")\nend\n\nreset()\n";
    let clean_src = "def reset\n  puts \"hi\"\nend\n\nreset\n";
    let prog = dir.path().join("dirty.12am");
    std::fs::write(&prog, dirty_src).unwrap();

    // 1. Dirty file with `--check --format json`: exit 1, stdout has changes + summary,
    //    stderr empty, file unmodified, JSON text matches `--check` text output.
    let text_check = midnight()
        .args(["tidy", "--check"])
        .arg(&prog)
        .output()
        .unwrap();
    assert_eq!(text_check.status.code(), Some(1));

    let (stdout, stderr) = midnight_json(
        &[OsStr::new("tidy"), OsStr::new("--check"), prog.as_os_str()],
        1,
    )
    .unwrap();
    assert!(stderr.is_empty(), "stderr={stderr}");
    assert!(stdout.starts_with(&first), "stdout={stdout}");
    let lines = json_lines::parse_form(&stdout).unwrap();
    assert_eq!(lines.len(), 4);
    assert_eq!(
        (
            lines[0].kind(),
            lines[0].int("line"),
            lines[0].int("column"),
            lines[0].str("rule"),
            lines[0].str("message"),
        ),
        (
            "tidy_change",
            Ok(1),
            Ok(10),
            Ok("def_parens"),
            Ok("removed `()` on `def reset`"),
        )
    );
    assert_eq!(
        (
            lines[1].kind(),
            lines[1].int("line"),
            lines[1].int("column"),
            lines[1].str("rule"),
            lines[1].str("message"),
        ),
        (
            "tidy_change",
            Ok(2),
            Ok(7),
            Ok("command_parens"),
            Ok("removed parentheses on `puts`"),
        )
    );
    assert_eq!(
        (
            lines[2].kind(),
            lines[2].int("line"),
            lines[2].int("column"),
            lines[2].str("rule"),
            lines[2].str("message"),
        ),
        (
            "tidy_change",
            Ok(5),
            Ok(6),
            Ok("call_parens"),
            Ok("removed `()` on `reset`"),
        )
    );
    assert_eq!(
        lines[3].text(),
        r#"{"kind":"tidy","check":true,"files":1,"changes":3,"written":false}"#
    );
    assert_eq!(
        json_lines::tidy_text(&lines).unwrap(),
        text(&text_check.stdout)
    );
    assert_eq!(std::fs::read_to_string(&prog).unwrap(), dirty_src);

    // 2. Dirty file with `--format json`: exit 0, writes in place, `written:true`.
    let (stdout, stderr) = midnight_json(&[OsStr::new("tidy"), prog.as_os_str()], 0).unwrap();
    assert!(stderr.is_empty(), "stderr={stderr}");
    assert!(stdout.starts_with(&first), "stdout={stdout}");
    let lines = json_lines::parse_form(&stdout).unwrap();
    assert_eq!(lines.len(), 4);
    assert_eq!(
        lines[3].text(),
        r#"{"kind":"tidy","check":false,"files":1,"changes":3,"written":true}"#
    );
    assert!(
        json_lines::tidy_text(&lines)
            .unwrap()
            .ends_with("tidied 1 file, 3 changes\n")
    );
    assert_eq!(std::fs::read_to_string(&prog).unwrap(), clean_src);

    // 3. Clean file with `--format json` and `--check --format json`: exit 0,
    //    `first_line` + summary line, stderr empty.
    for (check_flag, expected_summary) in [
        (
            false,
            r#"{"kind":"tidy","check":false,"files":0,"changes":0,"written":false}"#,
        ),
        (
            true,
            r#"{"kind":"tidy","check":true,"files":0,"changes":0,"written":false}"#,
        ),
    ] {
        let args: Vec<&OsStr> = if check_flag {
            vec![OsStr::new("tidy"), OsStr::new("--check"), prog.as_os_str()]
        } else {
            vec![OsStr::new("tidy"), prog.as_os_str()]
        };
        let (stdout, stderr) = midnight_json(&args, 0).unwrap();
        assert!(stderr.is_empty(), "stderr={stderr}");
        assert_eq!(stdout, format!("{first}{expected_summary}\n"));
        let lines = json_lines::parse_form(&stdout).unwrap();
        assert_eq!(json_lines::tidy_text(&lines).unwrap(), "");
    }

    // 4. Missing file (`cant_read`): exit 1, stdout is `first_line` alone,
    //    stderr is `first_line` + `cant_read`.
    let missing = dir.path().join("no_such.12am");
    let (stdout, stderr) = midnight_json(&[OsStr::new("tidy"), missing.as_os_str()], 1).unwrap();
    assert_eq!(stdout, first);
    let err_lines = json_lines::parse_form(&stderr).unwrap();
    assert_eq!(err_lines.len(), 1);
    assert_eq!(err_lines[0].kind(), "cant_read");
    assert_eq!(err_lines[0].str("file"), Ok(missing.to_str().unwrap()));
    assert!(!err_lines[0].str("message").unwrap().is_empty());

    // 5. Parse error: exit 1, stdout is `first_line` alone, stderr is `first_line` +
    //    `error` + `errors`, file unmodified.
    let bad_src = "def reset()\nend\ndef (broken\n";
    let bad = dir.path().join("parse_err.12am");
    std::fs::write(&bad, bad_src).unwrap();
    let (stdout, stderr) = midnight_json(&[OsStr::new("tidy"), bad.as_os_str()], 1).unwrap();
    assert_eq!(stdout, first);
    let err_lines = json_lines::parse_form(&stderr).unwrap();
    assert!(err_lines.iter().any(|l| l.kind() == "error"));
    assert_eq!(err_lines.last().unwrap().kind(), "errors");
    diagnostic_skeleton_of_json(&err_lines).unwrap();
    assert_eq!(std::fs::read_to_string(&bad).unwrap(), bad_src);

    // 6. Unwritable changed file (`cant_write`): exit 1, stdout is `first_line`
    //    alone, stderr is `first_line` + `cant_write`.
    let ro_dirty = dir.path().join("readonly_dirty.12am");
    std::fs::write(&ro_dirty, dirty_src).unwrap();
    let _ro_guard = ReadOnlyFile::set(ro_dirty.clone());
    let (stdout, stderr) = midnight_json(&[OsStr::new("tidy"), ro_dirty.as_os_str()], 1).unwrap();
    assert_eq!(stdout, first);
    let err_lines = json_lines::parse_form(&stderr).unwrap();
    assert_eq!(err_lines.len(), 1);
    assert_eq!(err_lines[0].kind(), "cant_write");
    assert_eq!(err_lines[0].str("file"), Ok(ro_dirty.to_str().unwrap()));
    assert!(!err_lines[0].str("message").unwrap().is_empty());
}

/// `blend: Blend::Over` compiles to what leaving the clause out compiles
/// to: the C of `tests/run/blend_over.12am` is that of the same program
/// with its `blend:` clauses removed, but for the file's name.
#[test]
fn blend_over_is_no_clause() {
    let dir = scratch("blend-over");
    let source = "tests/run/blend_over.12am";
    let written = std::fs::read_to_string(source).unwrap();
    let plain = written.replace(", blend: Blend::Over", "");
    assert!(plain != written && !plain.contains(", blend:"));
    let copy = dir.join("blend_over.12am");
    std::fs::write(&copy, plain).unwrap();
    let emit = |path: &Path| {
        let output = midnight().arg("emit-c").arg(path).output().unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
        text(&output.stdout).replace(path.to_str().unwrap(), "PROGRAM")
    };
    assert_eq!(emit(Path::new(source)), emit(&copy));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a compile of the driver is given: the file, whether it has
/// `-DMN_GRADIENTS` and `-DMN_LIGHT`, and whether `midnight_strict.h` and
/// `midnight_srgb.h` lie beside it.
#[derive(Debug)]
struct Compile {
    name: String,
    gradients: bool,
    light: bool,
    strict: bool,
    srgb: bool,
}

/// The driver builds a program that paints gradients with `-DMN_GRADIENTS`
/// and `midnight_strict.h`, one that adds light with `-DMN_LIGHT`,
/// `midnight_strict.h` and `midnight_srgb.h`, and a program that does
/// neither with none of them; the strict header holds exactly the text of
/// `s32_div` and `s32_sqrt` that `midnight emit-wgsl` prints for a strict
/// GPU system that divides and takes a square root, and the table of
/// `docs/srgb.md`. A C compiler of the test's own records what each compile
/// is given.
#[test]
fn only_gradients_and_light_build_with_their_headers() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("strict-header");
    let log = dir.join("cc.log");
    let kept = dir.join("strict.h");
    let kept_srgb = dir.join("srgb.h");
    let cc = dir.join("cc.sh");
    std::fs::write(
        &cc,
        format!(
            "#!/bin/sh\n\
             all=\" $* \"\n\
             out=''\n\
             src=''\n\
             while [ $# -gt 0 ]; do\n\
             \x20 case \"$1\" in\n\
             \x20   -o) out=\"$2\"; shift ;;\n\
             \x20   -c) src=\"$2\"; shift ;;\n\
             \x20 esac\n\
             \x20 shift\n\
             done\n\
             if [ -n \"$src\" ]; then\n\
             \x20 flag=0\n\
             \x20 case \"$all\" in *' -DMN_GRADIENTS '*) flag=1 ;; esac\n\
             \x20 light=0\n\
             \x20 case \"$all\" in *' -DMN_LIGHT '*) light=1 ;; esac\n\
             \x20 header=0\n\
             \x20 beside=\"$(dirname \"$src\")/midnight_strict.h\"\n\
             \x20 if [ -f \"$beside\" ]; then header=1; cp \"$beside\" '{}'; fi\n\
             \x20 srgb=0\n\
             \x20 table=\"$(dirname \"$src\")/midnight_srgb.h\"\n\
             \x20 if [ -f \"$table\" ]; then srgb=1; cp \"$table\" '{}'; fi\n\
             \x20 echo \"$(basename \"$src\") $flag $light $header $srgb\" >> '{}'\n\
             fi\n\
             : > \"$out\"\n",
            kept.display(),
            kept_srgb.display(),
            log.display()
        ),
    )
    .expect("write the compiler");
    std::fs::set_permissions(&cc, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let compiles = |source: &str| -> Vec<Compile> {
        let _ = std::fs::remove_file(&log);
        let output = midnight()
            .args(["build", source, "-o"])
            .arg(dir.join("program"))
            .env("MIDNIGHT_CC", &cc)
            .env("MIDNIGHT_CACHE", "off")
            .env("MIDNIGHT_GPU_FLAGS", "-DMN_STRICT_HEADER_TEST")
            .env_remove("MIDNIGHT_WINDOW_FLAGS")
            .output()
            .expect("run midnight build");
        assert!(output.status.success(), "{}", text(&output.stderr));
        std::fs::read_to_string(&log)
            .expect("the compiler's log")
            .lines()
            .map(|line| {
                let words: Vec<&str> = line.split(' ').collect();
                Compile {
                    name: words[0].to_string(),
                    gradients: words[1] == "1",
                    light: words[2] == "1",
                    strict: words[3] == "1",
                    srgb: words[4] == "1",
                }
            })
            .collect()
    };
    let renders = |compiles: &[Compile]| compiles.iter().any(|c| c.name == "midnight_render_2d.c");
    let plain = compiles("tests/run/taper_frames.12am");
    assert!(renders(&plain));
    assert!(
        plain
            .iter()
            .all(|c| !c.gradients && !c.light && !c.strict && !c.srgb),
        "{plain:?}"
    );
    let painted = compiles("tests/run/gradient_frames.12am");
    assert!(
        painted
            .iter()
            .any(|c| c.name == "midnight_render_2d.c" && c.strict),
        "{painted:?}"
    );
    assert!(
        painted.iter().all(|c| c.gradients && !c.light && !c.srgb),
        "{painted:?}"
    );
    let _ = std::fs::remove_file(&kept_srgb);
    let lit = compiles("tests/run/light_view.12am");
    assert!(
        lit.iter()
            .any(|c| c.name == "midnight_render_2d.c" && c.strict && c.srgb),
        "{lit:?}"
    );
    assert!(lit.iter().all(|c| c.light && !c.gradients), "{lit:?}");

    // The table the light build compiles with is the bits of docs/srgb.md.
    let table = std::fs::read_to_string(&kept_srgb).expect("the table");
    let bits: Vec<u32> = table
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter_map(|word| word.strip_prefix("0x")?.strip_suffix('u'))
        .map(|hex| u32::from_str_radix(hex, 16).unwrap())
        .collect();
    let defined = render::read_srgb(&std::fs::read_to_string("docs/srgb.md").unwrap()).unwrap();
    assert_eq!(bits, defined.map(f32::to_bits).to_vec());

    // The header's string, line by line, is the shaders' text.
    let header = std::fs::read_to_string(&kept).expect("the header");
    let mut wgsl = String::new();
    for line in header.lines() {
        if let Some(quoted) = line
            .trim_start()
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix("\\n\" \\"))
        {
            wgsl.push_str(&quoted.replace("\\\"", "\"").replace("\\\\", "\\"));
            wgsl.push('\n');
        }
    }
    let output = midnight()
        .args(["emit-wgsl", "tests/run/strict_div_sqrt.12am"])
        .output()
        .expect("run midnight emit-wgsl");
    let listing = text(&output.stdout);
    let start = listing.find("fn s32_div(").expect("s32_div in the shader");
    let sqrt = listing
        .find("fn s32_sqrt(")
        .expect("s32_sqrt in the shader");
    let end = sqrt + listing[sqrt..].find("\n}\n").expect("the end of s32_sqrt") + 3;
    assert_eq!(wgsl.trim_end(), listing[start..end].trim_end());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The build cache: a release executable is the same bytes from an empty
/// cache, from a full one and with no cache; a second build compiles none
/// of the runtime again; and `run` starts the executable it kept.
#[test]
fn build_cache_keeps_the_bytes() {
    let dir = scratch("build-cache");
    let cache = dir.join("cache");
    let build = |source: &str, out: &str, cache: &Path| {
        let output = midnight()
            .args(["build", source, "-o"])
            .arg(dir.join(out))
            .env("MIDNIGHT_CACHE", cache)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
        std::fs::read(dir.join(out)).unwrap()
    };
    let objects = || -> Vec<(PathBuf, std::time::SystemTime)> {
        let mut found: Vec<_> = std::fs::read_dir(cache.join("obj"))
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "o"))
            .map(|path| {
                let time = std::fs::metadata(&path).unwrap().modified().unwrap();
                (path, time)
            })
            .collect();
        found.sort();
        found
    };
    for source in ["examples/hello.12am", "tests/run/math_functions.12am"] {
        let cold = build(source, "cold", &cache);
        let kept = objects();
        let warm = build(source, "warm", &cache);
        let off = build(source, "off", Path::new("off"));
        assert!(cold == warm && cold == off, "{source}: executables differ");
        assert_eq!(objects(), kept, "{source}: compiled the runtime again");
    }

    let run = || {
        let output = midnight()
            .args(["run", "examples/hello.12am"])
            .env("MIDNIGHT_CACHE", &cache)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
        text(&output.stdout)
    };
    assert_eq!(run(), "Hello, world!\n");
    assert_eq!(run(), "Hello, world!\n");
    let kept = std::fs::read_dir(cache.join("run")).unwrap().count();
    assert_eq!(kept, 1, "one executable for two runs");
    let _ = std::fs::remove_dir_all(&dir);
}
