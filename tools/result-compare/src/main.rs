//! The `result-compare` command: compares two simulation runs and exits
//! non-zero naming the first divergence.

use std::path::PathBuf;
use std::process::ExitCode;

use result_compare::{text, vcd, Inputs};

const USAGE: &str = "\
usage: result-compare [options] --vcd <reference.vcd> <actual.vcd>
                     [--log <reference.log> <actual.log>] [--exit <reference> <actual>]
       result-compare --list <file.vcd>

Compares two simulation runs and exits non-zero naming the first divergence.

  --vcd <reference.vcd> <actual.vcd>  the value change dumps, compared signal by signal at
                                      each time with four-state values
  --log <reference.log> <actual.log>  the $display output, compared line by line under the
                                      normalisation list; the $finish time is read from both
                                      logs when the simulator prints it
  --exit <reference> <actual>         the exit statuses of the two runs
  --intersection                      compare only the signals both dumps declare, instead of
                                      requiring every signal of either dump in the other
  --known-start                       start comparing a signal once the reference holds a known
                                      bit in it: an all-x and z reference value is not compared
  --no-normalise                      compare the logs byte for byte
  --no-simulator-lines                keep the lines the simulators print themselves
  --ignore-line <text>                drop the log lines that contain <text> (repeatable)
  --replace <from>=<to>               replace <from> with <to> in every log line (repeatable)
  --all                               name every divergence, not only the first
  --list <file.vcd>                   list the signals and the time span of one dump
  --json                              print the report as JSON
  -h, --help                          print this help

Exit status: 0 when the runs compare equal, 1 when they diverge, 2 for a usage
error or a file that cannot be read or parsed. The comparison rules are in
docs/comparison.md.
";

const EQUAL: u8 = 0;
const DIVERGED: u8 = 1;
const USAGE_ERROR: u8 = 2;

struct Arguments {
    inputs: Inputs,
    all: bool,
    json: bool,
    list: Option<PathBuf>,
}

fn usage(message: &str) -> ExitCode {
    eprintln!("result-compare: {message}\n\n{USAGE}");
    ExitCode::from(USAGE_ERROR)
}

fn pair<I, T>(args: &mut I, flag: &str, what: &str) -> Result<Option<(T, T)>, String>
where
    I: Iterator<Item = String>,
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    let first = args
        .next()
        .ok_or_else(|| format!("{flag} takes two {what}"))?;
    let second = args
        .next()
        .ok_or_else(|| format!("{flag} takes two {what}"))?;
    let parse = |word: &String| {
        word.parse::<T>()
            .map_err(|error| format!("{flag}: `{word}` is not {what}: {error}"))
    };
    Ok(Some((parse(&first)?, parse(&second)?)))
}

fn parse_args(argv: Vec<String>) -> Result<Arguments, String> {
    let mut arguments = Arguments {
        inputs: Inputs::default(),
        all: false,
        json: false,
        list: None,
    };
    let mut args = argv.into_iter().skip(1);
    let mut extra = Vec::new();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                std::process::exit(i32::from(EQUAL));
            }
            "--vcd" => {
                arguments.inputs.vcd = pair::<_, PathBuf>(&mut args, "--vcd", "a path")?;
            }
            "--log" => {
                arguments.inputs.log = pair::<_, PathBuf>(&mut args, "--log", "a path")?;
            }
            "--exit" => arguments.inputs.exit = pair(&mut args, "--exit", "an exit status")?,
            "--intersection" => arguments.inputs.waveform.intersection = true,
            "--known-start" => arguments.inputs.waveform.known_start = true,
            "--no-normalise" => arguments.inputs.text.normalisations.clear(),
            "--no-simulator-lines" => {
                arguments
                    .inputs
                    .text
                    .normalisations
                    .retain(|normalisation| *normalisation != text::Normalisation::SimulatorLines);
            }
            "--ignore-line" => {
                let text = args
                    .next()
                    .ok_or_else(|| "--ignore-line takes a text".to_string())?;
                arguments.inputs.text.ignored.push(text);
            }
            "--replace" => {
                let words = args
                    .next()
                    .ok_or_else(|| "--replace takes <from>=<to>".to_string())?;
                let (from, to) = words
                    .split_once('=')
                    .ok_or_else(|| format!("--replace takes <from>=<to>, got `{words}`"))?;
                arguments
                    .inputs
                    .text
                    .replacements
                    .push((from.to_string(), to.to_string()));
            }
            "--all" => arguments.all = true,
            "--list" => {
                arguments.list = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| "--list takes a path".to_string())?,
                ));
            }
            "--json" => arguments.json = true,
            other => extra.push(other.to_string()),
        }
    }
    if arguments.list.is_some() {
        if !extra.is_empty() || arguments.inputs.vcd.is_some() || arguments.inputs.log.is_some() {
            return Err("--list takes one dump and nothing else".to_string());
        }
        return Ok(arguments);
    }
    if arguments.inputs.vcd.is_none() {
        return Err("nothing to compare: give --vcd".to_string());
    }
    if !extra.is_empty() {
        return Err(format!("unexpected argument `{}`", extra[0]));
    }
    Ok(arguments)
}

