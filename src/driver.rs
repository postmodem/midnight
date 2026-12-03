//! Turns generated C into an executable by invoking the C compiler.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cache::{self, Cache};
use crate::json::{self, Format, Object};

const RUNTIME_H: &str = include_str!("../runtime/midnight_rt.h");
const INTERNAL_H: &str = include_str!("../runtime/midnight_internal.h");
const RUNTIME_C: &str = include_str!("../runtime/midnight_rt.c");
const DRIVE_C: &str = include_str!("../runtime/midnight_drive.c");
const GPU_HOST_C: &str = include_str!("../runtime/midnight_gpu_host.c");
const GPU_H: &str = include_str!("../runtime/midnight_gpu.h");
const GPU_C: &str = include_str!("../runtime/midnight_gpu.c");
const WINDOW_STATE_C: &str = include_str!("../runtime/midnight_window_state.c");
const PNG_C: &str = include_str!("../runtime/midnight_png.c");
const RENDER_H: &str = include_str!("../runtime/midnight_render.h");
const RENDER_C: &str = include_str!("../runtime/midnight_render.c");
const RENDER_2D_C: &str = include_str!("../runtime/midnight_render_2d.c");
const WINDOW_H: &str = include_str!("../runtime/midnight_window.h");
const WINDOW_C: &str = include_str!("../runtime/midnight_window.c");
const LOOPS_C: &str = include_str!("../runtime/midnight_loops.c");
const POOL_H: &str = include_str!("../runtime/midnight_pool.h");
const POOL_C: &str = include_str!("../runtime/midnight_pool.c");
const TRIG_C: &str = include_str!("../runtime/midnight_trig.c");
const IMAGES_C: &str = include_str!("../runtime/midnight_images.c");
const FONT: &str = include_str!("../runtime/font.txt");

/// What a program needs of the runtime besides `midnight_rt.c`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The program declares a GPU system.
    pub gpu: bool,
    /// The program has a loop that can be split across threads: a GPU
    /// block or an independent `each`.
    pub threads: bool,
    /// The program has a window.
    pub window: bool,
    /// The program draws text.
    pub text: bool,
    /// Concatenated RGBA8 texels when the program has `Draw.image`.
    pub images: Option<Vec<u8>>,
    /// A draw's color is a `Gradient`.
    pub gradients: bool,
    /// A render system's `blend:` is `Blend::Add`.
    pub light: bool,
    /// Ordinary C code calls `Math.sin`, `Math.cos`, `Math.tan` or
    /// `Math.atan2`.
    pub ordinary_trig: bool,
}

/// A message of the compiler's own, kept in parts so that it can be
/// written as text or as JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A file of the build could not be written.
    CantWrite { file: String, error: String },
    /// No build directory could be made: `error` is the system's reason,
    /// `None` when every name tried was taken.
    BuildDirectory {
        directory: String,
        error: Option<String>,
    },
    /// The C compiler did not start (`status` is `None`, `error` says why)
    /// or failed (`kept` is the generated C, `output` what it printed).
    CCompiler {
        compiler: String,
        status: Option<i32>,
        output: String,
        kept: Option<String>,
        error: Option<String>,
    },
    /// The built program could not be started.
    CantRun { error: String },
    /// A program is built without a part because flags variables are not
    /// set. `window` when the part is the window's, else GPU systems'.
    NoFlags {
        variables: Vec<&'static str>,
        window: bool,
    },
}

impl Message {
    /// The message as text, ending in a newline.
    pub fn text(&self) -> String {
        let mut text = match self {
            Message::CantWrite { file, error } => {
                format!("midnight: can't write `{file}`: {error}")
            }
            Message::BuildDirectory { directory, error } => match error {
                Some(error) => {
                    format!("midnight: can't create a build directory in `{directory}`: {error}")
                }
                None => format!("midnight: can't create a build directory in `{directory}`"),
            },
            Message::CCompiler {
                compiler,
                error: Some(error),
                ..
            } => format!(
                "midnight: can't run the C compiler `{compiler}`: {error}\n\
                 Set MIDNIGHT_CC to a C11 compiler."
            ),
            Message::CCompiler { output, kept, .. } => format!(
                "midnight: the C compiler rejected the generated code. This is a bug in midnight.\n\
                 The generated C was kept at {}\n\n{output}",
                kept.as_deref().unwrap_or("")
            ),
            Message::CantRun { error } => format!("midnight: can't run the program: {error}"),
            Message::NoFlags { .. } => format!("midnight: {}", self.no_flags_line()),
        };
        text.push('\n');
        text
    }

