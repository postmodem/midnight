//! The `midnight` command.

mod assets;
mod ast;
mod cache;
mod check;
mod diag;
mod driver;
mod emit;
#[allow(dead_code)]
mod inflate;
mod json;
mod lexer;
mod loops;
mod parser;
mod path;
mod plan;
#[allow(dead_code)]
mod png;
mod session;
mod sha256;
mod source;
mod srgb;
mod tidy;
mod tir;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use json::{Format, Object};
use source::SourceMap;

const USAGE: &str = "\
Usage:
  midnight build FILE [-o OUT] [--debug]   compile to an executable
  midnight run FILE [--debug]              compile to a temporary directory and run
  midnight check FILE                      report errors without generating code
  midnight tidy FILE [--check]             fix redundant parentheses in place
  midnight plan FILE                       print the CPU-GPU transfers of one tick
  midnight loops FILE                      print where each loop runs
  midnight assets FILE [--write DIR [--scale N]]
                                           list declared images and sheets
  midnight emit-c FILE                     print the generated C
  midnight emit-wgsl FILE                  print the shader of every GPU block
  midnight session start FILE [--name NAME] [--debug] [--idle MINUTES]
                                           build FILE and hold it in a session
  midnight session stop [NAME]             end a session
  midnight session list                    list the sessions
  midnight drive [--session NAME] COMMAND...
                                           send commands to a session, or with
                                           `-` each line of standard input
  midnight --version | --help

Options of build, run, check, tidy, plan, loops, assets, session and drive:
  --format text|json   write diagnostics and output as text (the default) or
                       as JSON lines; `run --format json` and
                       `session start --format json` also set
                       MIDNIGHT_FORMAT=json for the program

Environment:
  MIDNIGHT_CC            the C compiler to use (default: cc)
  MIDNIGHT_CFLAGS        extra flags for the C compiler
  MIDNIGHT_GPU_FLAGS     flags that build and link the GPU runtime against
                         wgpu-native; without them GPU systems run on the CPU
  MIDNIGHT_WINDOW_FLAGS  flags that build and link the window runtime against
                         SDL 3; without them windows run only headless (while
                         MIDNIGHT_GPU_FLAGS still enables headless capture)
";

/// Exit status for a program with errors.
const FAILURE: u8 = 1;
/// Exit status for a usage error.
const USAGE_ERROR: u8 = 2;

struct Args {
    command: String,
    file: PathBuf,
    out: Option<PathBuf>,
    debug: bool,
    /// Inspect without writing, for `tidy`.
    check: bool,
    /// The format given with `--format`, if any.
    format: Option<Format>,
    /// The directory given with `--write`, for `assets`.
    write: Option<PathBuf>,
    /// The texel scale given with `--scale`, for `assets --write`.
    scale: Option<u32>,
}

impl Args {
    fn format(&self) -> Format {
        self.format.unwrap_or(Format::Text)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--help" | "-h") => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("--version" | "-V") => {
            println!("midnight {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("session" | "drive" | session::HOLDER) => {
            return match session::main(&args) {
                Ok(status) => ExitCode::from(status),
                Err(session::Usage(message)) => {
                    eprintln!("midnight: {message}\n\n{USAGE}");
                    ExitCode::from(USAGE_ERROR)
                }
            };
        }
        _ => {}
    }
    let args = match parse_args(&args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("midnight: {message}\n\n{USAGE}");
            return ExitCode::from(USAGE_ERROR);
        }
    };
    ExitCode::from(run(&args))
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut iter = args.iter();
    let command = iter.next().ok_or("no command given")?.clone();
    if !matches!(
        command.as_str(),
        "build" | "run" | "check" | "tidy" | "plan" | "loops" | "assets" | "emit-c" | "emit-wgsl"
    ) {
        return Err(format!("unknown command `{command}`"));
    }
    let mut file = None;
    let mut out = None;
    let mut debug = false;
    let mut check = false;
    let mut format = None;
    let mut write = None;
    let mut scale = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--debug" if matches!(command.as_str(), "build" | "run") => debug = true,
            "--check" if command == "tidy" => {
                if check {
                    return Err("`--check` is given twice".to_string());
                }
                check = true;
            }
            "-o" if command == "build" => {
                let path = iter.next().ok_or("`-o` needs a path")?;
                out = Some(PathBuf::from(path));
            }
            "--write" if command == "assets" => {
                if write.is_some() {
                    return Err("`--write` is given twice".to_string());
                }
                let dir = iter.next().ok_or("`--write` needs a directory")?;
                write = Some(PathBuf::from(dir));
            }
            "--scale" if command == "assets" => {
                if scale.is_some() {
                    return Err("`--scale` is given twice".to_string());
                }
                let value = iter
                    .next()
                    .ok_or("`--scale` needs a whole number from 1 to 64")?;
                let parsed = if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
                    value.parse::<u32>().ok().filter(|n| (1..=64).contains(n))
                } else {
                    None
                };
                scale = Some(parsed.ok_or_else(|| {
                    format!("`--scale` takes a whole number from 1 to 64, not `{value}`")
                })?);
            }
            "--format"
                if matches!(
                    command.as_str(),
                    "build" | "run" | "check" | "tidy" | "plan" | "loops" | "assets"
                ) =>
            {
                if format.is_some() {
                    return Err("`--format` is given twice".to_string());
                }
                format = Some(match iter.next().map(String::as_str) {
                    Some("text") => Format::Text,
                    Some("json") => Format::Json,
                    Some(other) => {
                        return Err(format!("`--format` takes `text` or `json`, not `{other}`"));
                    }
                    None => return Err("`--format` needs `text` or `json`".to_string()),
                });
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option `{flag}` for `{command}`"));
            }
            path if file.is_none() => file = Some(PathBuf::from(path)),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
    }
    if scale.is_some() && write.is_none() {
        return Err("`--scale` requires `--write`".to_string());
    }
    let file = file.ok_or(format!("`{command}` needs a file"))?;
    Ok(Args {
        command,
        file,
        out,
        debug,
        check,
        format,
        write,
        scale,
    })
}