fn list(path: &PathBuf) -> Result<(), result_compare::Failure> {
    let text = std::fs::read_to_string(path).map_err(|error| result_compare::Failure {
        path: path.clone(),
        message: error.to_string(),
    })?;
    let dump = vcd::parse(&text).map_err(|error| result_compare::Failure {
        path: path.clone(),
        message: error.to_string(),
    })?;
    let width = dump
        .variables
        .iter()
        .map(|variable| variable.path.len())
        .max()
        .unwrap_or(0);
    for variable in &dump.variables {
        let kind = match variable.kind {
            vcd::VarKind::Bits => format!("{}", variable.width),
            vcd::VarKind::Real => "real".to_string(),
            vcd::VarKind::Text => "string".to_string(),
        };
        println!("{:<width$}  {}", variable.path, kind);
    }
    println!(
        "{} signals, timescale {}, time {} to {}",
        dump.variables.len(),
        dump.timescale.display(),
        dump.first_time().unwrap_or(0),
        dump.last_time().unwrap_or(0)
    );
    Ok(())
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len() + 2);
    for character in text.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            c if c.is_control() => escaped.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => escaped.push(c),
        }
    }
    escaped
}

fn json(report: &result_compare::Report) -> String {
    let mut out = String::from("{\"equal\": ");
    out.push_str(if report.equal() { "true" } else { "false" });
    if let Some(summary) = &report.waveform {
        let paths = |paths: &[String]| {
            paths
                .iter()
                .map(|path| format!("\"{}\"", escape(path)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let time = |time: &Option<u128>| {
            time.map(|time| time.to_string())
                .unwrap_or_else(|| "null".to_string())
        };
        out.push_str(&format!(
            ", \"waveform\": {{\"signals\": {}, \"time_steps\": {}, \"first_time_fs\": {}, \"last_time_fs\": {}, \"only_in_reference\": [{}], \"only_in_actual\": [{}]}}",
            summary.signals,
            summary.time_steps,
            time(&summary.first_time),
            time(&summary.last_time),
            paths(&summary.only_in_reference),
            paths(&summary.only_in_actual)
        ));
    }
    if let Some(lines) = report.lines {
        out.push_str(&format!(", \"lines\": {lines}"));
    }
    if let Some(finishes) = &report.finish {
        let shown = |finish: &Option<result_compare::finish::FinishTime>| {
            finish
                .as_ref()
                .map(|finish| format!("\"{}\"", escape(&finish.text)))
                .unwrap_or_else(|| "null".to_string())
        };
        out.push_str(&format!(
            ", \"finish\": [{}, {}]",
            shown(&finishes[0]),
            shown(&finishes[1])
        ));
    }
    if let Some((reference, actual)) = report.exit {
        out.push_str(&format!(", \"exit\": [{reference}, {actual}]"));
    }
    out.push_str(", \"divergences\": [");
    let divergences: Vec<String> = report
        .divergences
        .iter()
        .map(|divergence| {
            format!(
                "{{\"aspect\": \"{}\", \"message\": \"{}\"}}",
                escape(divergence.aspect),
                escape(&divergence.message)
            )
        })
        .collect();
    out.push_str(&divergences.join(", "));
    out.push_str("]}\n");
    out
}

fn prose(report: &result_compare::Report, all: bool) -> String {
    if !report.divergences.is_empty() {
        let shown: Vec<String> = report
            .divergences
            .iter()
            .take(if all { report.divergences.len() } else { 1 })
            .map(|divergence| format!("divergence: {}: {}", divergence.aspect, divergence.message))
            .collect();
        return shown.join("\n");
    }
    let mut parts = Vec::new();
    if let Some(summary) = &report.waveform {
        let timescale = summary
            .first_time
            .zip(summary.last_time)
            .map(|(first, last)| format!(" over {first} fs to {last} fs"))
            .unwrap_or_default();
        parts.push(format!(
            "{} signals over {} time steps{timescale}",
            summary.signals, summary.time_steps
        ));
    }
    if let Some(lines) = report.lines {
        parts.push(format!("{lines} log lines"));
    }
    if let Some(finishes) = &report.finish {
        let shown = |finish: &Option<result_compare::finish::FinishTime>| {
            finish
                .as_ref()
                .map(|finish| finish.text.clone())
                .unwrap_or_else(|| "not printed".to_string())
                .to_string()
        };
        parts.push(format!(
            "$finish at {} and {}",
            shown(&finishes[0]),
            shown(&finishes[1])
        ));
    }
    if let Some((reference, actual)) = report.exit {
        parts.push(format!("exit status {reference} and {actual}"));
    }
    format!("equal: {}", parts.join("; "))
}

fn main() -> ExitCode {
    let arguments = match parse_args(std::env::args().collect()) {
        Ok(arguments) => arguments,
        Err(message) => return usage(&message),
    };
    if let Some(path) = &arguments.list {
        return match list(path) {
            Ok(()) => ExitCode::from(EQUAL),
            Err(failure) => {
                eprintln!("result-compare: {failure}");
                ExitCode::from(USAGE_ERROR)
            }
        };
    }
    let report = match result_compare::compare(&arguments.inputs) {
        Ok(report) => report,
        Err(failure) => {
            eprintln!("result-compare: {failure}");
            return ExitCode::from(USAGE_ERROR);
        }
    };
    if arguments.json {
        print!("{}", json(&report));
    } else {
        println!("{}", prose(&report, arguments.all));
    }
    ExitCode::from(if report.equal() { EQUAL } else { DIVERGED })
}