    /// The line of a [`Message::NoFlags`], without `midnight: `.
    fn no_flags_line(&self) -> String {
        let Message::NoFlags { variables, window } = self else {
            unreachable!("a message about flags")
        };
        let missing = match variables.as_slice() {
            [one] => format!("{one} is"),
            many => format!("{} are", many.join(" and ")),
        };
        if *window {
            if variables.as_slice() == ["MIDNIGHT_WINDOW_FLAGS"] {
                format!("{missing} not set; the window will run only headless")
            } else {
                format!("{missing} not set; the window will run only headless, and capture nothing")
            }
        } else {
            format!("{missing} not set; GPU systems will run on the CPU")
        }
    }

    /// The message as a JSON line.
    pub fn json(&self) -> String {
        let line = match self {
            Message::CantWrite { file, error } => {
                let mut line = Object::new("cant_write");
                line.str("file", file).str("message", error);
                line
            }
            Message::BuildDirectory { directory, error } => {
                let mut line = Object::new("build_directory");
                line.str("directory", directory);
                if let Some(error) = error {
                    line.str("message", error);
                }
                line
            }
            Message::CCompiler {
                compiler,
                status,
                output,
                kept,
                error,
            } => {
                let mut line = Object::new("c_compiler");
                line.str("compiler", compiler);
                if let Some(status) = status {
                    line.int("status", *status as i64);
                }
                line.str("output", output);
                if let Some(kept) = kept {
                    line.str("kept", kept);
                }
                if let Some(error) = error {
                    line.str("message", error);
                }
                line
            }
            Message::CantRun { error } => {
                let mut line = Object::new("cant_run");
                line.str("message", error);
                line
            }
            Message::NoFlags { variables, window } => {
                let mut line = Object::new("no_flags");
                line.raw(
                    "variables",
                    &json::array(variables.iter().map(|name| json::quoted(name))),
                )
                .str("affects", if *window { "window" } else { "gpu_systems" })
                .str("message", &self.no_flags_line());
                line
            }
        };
        line.line()
    }

    /// The message in a format.
    pub fn render(&self, format: Format) -> String {
        match format {
            Format::Text => self.text(),
            Format::Json => self.json(),
        }
    }
}

const RELEASE_FLAGS: &[&str] = &["-O2", "-fwrapv", "-ffp-contract=off"];
const DEBUG_FLAGS: &[&str] = &[
    "-O0",
    "-g",
    "-fwrapv",
    "-ffp-contract=off",
    "-fsanitize=address,undefined",
    "-DMN_DEBUG",
];

/// Flags for both modes: the C compiler may not compute the inexact `libm`
/// functions itself, so a release build gives what a debug build gives.
const MATH_FLAGS: &[&str] = &[
    "-fno-builtin-pow",
    "-fno-builtin-powf",
    "-fno-builtin-sin",
    "-fno-builtin-sinf",
    "-fno-builtin-cos",
    "-fno-builtin-cosf",
    "-fno-builtin-tan",
    "-fno-builtin-tanf",
    "-fno-builtin-atan2",
    "-fno-builtin-atan2f",
    "-fno-builtin-exp",
    "-fno-builtin-expf",
    "-fno-builtin-log",
    "-fno-builtin-logf",
];

/// Flags for the machine `midnight` runs on, in both modes.
#[cfg(target_arch = "x86_64")]
const TARGET_FLAGS: &[&str] = &["-march=x86-64-v3"];
#[cfg(not(target_arch = "x86_64"))]
const TARGET_FLAGS: &[&str] = &[];

/// Whether a failed compilation kept the build directory for diagnostics.
fn kept_dir<T>(result: &Result<T, Message>) -> bool {
    matches!(result, Err(Message::CCompiler { kept: Some(_), .. }))
}