fn run(args: &Args) -> u8 {
    let format = args.format();
    let json = format == Format::Json;
    if args.command == "tidy" {
        return tidy::run(&args.file, args.check, format);
    }
    if matches!(args.command.as_str(), "plan" | "loops" | "assets") {
        if json {
            print!("{}", json::first_line());
        }
        let Some((program, sources)) = check_file(&args.file, format, json) else {
            return FAILURE;
        };
        if args.command == "assets"
            && let Some(dir) = &args.write
            && let Err(error) = assets::write_images(&program, dir, args.scale.unwrap_or(1))
        {
            if json {
                eprint!("{}", json::first_line());
                let message = driver::Message::CantWrite {
                    file: dir.display().to_string(),
                    error,
                };
                eprint!("{}", message.render(Format::Json));
            } else {
                eprintln!("midnight: {error}");
            }
            return FAILURE;
        }
        let out = match (args.command.as_str(), format) {
            ("plan", Format::Text) => plan::render(&plan::plan(&program)),
            ("plan", Format::Json) => plan::render_json(&plan::plan(&program)),
            ("loops", Format::Text) => loops::render(&program, &sources),
            ("loops", Format::Json) => loops::render_json(&program, &sources),
            ("assets", Format::Text) => assets::format_text(&program, &sources),
            ("assets", Format::Json) => assets::format_json(&program, &sources),
            _ => unreachable!(),
        };
        print!("{out}");
        return 0;
    }
    if args.command == "emit-wgsl" {
        let Some((program, sources)) = check_file(&args.file, format, false) else {
            return FAILURE;
        };
        print!("{}", emit::emit_wgsl(&program, &sources));
        return 0;
    }
    if json {
        eprint!("{}", json::first_line());
    }
    let Some((c_source, parts)) = compile(&args.file, args.command == "check", format) else {
        return FAILURE;
    };
    let result = match args.command.as_str() {
        "check" => Ok(0),
        "emit-c" => {
            print!("{c_source}");
            Ok(0)
        }
        "build" => {
            let out = args
                .out
                .clone()
                .unwrap_or_else(|| default_output(&args.file));
            if args.out.is_none() && same_path(&args.file, &out) {
                Err(driver::Message::CantWrite {
                    file: out.display().to_string(),
                    error: "default output would overwrite the source file; pass `-o OUT`"
                        .to_string(),
                })
            } else {
                driver::build(&c_source, &out, args.debug, &parts, format).map(|()| 0)
            }
        }
        "run" => driver::run(&c_source, args.debug, &parts, format, args.format),
        _ => unreachable!(),
    };
    match result {
        Ok(status) => status,
        Err(message) => {
            eprint!("{}", message.render(format));
            FAILURE
        }
    }
}

/// Runs the front end and, unless `check_only`, the emitter. Returns the
/// generated C and what the program needs of the runtime. Prints
/// diagnostics and returns `None` when the program has errors.
fn compile(path: &Path, check_only: bool, format: Format) -> Option<(String, driver::Parts)> {
    let (program, sources) = check_file(path, format, false)?;
    if check_only {
        return Some((String::new(), driver::Parts::default()));
    }
    let images = program.capabilities.images.then(|| {
        let total: usize = program.images.iter().map(|decl| decl.rgba.len()).sum();
        if total == 0 {
            return vec![0u8; 4];
        }
        let mut bytes = Vec::with_capacity(total);
        for decl in &program.images {
            bytes.extend_from_slice(&decl.rgba);
        }
        bytes
    });
    let parts = driver::Parts {
        gpu: program.capabilities.gpu,
        threads: program.capabilities.threads,
        window: program.capabilities.window,
        text: program.capabilities.text,
        images,
        gradients: program.capabilities.gradients,
        light: program.capabilities.light,
        ordinary_trig: program.capabilities.ordinary_trig,
    };
    Some((emit::emit(&program, &sources), parts))
}

