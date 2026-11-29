//! Turns generated C into an executable by invoking the C compiler.

use std::path::{Path, PathBuf};
use std::process::Command;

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
fn kept_dir(result: &Result<(), Message>) -> bool {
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
    let result = compile_in(&dir, c_source, out, debug, parts, format);
    if !kept_dir(&result) {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

/// Compiles into a temporary directory, runs the program with this
/// process's standard streams, and returns its exit status. The program
/// runs without `LD_LIBRARY_PATH` or `DYLD_LIBRARY_PATH`: it finds its
/// libraries through its runpaths. With `program_format`, it runs with
/// `MIDNIGHT_FORMAT=json`, or without the variable for text.
pub fn run(
    c_source: &str,
    debug: bool,
    parts: &Parts,
    format: Format,
    program_format: Option<Format>,
) -> Result<u8, Message> {
    let dir = make_build_dir()?;
    let exe = dir.join("program");
    let compiled = compile_in(&dir, c_source, &exe, debug, parts, format);
    if compiled.is_err() {
        if !kept_dir(&compiled) {
            let _ = std::fs::remove_dir_all(&dir);
        }
        compiled?;
    }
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
    let _ = std::fs::remove_dir_all(&dir);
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

fn compile_in(
    dir: &Path,
    c_source: &str,
    out: &Path,
    debug: bool,
    parts: &Parts,
    format: Format,
) -> Result<(), Message> {
    let Parts {
        gpu,
        threads,
        window,
        text,
        ref images,
        ordinary_trig,
    } = *parts;
    let write_bytes = |name: &str, bytes: &[u8]| {
        std::fs::write(dir.join(name), bytes).map_err(|error| Message::CantWrite {
            file: dir.join(name).display().to_string(),
            error: error.to_string(),
        })
    };
    let write = |name: &str, text: &str| write_bytes(name, text.as_bytes());
    write("program.c", c_source)?;
    write("midnight_rt.h", RUNTIME_H)?;
    write("midnight_internal.h", INTERNAL_H)?;
    write("midnight_rt.c", RUNTIME_C)?;
    write("midnight_drive.c", DRIVE_C)?;
    let (gpu_flags, render, window_flags) = part_flags(gpu, window, format);
    if gpu || window {
        write("midnight_gpu_host.c", GPU_HOST_C)?;
    }
    if gpu_flags.is_some() {
        write("midnight_gpu.h", GPU_H)?;
        write("midnight_gpu.c", GPU_C)?;
    }
    if window {
        write("midnight_window_state.c", WINDOW_STATE_C)?;
    }
    if render {
        write("midnight_png.c", PNG_C)?;
        write("midnight_render.h", RENDER_H)?;
        write("midnight_render.c", RENDER_C)?;
        write("midnight_render_2d.c", RENDER_2D_C)?;
        if text {
            write("midnight_font.h", &font_header(FONT))?;
        }
        if let Some(bytes) = images {
            let data: &[u8] = if bytes.is_empty() { &[0u8; 4] } else { bytes };
            write_bytes("midnight_images.bin", data)?;
        }
    }
    if window_flags.is_some() {
        write("midnight_window.h", WINDOW_H)?;
        write("midnight_window.c", WINDOW_C)?;
    }
    if threads {
        write("midnight_loops.c", LOOPS_C)?;
        write("midnight_pool.h", POOL_H)?;
        write("midnight_pool.c", POOL_C)?;
    }
    if ordinary_trig {
        write("midnight_trig.c", TRIG_C)?;
    }

    let cc = flags_variable("MIDNIGHT_CC").unwrap_or_else(|| "cc".to_string());
    let mut command = Command::new(&cc);
    command.env_remove("LD_LIBRARY_PATH");
    command.env_remove("DYLD_LIBRARY_PATH");
    command.arg("-std=c11");
    command.args(if debug { DEBUG_FLAGS } else { RELEASE_FLAGS });
    command.args(TARGET_FLAGS);
    command.args(MATH_FLAGS);
    if let Ok(extra) = std::env::var("MIDNIGHT_CFLAGS") {
        command.args(extra.split_whitespace());
    }
    // The runtime reads MIDNIGHT_GPU when the program has a GPU system, and
    // uses a device when midnight_gpu.c is built with it.
    if gpu {
        command.arg("-DMN_GPU_SYSTEMS");
    }
    if gpu_flags.is_some() {
        command.arg("-DMN_GPU");
    }
    // The runtime keeps the window's state and reads MIDNIGHT_WINDOW and
    // MIDNIGHT_GPU when the program has a window; renders frames offscreen
    // when MIDNIGHT_GPU_FLAGS is set; and shows the window when
    // MIDNIGHT_WINDOW_FLAGS is also set.
    if window {
        command.arg("-DMN_WINDOW");
    }
    if render {
        command.arg("-DMN_RENDER");
        // midnight_render_2d.c draws text with the font of midnight_font.h.
        if text {
            command.arg("-DMN_TEXT");
        }
        // midnight_render_2d.c reads declared images from midnight_images.bin.
        if images.is_some() {
            command.arg("-DMN_IMAGES");
        }
    }
    if window_flags.is_some() {
        command.arg("-DMN_WINDOW_SHOW");
    }
    // The runtime reads MIDNIGHT_THREADS and splits loops when the pool is
    // built with it.
    if threads {
        command.args(["-DMN_THREADS", "-pthread"]);
    }
    command
        .arg("-o")
        .arg(out)
        .arg(dir.join("program.c"))
        .arg(dir.join("midnight_rt.c"))
        .arg(dir.join("midnight_drive.c"));
    if gpu || window {
        command.arg(dir.join("midnight_gpu_host.c"));
    }
    if gpu_flags.is_some() {
        command.arg(dir.join("midnight_gpu.c"));
    }
    if window {
        command.arg(dir.join("midnight_window_state.c"));
    }
    if render {
        command.arg(dir.join("midnight_png.c"));
        command.arg(dir.join("midnight_render.c"));
        command.arg(dir.join("midnight_render_2d.c"));
    }
    if window_flags.is_some() {
        command.arg(dir.join("midnight_window.c"));
    }
    if threads {
        command.arg(dir.join("midnight_loops.c"));
        command.arg(dir.join("midnight_pool.c"));
    }
    if ordinary_trig {
        command.arg(dir.join("midnight_trig.c"));
    }
    command.arg("-lm");
    // Libraries come after the files that use them.
    for flags in [&gpu_flags, &window_flags].into_iter().flatten() {
        command.args(flags.split_whitespace());
    }

    let output = command.output().map_err(|error| Message::CCompiler {
        compiler: cc.clone(),
        status: None,
        output: String::new(),
        kept: None,
        error: Some(error.to_string()),
    })?;
    if output.status.success() {
        return Ok(());
    }
    Err(Message::CCompiler {
        compiler: cc,
        status: Some(i32::from(exit_code(output.status))),
        output: String::from_utf8_lossy(&output.stderr)
            .trim_end()
            .to_string(),
        kept: Some(dir.join("program.c").display().to_string()),
        error: None,
    })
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