/// Compiles `c_source` and the runtime into the executable `out`. Says on
/// standard error, in `format`, what runs without flags.
pub fn build(
    c_source: &str,
    out: &Path,
    debug: bool,
    parts: &Parts,
    format: Format,
) -> Result<(), Message> {
    let dir = make_build_dir()?;
    let plan = Plan::new(debug, parts, format);
    let cached = plan.cached();
    let result = plan
        .objects(&dir, c_source, cached.as_ref())
        .and_then(|objects| plan.link(&dir, &objects, out));
    if !kept_dir(&result) {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

/// Compiles, runs the program with this process's standard streams, and
/// returns its exit status. With the cache, the executable is the one built
/// before from the same C and runtime when there is one, and is kept for
/// the next run otherwise; without it, it is built in a temporary
/// directory. The program runs without `LD_LIBRARY_PATH` or
/// `DYLD_LIBRARY_PATH`: it finds its libraries through its runpaths. With
/// `program_format`, it runs with `MIDNIGHT_FORMAT=json`, or without the
/// variable for text.
pub fn run(
    c_source: &str,
    debug: bool,
    parts: &Parts,
    format: Format,
    program_format: Option<Format>,
) -> Result<u8, Message> {
    let plan = Plan::new(debug, parts, format);
    let cached = plan.cached();
    let key = cached.as_ref().map(|cached| plan.run_key(cached, c_source));
    let found = cached
        .as_ref()
        .zip(key.as_deref())
        .and_then(|(cached, key)| cached.cache.executable(key));
    let mut dir = None;
    let exe = match found {
        Some(exe) => exe,
        None => {
            let made = make_build_dir()?;
            let built = plan
                .objects(&made, c_source, cached.as_ref())
                .and_then(|objects| {
                    let kept = match cached.as_ref().zip(key.as_deref()) {
                        Some((cached, key)) => cached
                            .cache
                            .keep_executable(key, |path| plan.link(&made, &objects, path))?,
                        None => None,
                    };
                    match kept {
                        Some(exe) => Ok(exe),
                        None => {
                            let exe = made.join("program");
                            plan.link(&made, &objects, &exe).map(|()| exe)
                        }
                    }
                });
            if built.is_err() && !kept_dir(&built) {
                let _ = std::fs::remove_dir_all(&made);
            }
            dir = Some(made);
            built?
        }
    };
    let mut command = Command::new(&exe);
    command.env_remove("LD_LIBRARY_PATH");
    command.env_remove("DYLD_LIBRARY_PATH");
    match program_format {
        Some(Format::Json) => {
            command.env("MIDNIGHT_FORMAT", "json");
        }
        Some(Format::Text) => {
            command.env_remove("MIDNIGHT_FORMAT");
        }
        None => {}
    }
    let status = command.status();
    if let Some(dir) = dir {
        let _ = std::fs::remove_dir_all(&dir);
    }
    let status = status.map_err(|error| Message::CantRun {
        error: error.to_string(),
    })?;
    Ok(exit_code(status))
}

/// The value of a flags variable, or `None` when it is unset or blank.
fn flags_variable(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|flags| !flags.trim().is_empty())
}

/// The flags that build and link `midnight_gpu.c`, the offscreen renderer
/// (`midnight_render*.c`), and `midnight_window.c`. The offscreen renderer is
/// built for a window whenever `MIDNIGHT_GPU_FLAGS` is set; the shown window
/// runtime is built when `MIDNIGHT_WINDOW_FLAGS` is also set. Says on standard
/// error what runs without them.
fn part_flags(gpu: bool, window: bool, format: Format) -> (Option<String>, bool, Option<String>) {
    let gpu_flags = flags_variable("MIDNIGHT_GPU_FLAGS");
    let window_flags = flags_variable("MIDNIGHT_WINDOW_FLAGS");
    if gpu && gpu_flags.is_none() {
        let message = Message::NoFlags {
            variables: vec!["MIDNIGHT_GPU_FLAGS"],
            window: false,
        };
        eprint!("{}", message.render(format));
    }
    if window {
        let mut variables = Vec::new();
        if gpu_flags.is_none() {
            variables.push("MIDNIGHT_GPU_FLAGS");
        }
        if window_flags.is_none() {
            variables.push("MIDNIGHT_WINDOW_FLAGS");
        }
        if !variables.is_empty() {
            let message = Message::NoFlags {
                variables,
                window: true,
            };
            eprint!("{}", message.render(format));
        }
    }
    let render = window && gpu_flags.is_some();
    let show = render && window_flags.is_some();
    let device = (gpu || render).then_some(gpu_flags).flatten();
    (device, render, window_flags.filter(|_| show))
}

/// Every file of the runtime by name, apart from the font's table, which is
/// made from `runtime/font.txt`.
const RUNTIME: &[(&str, &str)] = &[
    ("midnight_rt.h", RUNTIME_H),
    ("midnight_internal.h", INTERNAL_H),
    ("midnight_rt.c", RUNTIME_C),
    ("midnight_drive.c", DRIVE_C),
    ("midnight_gpu_host.c", GPU_HOST_C),
    ("midnight_gpu.h", GPU_H),
    ("midnight_gpu.c", GPU_C),
    ("midnight_window_state.c", WINDOW_STATE_C),
    ("midnight_png.c", PNG_C),
    ("midnight_render.h", RENDER_H),
    ("midnight_render.c", RENDER_C),
    ("midnight_render_2d.c", RENDER_2D_C),
    ("midnight_images.c", IMAGES_C),
    ("midnight_window.h", WINDOW_H),
    ("midnight_window.c", WINDOW_C),
    ("midnight_loops.c", LOOPS_C),
    ("midnight_pool.h", POOL_H),
    ("midnight_pool.c", POOL_C),
    ("midnight_trig.c", TRIG_C),
];

/// The name of the font's table.
const FONT_HEADER: &str = "midnight_font.h";

/// The name of the WGSL of the strict `/` and `sqrt`, for gradients and
/// light.
const STRICT_HEADER: &str = "midnight_strict.h";

/// The name of the decode table of light.
const SRGB_HEADER: &str = "midnight_srgb.h";

/// The text of `midnight_strict.h`: `MN_STRICT_WGSL`, a C string of the
/// WGSL of `s32_div` and `s32_sqrt` as every strict shader has them.
fn strict_header() -> String {
    let mut out = String::from(
        "/*\n * The strict `/` and `sqrt` of GPU code, made by midnight from the\n \
         * functions s32_div and s32_sqrt it prints into strict GPU systems'\n \
         * shaders. Only midnight_render_2d.c includes it.\n */\n\n\
         #define MN_STRICT_WGSL \\\n",
    );
    for line in crate::emit::strict_div_sqrt_wgsl().lines() {
        let mut quoted = String::new();
        for c in line.chars() {
            match c {
                '"' | '\\' => {
                    quoted.push('\\');
                    quoted.push(c);
                }
                _ => quoted.push(c),
            }
        }
        out.push_str(&format!("    \"{quoted}\\n\" \\\n"));
    }
    out.push_str("    \"\"\n");
    out
}

/// The text of the runtime file `name`.
fn runtime_text(name: &str) -> &'static str {
    RUNTIME
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, text)| *text)
        .expect("a file of the runtime")
}