/// Runs the front end. Prints diagnostics in `format` and returns `None`
/// when the program has errors. With `first_line`, a JSON form's first
/// line goes before them on standard error.
fn check_file(path: &Path, format: Format, first_line: bool) -> Option<(tir::Program, SourceMap)> {
    let say = |text: String| {
        if first_line {
            eprint!("{}", json::first_line());
        }
        eprint!("{text}");
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            let name = path.to_string_lossy();
            say(match format {
                Format::Text => format!("midnight: can't read `{name}`: {error}\n"),
                Format::Json => {
                    let mut line = Object::new("cant_read");
                    line.str("file", &name).str("message", &error.to_string());
                    line.line()
                }
            });
            return None;
        }
    };
    let mut sources = SourceMap::new();
    let root = sources.add(path.to_string_lossy().into_owned(), path.to_owned(), text);
    let program = source::load(&mut sources, root)
        .and_then(|program| check::check(&program, &sources))
        .map_err(|diagnostics| {
            say(match format {
                Format::Text => {
                    let color = std::io::stderr().is_terminal();
                    diag::render(&sources, &diagnostics, color)
                }
                Format::Json => diag::render_json(&sources, &diagnostics),
            });
        })
        .ok()?;
    Some((program, sources))
}

/// The root file's name without its extension, in the current directory.
fn default_output(file: &Path) -> PathBuf {
    PathBuf::from(file.file_stem().unwrap_or(file.as_os_str()))
}

/// Whether `a` and `b` name the same existing file.
fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(words: &[&str]) -> Result<Args, String> {
        let args: Vec<String> = words.iter().map(|s| (*s).to_string()).collect();
        parse_args(&args)
    }

    #[test]
    fn assets_cli_options() {
        let a = parse(&["assets", "moths.12am"]).unwrap();
        assert_eq!(a.command, "assets");
        assert_eq!(a.file, PathBuf::from("moths.12am"));
        assert_eq!(a.write, None);
        assert_eq!(a.scale, None);
        assert_eq!(a.format, None);

        let a = parse(&[
            "assets",
            "moths.12am",
            "--format",
            "json",
            "--write",
            "out",
            "--scale",
            "4",
        ])
        .unwrap();
        assert_eq!(a.format, Some(Format::Json));
        assert_eq!(a.write, Some(PathBuf::from("out")));
        assert_eq!(a.scale, Some(4));

        // --scale without --write is a usage error.
        assert!(parse(&["assets", "moths.12am", "--scale", "2"]).is_err());
        // --scale range is 1..=64.
        assert!(parse(&["assets", "moths.12am", "--write", "out", "--scale", "0"]).is_err());
        assert!(parse(&["assets", "moths.12am", "--write", "out", "--scale", "65"]).is_err());
        assert!(parse(&["assets", "moths.12am", "--write", "out", "--scale", "-1"]).is_err());
        assert!(parse(&["assets", "moths.12am", "--write", "out", "--scale", "+2"]).is_err());
        assert!(parse(&["assets", "moths.12am", "--write", "out", "--scale", "1"]).is_ok());
        assert!(parse(&["assets", "moths.12am", "--write", "out", "--scale", "64"]).is_ok());
        // --write and --scale are rejected on other commands.
        assert!(parse(&["check", "moths.12am", "--write", "out"]).is_err());
        assert!(parse(&["build", "moths.12am", "--scale", "2"]).is_err());
    }

    #[test]
    fn tidy_cli_options() {
        let a = parse(&["tidy", "move.12am"]).unwrap();
        assert_eq!(a.command, "tidy");
        assert_eq!(a.file, PathBuf::from("move.12am"));
        assert!(!a.check);
        assert_eq!(a.format, None);

        let a = parse(&["tidy", "move.12am", "--check"]).unwrap();
        assert!(a.check);
        assert_eq!(a.format, None);

        let a = parse(&["tidy", "--check", "move.12am", "--format", "json"]).unwrap();
        assert!(a.check);
        assert_eq!(a.format, Some(Format::Json));

        let a = parse(&["tidy", "move.12am", "--format", "text"]).unwrap();
        assert!(!a.check);
        assert_eq!(a.format, Some(Format::Text));

        // Duplicate flags, wrong command, missing or extra arguments, unknown flags.
        assert!(parse(&["tidy", "move.12am", "--check", "--check"]).is_err());
        assert!(parse(&["tidy", "move.12am", "--format", "json", "--format", "text"]).is_err());
        assert!(parse(&["check", "move.12am", "--check"]).is_err());
        assert!(parse(&["tidy"]).is_err());
        assert!(parse(&["tidy", "a.12am", "b.12am"]).is_err());
        assert!(parse(&["tidy", "a.12am", "--unknown"]).is_err());
    }
}
