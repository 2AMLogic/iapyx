//! `iapyx-preproc`: preprocess Verilog and SystemVerilog files and write the
//! result, with every diagnostic pointing at the file, line and column it
//! came from.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use iapyx_preproc::{preprocess, Options};

const USAGE: &str = "\
iapyx-preproc: preprocess Verilog and SystemVerilog source

usage: iapyx-preproc [options] file...

options:
  -o, --output FILE       write the preprocessed text to FILE (default: stdout)
  -I, --include DIR       search DIR for `include files (repeatable)
  -D, --define NAME[=VALUE]  define a text macro before reading (repeatable)
      --dump-map FILE     write where every run of the output came from
  -h, --help              print this help

Exit status is 0 when no error was reported, 1 when one was, and 2 for a
usage error.
";

#[derive(Debug, Default)]
struct Arguments {
    output: Option<PathBuf>,
    includes: Vec<PathBuf>,
    defines: Vec<(String, String)>,
    dump_map: Option<PathBuf>,
    files: Vec<PathBuf>,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Arguments, String> {
    let mut parsed = Arguments::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut takes_value = |flag: &str| -> Result<String, String> {
            args.next().ok_or_else(|| format!("{flag} needs a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                std::process::exit(0);
            }
            "-o" | "--output" => parsed.output = Some(PathBuf::from(takes_value("-o")?)),
            "-I" | "--include" => parsed.includes.push(PathBuf::from(takes_value("-I")?)),
            "-D" | "--define" => parsed.defines.push(define(&takes_value("-D")?)),
            "--dump-map" => parsed.dump_map = Some(PathBuf::from(takes_value("--dump-map")?)),
            _ if arg.starts_with("-I") && arg.len() > 2 => {
                parsed.includes.push(PathBuf::from(&arg[2..]))
            }
            _ if arg.starts_with("-D") && arg.len() > 2 => parsed.defines.push(define(&arg[2..])),
            _ if arg.starts_with('-') && arg != "-" => return Err(format!("unknown option {arg}")),
            _ => parsed.files.push(PathBuf::from(arg)),
        }
    }
    if parsed.files.is_empty() {
        return Err("no file to preprocess".into());
    }
    Ok(parsed)
}

fn define(text: &str) -> (String, String) {
    match text.split_once('=') {
        Some((name, value)) => (name.to_owned(), value.to_owned()),
        None => (text.to_owned(), String::new()),
    }
}

/// The source map as text: one line per run of the output.
fn dump_map(result: &iapyx_preproc::Preprocessed) -> String {
    let mut out = String::new();
    let map = &result.map;
    for (range, origin) in map.segments() {
        let position = map.position(range.start).expect("a mapped byte");
        let _ = write!(out, "{:>8}..{:<8} {}", range.start, range.end, position);
        if let Some(expansion) = origin.expansion {
            let expansion = map.expansion(expansion);
            let _ = write!(out, "  in expansion of `{}`", expansion.name);
        }
        let _ = writeln!(out);
    }
    out
}

fn run() -> Result<ExitCode, String> {
    let arguments = parse(std::env::args().skip(1))?;
    let options = Options {
        include_paths: arguments.includes,
        defines: arguments.defines,
        ..Options::default()
    };
    let result = preprocess(&arguments.files, &options);
    let text = result.text.clone();
    for diagnostic in &result.diagnostics {
        eprintln!("{diagnostic}");
    }
    if let Some(path) = &arguments.output {
        std::fs::write(path, &text).map_err(|error| format!("{}: {error}", path.display()))?;
    } else {
        let mut stdout = io::stdout().lock();
        stdout
            .write_all(text.as_bytes())
            .and_then(|()| stdout.flush())
            .map_err(|error| format!("stdout: {error}"))?;
    }
    if let Some(path) = &arguments.dump_map {
        std::fs::write(path, dump_map(&result))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(if result.has_errors() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("iapyx-preproc: {message}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