/// How a program is built: each file is compiled into an object, all with
/// the same flags, and the objects are linked into the executable.
struct Plan<'a> {
    cc: String,
    /// The flags of every compile and of the link.
    flags: Vec<String>,
    /// The flags a compile takes besides: those of `MIDNIGHT_GPU_FLAGS` and
    /// `MIDNIGHT_WINDOW_FLAGS` that name include folders and macros.
    compile_flags: Vec<String>,
    /// What the link takes after the objects: `-lm`, then the flags
    /// variables.
    libraries: Vec<String>,
    /// The runtime's files compiled into the program, in link order.
    runtime: Vec<&'static str>,
    /// The runtime's headers the build includes.
    headers: Vec<&'static str>,
    /// The program draws text: the build includes the font's table.
    text: bool,
    /// The program paints gradients: the build includes the strict WGSL.
    gradients: bool,
    /// The program adds light: the build includes the strict WGSL and the
    /// decode table.
    light: bool,
    /// The texels of the program's images, which `midnight_images.c`
    /// embeds.
    images: Option<&'a [u8]>,
}

/// The cache of a build, and what names its objects.
struct Cached {
    cache: Cache,
    /// The hash of everything that changes every object's bytes.
    context: String,
    /// The folder of the runtime's sources the objects are compiled from.
    sources: PathBuf,
}

/// Why a run of the C compiler failed.
struct Failure {
    /// Its exit status; `None` when it did not start.
    status: Option<i32>,
    /// What it wrote on standard error.
    output: String,
    /// The system's reason when it did not start.
    error: Option<String>,
}

