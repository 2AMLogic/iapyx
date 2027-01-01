//! `iapyx`: the front end over the files of a command line, read as one
//! design and stopped after the stage asked for. Every diagnostic points at
//! the file, line and column it came from, and the exit status tells a
//! design that is accepted from one that is rejected and from one that
//! waits on a construct iapyx does not read yet.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use iapyx::design::{Code, Diagnostic, Section, Severity, SourceUnit, Sources};
use iapyx::elab::{elaborate, SourceFile};
use iapyx_preproc::{preprocess, Options};
use iapyx_syntax::Language;

const USAGE: &str = "\
iapyx: run the front end over Verilog and SystemVerilog source

usage: iapyx [options] file...

The files are read in order as one design.

options:
  -I, --include DIR          search DIR for `include files (repeatable)
  -D, --define NAME[=VALUE]  define a text macro before reading (repeatable)
      --top MODULE           elaborate from MODULE (default: every module no
                             other module instantiates)
      --verilog              read the files as Verilog-2005 (default: IEEE 1800)
      --stop-after STAGE     the last stage to run: parsing or elaboration
                             (default: elaboration); simulation is not built
  -h, --help                 print this help

Exit status is 0 when no error was reported, 1 when one was and none is a
construct iapyx does not read yet, 3 when at least one error is such a
construct or the stage asked for is not built, and 2 for a usage error.
";

/// No error was reported.
const ACCEPTED: u8 = 0;
/// Errors, none of them a construct iapyx does not read yet.
const REJECTED: u8 = 1;
/// A command line that cannot be read.
const USAGE_ERROR: u8 = 2;
/// At least one error is a construct iapyx does not read yet, or the run
/// was asked for a stage that is not built. It is not 2, the status
/// `iapyx-preproc` gives a usage error too.
const UNSUPPORTED: u8 = 3;

/// The stage a run stops after, named as the conformance suite types its
/// tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    Parsing,
    /// The last stage there is while the kernel is planned.
    #[default]
    Elaboration,
    Simulation,
}

impl Stage {
    fn named(name: &str) -> Result<Stage, String> {
        match name {
            "parsing" => Ok(Stage::Parsing),
            "elaboration" => Ok(Stage::Elaboration),
            "simulation" => Ok(Stage::Simulation),
            _ => Err(format!("unknown stage {name}")),
        }
    }
}

#[derive(Debug, Default)]
struct Arguments {
    includes: Vec<PathBuf>,
    defines: Vec<(String, String)>,
    top: Option<String>,
    verilog: bool,
    stop_after: Stage,
    files: Vec<PathBuf>,
}

/// The command line read, or `None` when it asks for the help.
fn parse(args: impl IntoIterator<Item = String>) -> Result<Option<Arguments>, String> {
    let mut parsed = Arguments::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "-I" | "--include" => parsed.includes.push(PathBuf::from(value()?)),
            "-D" | "--define" => parsed.defines.push(define(&value()?)),
            "--top" => {
                if parsed.top.replace(value()?).is_some() {
                    return Err("--top is given twice".into());
                }
            }
            "--verilog" => parsed.verilog = true,
            "--stop-after" => parsed.stop_after = Stage::named(&value()?)?,
            _ if arg.starts_with("-I") && arg.len() > 2 => {
                parsed.includes.push(PathBuf::from(&arg[2..]))
            }
            _ if arg.starts_with("-D") && arg.len() > 2 => parsed.defines.push(define(&arg[2..])),
            _ if arg.starts_with('-') && arg != "-" => return Err(format!("unknown option {arg}")),
            _ => parsed.files.push(PathBuf::from(arg)),
        }
    }
    if parsed.files.is_empty() {
        return Err("no file to read".into());
    }
    Ok(Some(parsed))
}

fn define(text: &str) -> (String, String) {
    match text.split_once('=') {
        Some((name, value)) => (name.to_owned(), value.to_owned()),
        None => (text.to_owned(), String::new()),
    }
}

/// What the diagnostics of a stage amount to.
#[derive(Clone, Copy, Debug, Default)]
struct Found {
    errors: bool,
    /// At least one error is a construct iapyx does not read yet.
    unread: bool,
}

/// Prints the diagnostics sorted by position, in the order found for those
/// at one position, and says what they amount to. A construct that is not
/// read yet names its section after its message, as `[classes]`.
fn report(diagnostics: &[Diagnostic], sources: &Sources) -> Found {
    let mut order: Vec<&Diagnostic> = diagnostics.iter().collect();
    order.sort_by_key(|diagnostic| {
        diagnostic
            .loc
            .map_or((u32::MAX, u32::MAX, u32::MAX), |loc| {
                (loc.unit, loc.start, loc.end)
            })
    });
    let mut found = Found::default();
    for diagnostic in order {
        let error = diagnostic.severity == Severity::Error;
        let unread = diagnostic.code == Code::Unsupported;
        found.errors |= error;
        found.unread |= error && unread;
        match diagnostic.section {
            Some(section) if unread => {
                let mut tagged = diagnostic.clone();
                tagged.message = format!("{} [{}]", diagnostic.message, section.id());
                eprint!("{}", tagged.render(sources));
            }
            _ => eprint!("{}", diagnostic.render(sources)),
        }
    }
    found
}

/// Runs the front end and returns the exit status.
fn run(arguments: Arguments) -> u8 {
    if arguments.stop_after == Stage::Simulation {
        eprintln!(
            "iapyx: the simulation kernel is not built yet; a run stops after parsing or elaboration"
        );
        return UNSUPPORTED;
    }
    let options = Options {
        include_paths: arguments.includes,
        defines: arguments.defines,
        ..Options::default()
    };
    let preprocessed = preprocess(&arguments.files, &options);
    for diagnostic in &preprocessed.diagnostics {
        eprintln!("{diagnostic}");
    }
    let preprocessing_errors = preprocessed.has_errors();
    let language = if arguments.verilog {
        Language::Verilog2005
    } else {
        Language::SystemVerilog
    };
    let parse = language.parse(&preprocessed.text);
    let map = Arc::new(preprocessed.map);
    let unit = SourceUnit::preprocessed(Arc::from(preprocessed.text.as_str()), map.clone());
    let found = if arguments.stop_after == Stage::Parsing {
        let mut sources = Sources::new();
        let unit = sources.add(unit);
        let diagnostics: Vec<Diagnostic> = parse
            .diagnostics()
            .iter()
            .map(|found| Diagnostic::from_syntax(unit, found))
            .collect();
        report(&diagnostics, &sources)
    } else {
        let mut elaborated = elaborate(
            vec![SourceFile::with_source(parse, unit)],
            arguments.top.as_deref(),
        );
        // The preprocessor passes even malformed directives through. Keep
        // its diagnostic when elaboration diagnoses the same directive
        // again, matching original bytes even inside an included file.
        if preprocessing_errors {
            let reported: BTreeSet<_> = preprocessed
                .diagnostics
                .iter()
                .filter(|d| d.is_error())
                .filter_map(|d| d.primary.span)
                .map(|span| (span.file, span.start))
                .collect();
            elaborated.diagnostics.retain(|d| {
                d.code != Code::Syntax
                    || d.section != Some(Section::ImplicitNets)
                    || d.loc
                        .and_then(|loc| map.byte_span(loc.start as usize))
                        .is_none_or(|(_, span)| !reported.contains(&(span.file, span.start)))
            });
        }
        report(&elaborated.diagnostics, &elaborated.design.sources)
    };
    if found.unread {
        UNSUPPORTED
    } else if preprocessing_errors || found.errors {
        REJECTED
    } else {
        ACCEPTED
    }
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)) {
        Ok(Some(arguments)) => ExitCode::from(run(arguments)),
        Ok(None) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("iapyx: {message}\n\n{USAGE}");
            ExitCode::from(USAGE_ERROR)
        }
    }
}