/// A file to compile: written for this program into the build directory,
/// or one of the runtime's.
#[derive(Clone, Copy)]
enum Unit {
    Program(&'static str),
    Runtime(&'static str),
}

impl<'a> Plan<'a> {
    /// The plan of a build. Says on standard error, in `format`, what runs
    /// without flags.
    fn new(debug: bool, parts: &'a Parts, format: Format) -> Plan<'a> {
        let flags = part_flags(parts.gpu, parts.window, format);
        Plan::with_flags(debug, parts, flags)
    }

    /// The plan of a build with the flags variables `flags` (as
    /// [`part_flags`] gives them).
    fn with_flags(
        debug: bool,
        parts: &'a Parts,
        (gpu_flags, render, window_flags): (Option<String>, bool, Option<String>),
    ) -> Plan<'a> {
        let Parts {
            gpu,
            threads,
            window,
            text,
            ref images,
            gradients,
            light,
            ordinary_trig,
        } = *parts;
        let mut headers = vec!["midnight_rt.h", "midnight_internal.h"];
        let mut runtime = vec!["midnight_rt.c", "midnight_drive.c"];
        if gpu || window {
            runtime.push("midnight_gpu_host.c");
        }
        if gpu_flags.is_some() {
            headers.push("midnight_gpu.h");
            runtime.push("midnight_gpu.c");
        }
        if window {
            runtime.push("midnight_window_state.c");
        }
        if render {
            headers.push("midnight_render.h");
            runtime.extend([
                "midnight_png.c",
                "midnight_render.c",
                "midnight_render_2d.c",
            ]);
        }
        if window_flags.is_some() {
            headers.push("midnight_window.h");
            runtime.push("midnight_window.c");
        }
        if threads {
            headers.push("midnight_pool.h");
            runtime.extend(["midnight_loops.c", "midnight_pool.c"]);
        }
        if ordinary_trig {
            runtime.push("midnight_trig.c");
        }
        let images = images.as_deref().filter(|_| render);

        let mut flags: Vec<String> = vec!["-std=c11".to_string()];
        let words = |words: &[&str]| {
            words
                .iter()
                .map(|word| word.to_string())
                .collect::<Vec<_>>()
        };
        flags.extend(words(if debug { DEBUG_FLAGS } else { RELEASE_FLAGS }));
        flags.extend(words(TARGET_FLAGS));
        flags.extend(words(MATH_FLAGS));
        if let Ok(extra) = std::env::var("MIDNIGHT_CFLAGS") {
            flags.extend(extra.split_whitespace().map(str::to_string));
        }
        // The runtime reads MIDNIGHT_GPU when the program has a GPU system,
        // and uses a device when midnight_gpu.c is built with it.
        if gpu {
            flags.push("-DMN_GPU_SYSTEMS".to_string());
        }
        if gpu_flags.is_some() {
            flags.push("-DMN_GPU".to_string());
        }
        // The runtime keeps the window's state and reads MIDNIGHT_WINDOW and
        // MIDNIGHT_GPU when the program has a window; renders frames
        // offscreen when MIDNIGHT_GPU_FLAGS is set; and shows the window
        // when MIDNIGHT_WINDOW_FLAGS is also set.
        if window {
            flags.push("-DMN_WINDOW".to_string());
        }
        if render {
            flags.push("-DMN_RENDER".to_string());
            // midnight_render_2d.c draws text with the font of
            // midnight_font.h.
            if text {
                flags.push("-DMN_TEXT".to_string());
            }
            // midnight_images.c embeds the declared images of
            // midnight_images.bin.
            if images.is_some() {
                flags.push("-DMN_IMAGES".to_string());
            }
            // midnight_render_2d.c paints gradients with the strict WGSL of
            // midnight_strict.h.
            if gradients {
                flags.push("-DMN_GRADIENTS".to_string());
            }
            // midnight_render_2d.c adds light with the decode table of
            // midnight_srgb.h and covers light draws with the strict WGSL.
            if light {
                flags.push("-DMN_LIGHT".to_string());
            }
        }
        if window_flags.is_some() {
            flags.push("-DMN_WINDOW_SHOW".to_string());
        }
        // The runtime reads MIDNIGHT_THREADS and splits loops when the pool
        // is built with it.
        if threads {
            flags.extend(words(&["-DMN_THREADS", "-pthread"]));
        }
        let variables: Vec<&String> = [&gpu_flags, &window_flags].into_iter().flatten().collect();
        let compile_flags = variables
            .iter()
            .flat_map(|flags| compile_words(flags))
            .collect();
        // Libraries come after the files that use them.
        let mut libraries = vec!["-lm".to_string()];
        for flags in variables {
            libraries.extend(flags.split_whitespace().map(str::to_string));
        }
        Plan {
            cc: flags_variable("MIDNIGHT_CC").unwrap_or_else(|| "cc".to_string()),
            flags,
            compile_flags,
            libraries,
            runtime,
            headers,
            text: render && text,
            gradients: render && gradients,
            light: render && light,
            images,
        }
    }

    /// The cache of this build, with the runtime's sources written into it;
    /// `None` when there is no cache or the C compiler can't be found.
    fn cached(&self) -> Option<Cached> {
        let cache = Cache::open()?;
        let identity = cache::compiler_identity(&self.cc)?;
        let font = font_header(FONT);
        let strict = strict_header();
        let srgb = crate::srgb::header();
        let mut parts: Vec<&[u8]> = vec![env!("CARGO_PKG_VERSION").as_bytes()];
        for (name, text) in RUNTIME {
            parts.extend([name.as_bytes(), text.as_bytes()]);
        }
        parts.push(font.as_bytes());
        parts.push(strict.as_bytes());
        parts.push(srgb.as_bytes());
        let runtime_key = cache::key(&parts);
        let sources = cache.sources(&runtime_key, |folder| {
            for (name, text) in RUNTIME {
                std::fs::write(folder.join(name), text)?;
            }
            std::fs::write(folder.join(FONT_HEADER), &font)?;
            std::fs::write(folder.join(STRICT_HEADER), &strict)?;
            std::fs::write(folder.join(SRGB_HEADER), &srgb)
        })?;
        // Flags of MIDNIGHT_CFLAGS may name files relative to the working
        // directory.
        let working = match std::env::var("MIDNIGHT_CFLAGS") {
            Ok(extra) if !extra.trim().is_empty() => std::env::current_dir().ok()?,
            _ => PathBuf::new(),
        };
        let context = cache::key(&[
            b"objects",
            runtime_key.as_bytes(),
            &identity,
            &cache::compiler_variables(),
            working.as_os_str().as_encoded_bytes(),
            self.flags.join("\0").as_bytes(),
            self.compile_flags.join("\0").as_bytes(),
        ]);
        Some(Cached {
            cache,
            context,
            sources,
        })
    }

    /// What names the executable `midnight run` builds of `c_source`.
    fn run_key(&self, cached: &Cached, c_source: &str) -> String {
        let (has_images, images): (&[u8], &[u8]) = match self.images {
            Some(bytes) => (b"images", bytes),
            None => (b"no images", b""),
        };
        cache::key(&[
            b"run",
            cached.context.as_bytes(),
            c_source.as_bytes(),
            has_images,
            images,
            self.runtime.join("\0").as_bytes(),
            self.libraries.join("\0").as_bytes(),
        ])
    }

    /// Writes into `dir` the runtime's files this build reads.
    fn write_runtime(&self, dir: &Path) -> Result<(), Message> {
        for name in self.headers.iter().chain(&self.runtime) {
            write_file(dir, name, runtime_text(name).as_bytes())?;
        }
        if self.text {
            write_file(dir, FONT_HEADER, font_header(FONT).as_bytes())?;
        }
        if self.gradients || self.light {
            write_file(dir, STRICT_HEADER, strict_header().as_bytes())?;
        }
        if self.light {
            write_file(dir, SRGB_HEADER, crate::srgb::header().as_bytes())?;
        }
        Ok(())
    }

    /// Compiles every file of the build, at once, into its object: the
    /// program's into `dir`, and the runtime's into the cache when there is
    /// one, or into `dir`. Returns the objects in link order.
    fn objects(
        &self,
        dir: &Path,
        c_source: &str,
        cached: Option<&Cached>,
    ) -> Result<Vec<PathBuf>, Message> {
        write_file(dir, "program.c", c_source.as_bytes())?;
        write_file(dir, "midnight_rt.h", RUNTIME_H.as_bytes())?;
        if cached.is_none() {
            self.write_runtime(dir)?;
        }
        let mut units = vec![Unit::Program("program.c")];
        units.extend(self.runtime.iter().copied().map(Unit::Runtime));
        if let Some(bytes) = self.images {
            let data: &[u8] = if bytes.is_empty() { &[0u8; 4] } else { bytes };
            write_file(dir, "midnight_images.c", IMAGES_C.as_bytes())?;
            write_file(dir, "midnight_images.bin", data)?;
            units.push(Unit::Program("midnight_images.c"));
        }
        let results = in_parallel(units, |unit| match (unit, cached) {
            (Unit::Runtime(name), Some(cached)) => {
                let key = cache::key(&[cached.context.as_bytes(), name.as_bytes()]);
                let source = cached.sources.join(name);
                match cached
                    .cache
                    .object(&key, |object| self.compile(&source, object))?
                {
                    Some(object) => Ok(object),
                    None => {
                        let object = dir.join(object_name(name));
                        self.compile(&source, &object).map(|()| object)
                    }
                }
            }
            (Unit::Program(name) | Unit::Runtime(name), _) => {
                let object = dir.join(object_name(name));
                self.compile(&dir.join(name), &object).map(|()| object)
            }
        });
        let mut objects = Vec::new();
        let mut failures = Vec::new();
        for result in results {
            match result {
                Ok(object) => objects.push(object),
                Err(failure) => failures.push(failure),
            }
        }
        if failures.is_empty() {
            Ok(objects)
        } else {
            Err(self.failed(dir, failures))
        }
    }

    /// Compiles `source` into `object`.
    fn compile(&self, source: &Path, object: &Path) -> Result<(), Failure> {
        let mut command = Command::new(&self.cc);
        command
            .args(&self.flags)
            .args(&self.compile_flags)
            .arg("-c")
            .arg(source)
            .arg("-o")
            .arg(object);
        run_compiler(command)
    }

    /// Links `objects` into the executable `out`.
    fn link(&self, dir: &Path, objects: &[PathBuf], out: &Path) -> Result<(), Message> {
        let mut command = Command::new(&self.cc);
        command
            .args(&self.flags)
            .arg("-o")
            .arg(out)
            .args(objects)
            .args(&self.libraries);
        run_compiler(command).map_err(|failure| self.failed(dir, vec![failure]))
    }

    /// The message of a build whose runs of the C compiler failed: the
    /// first that did not start, or else every one's output. A failure that
    /// keeps `dir` leaves in it the runtime's files beside the program.
    fn failed(&self, dir: &Path, failures: Vec<Failure>) -> Message {
        if let Some(error) = failures.iter().find_map(|failure| failure.error.clone()) {
            return Message::CCompiler {
                compiler: self.cc.clone(),
                status: None,
                output: String::new(),
                kept: None,
                error: Some(error),
            };
        }
        let _ = self.write_runtime(dir);
        let output: Vec<&str> = failures
            .iter()
            .map(|failure| failure.output.as_str())
            .filter(|output| !output.is_empty())
            .collect();
        Message::CCompiler {
            compiler: self.cc.clone(),
            status: failures[0].status,
            output: output.join("\n"),
            kept: Some(dir.join("program.c").display().to_string()),
            error: None,
        }
    }
}

/// Of a flags variable's words, those a compile takes: include folders and
/// macros (`-I`, `-isystem`, `-iquote`, `-idirafter`, `-D`, `-U`, `-F`).
fn compile_words(flags: &str) -> Vec<String> {
    const TAKES_NEXT: &[&str] = &["-I", "-isystem", "-iquote", "-idirafter", "-D", "-U", "-F"];
    let mut out = Vec::new();
    let mut words = flags.split_whitespace();
    while let Some(word) = words.next() {
        if TAKES_NEXT.contains(&word) {
            out.push(word.to_string());
            out.extend(words.next().map(str::to_string));
        } else if TAKES_NEXT.iter().any(|flag| word.starts_with(flag)) {
            out.push(word.to_string());
        }
    }
    out
}

/// The object a file compiles into.
fn object_name(name: &str) -> String {
    format!("{}.o", name.trim_end_matches(".c"))
}

/// Writes `bytes` to the file `name` of `dir`.
fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), Message> {
    std::fs::write(dir.join(name), bytes).map_err(|error| Message::CantWrite {
        file: dir.join(name).display().to_string(),
        error: error.to_string(),
    })
}

/// Runs the C compiler without `LD_LIBRARY_PATH` or `DYLD_LIBRARY_PATH`.
fn run_compiler(mut command: Command) -> Result<(), Failure> {
    command.env_remove("LD_LIBRARY_PATH");
    command.env_remove("DYLD_LIBRARY_PATH");
    let output = command.output().map_err(|error| Failure {
        status: None,
        output: String::new(),
        error: Some(error.to_string()),
    })?;
    if output.status.success() {
        return Ok(());
    }
    Err(Failure {
        status: Some(i32::from(exit_code(output.status))),
        output: String::from_utf8_lossy(&output.stderr)
            .trim_end()
            .to_string(),
        error: None,
    })
}

/// `work` done on every job, on as many threads as the machine has, with
/// the results in the order of the jobs.
fn in_parallel<T: Send, R: Send>(jobs: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |count| count.get())
        .min(jobs.len());
    let count = jobs.len();
    let queue = std::sync::Mutex::new(jobs.into_iter().enumerate());
    let results = std::sync::Mutex::new((0..count).map(|_| None).collect::<Vec<Option<R>>>());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let next = queue.lock().expect("the queue").next();
                    let Some((index, job)) = next else { break };
                    let result = work(job);
                    results.lock().expect("the results")[index] = Some(result);
                }
            });
        }
    });
    results
        .into_inner()
        .expect("the results")
        .into_iter()
        .map(|result| result.expect("every job ran"))
        .collect()
}

/// The text of `midnight_font.h` for the font file `font`: each glyph's
/// pixels as four words, and the glyph of each code point below 256.
fn font_header(font: &str) -> String {
    let mut codes: Vec<Option<u32>> = Vec::new();
    let mut bits: Vec<[u32; 4]> = Vec::new();
    let mut row = 12;
    for line in font.lines() {
        if line.starts_with("# ") {
            continue;
        }
        if let Some(hex) = line.strip_prefix("U+") {
            codes.push(u32::from_str_radix(hex, 16).ok());
            bits.push([0; 4]);
            row = 0;
        } else if line == "replacement" {
            codes.push(None);
            bits.push([0; 4]);
            row = 0;
        } else if row < 12 {
            let words = bits.last_mut().expect("a glyph line follows its name");
            for (column, pixel) in line.bytes().enumerate() {
                if pixel == b'#' {
                    words[row / 4] |= 1 << ((row % 4) * 6 + column);
                }
            }
            row += 1;
        }
    }
    let replacement = codes
        .iter()
        .position(Option::is_none)
        .expect("the font has a replacement glyph");
    let mut glyph_of = [replacement; 256];
    for (glyph, code) in codes.iter().enumerate() {
        if let Some(code) = code.filter(|code| *code < 256) {
            glyph_of[code as usize] = glyph;
        }
    }
    let mut out = String::from(
        "/*\n * The built-in font, made by midnight from runtime/font.txt, which says\n \
         * where it comes from. Glyph g is the words mn_font_bits[4 * g] to\n \
         * [4 * g + 3]: row r of its cell, 0 at the top, is the six bits from bit\n \
         * 6 * (r % 4) of word r / 4, column j, 0 at the left, at bit j; the fourth\n \
         * word is zero. mn_font_glyph[c] is the glyph of the code point c, the\n \
         * replacement where the font has none; the replacement is the glyph of\n \
         * every code point from 256 on.\n */\n\n",
    );
    out.push_str(&format!(
        "#define MN_FONT_GLYPHS {}\n#define MN_FONT_REPLACEMENT {replacement}\n\n",
        bits.len()
    ));
    out.push_str("static const uint32_t mn_font_bits[MN_FONT_GLYPHS * 4] = {\n");
    for (words, code) in bits.iter().zip(&codes) {
        let name = code.map_or("replacement".to_string(), |code| format!("U+{code:04X}"));
        out.push_str(&format!(
            "    0x{:06x}u, 0x{:06x}u, 0x{:06x}u, 0u, /* {name} */\n",
            words[0], words[1], words[2]
        ));
    }
    out.push_str("};\n\nstatic const uint8_t mn_font_glyph[256] = {\n");
    for chunk in glyph_of.chunks(16) {
        let entries: Vec<String> = chunk.iter().map(|glyph| glyph.to_string()).collect();
        out.push_str(&format!("    {},\n", entries.join(", ")));
    }
    out.push_str("};\n");
    out
}

fn make_build_dir() -> Result<PathBuf, Message> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    let base = std::env::temp_dir();
    for attempt in 0..100u32 {
        let dir = base.join(format!(
            "midnight-{}-{:08x}",
            std::process::id(),
            nanos.wrapping_add(attempt)
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(Message::BuildDirectory {
                    directory: base.display().to_string(),
                    error: Some(error.to_string()),
                });
            }
        }
    }
    Err(Message::BuildDirectory {
        directory: base.display().to_string(),
        error: None,
    })
}

/// The status to pass on: the program's own, or 128 plus the signal that
/// ended it.
fn exit_code(status: std::process::ExitStatus) -> u8 {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => code as u8,
        (None, Some(signal)) => 128u8.wrapping_add(signal as u8),
        (None, None) => 1,
    }
}
