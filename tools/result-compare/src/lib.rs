//! Compares two simulation runs: value change dumps signal by signal at
//! each time with four-state values, `$display` output as text under a
//! normalisation list, and exit status and `$finish` time. The rules are
//! written down in `docs/comparison.md`.

pub mod finish;
pub mod text;
pub mod value;
pub mod vcd;
pub mod waveform;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use finish::FinishTime;
use vcd::Dump;

pub const ASPECTS: [&str; 4] = ["waveform", "output text", "$finish time", "exit status"];

/// The two runs, each artifact as a pair (reference, actual). An artifact
/// that is `None` is not compared.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inputs {
    pub vcd: Option<(PathBuf, PathBuf)>,
    pub log: Option<(PathBuf, PathBuf)>,
    pub exit: Option<(i32, i32)>,
    pub waveform: waveform::Options,
    pub text: text::Options,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    pub aspect: &'static str,
    pub message: String,
}

/// A file that cannot be read or parsed: the comparison did not take
/// place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub waveform: Option<waveform::Summary>,
    pub lines: Option<usize>,
    pub finish: Option<[Option<FinishTime>; 2]>,
    pub exit: Option<(i32, i32)>,
    pub divergences: Vec<Divergence>,
}

impl Report {
    pub fn equal(&self) -> bool {
        self.divergences.is_empty()
    }
}

fn read(path: &Path) -> Result<String, Failure> {
    fs::read_to_string(path).map_err(|error| Failure {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

fn parse_dump(path: &Path) -> Result<Dump, Failure> {
    vcd::parse(&read(path)?).map_err(|error| Failure {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

fn quote(line: &Option<String>) -> String {
    line.as_ref()
        .map(|line| format!("{line:?}"))
        .unwrap_or_else(|| "the end of the log".to_string())
}

pub fn compare(inputs: &Inputs) -> Result<Report, Failure> {
    let mut report = Report::default();
    if let Some((reference_path, actual_path)) = &inputs.vcd {
        let reference = parse_dump(reference_path)?;
        let actual = parse_dump(actual_path)?;
        let timescale = reference.timescale;
        match waveform::compare(&reference, &actual, inputs.waveform) {
            Ok(summary) => report.waveform = Some(summary),
            Err(waveform::Divergence::SignalSet {
                only_in_reference,
                only_in_actual,
            }) => report.divergences.push(Divergence {
                aspect: "waveform",
                message: format!(
                    "signal set: only in the reference: {}; only in the actual: {}",
                    only_in_reference.join(", "),
                    only_in_actual.join(", ")
                ),
            }),
            Err(waveform::Divergence::Declaration {
                path,
                reference,
                actual,
            }) => report.divergences.push(Divergence {
                aspect: "waveform",
                message: format!(
                    "declaration: {path} is {reference} in the reference and {actual} in the actual"
                ),
            }),
            Err(waveform::Divergence::Value {
                time,
                path,
                reference,
                actual,
            }) => report.divergences.push(Divergence {
                aspect: "waveform",
                message: format!(
                    "{path} at time {}: reference {reference}, actual {actual}",
                    waveform::format_time(time, timescale)
                ),
            }),
        }
    }
    if let Some((reference_path, actual_path)) = &inputs.log {
        let reference = read(reference_path)?;
        let actual = read(actual_path)?;
        match text::compare(&reference, &actual, &inputs.text) {
            Ok(lines) => report.lines = Some(lines),
            Err(text::Divergence {
                line,
                reference,
                actual,
            }) => report.divergences.push(Divergence {
                aspect: "output text",
                message: format!(
                    "line {line}: reference {}, actual {}",
                    quote(&reference),
                    quote(&actual)
                ),
            }),
        }
        let finishes = [finish::from_log(&reference), finish::from_log(&actual)];
        if finishes.iter().any(Option::is_some) {
            let time = |finish: &Option<FinishTime>| {
                finish
                    .as_ref()
                    .map(|finish| (finish.femtoseconds, finish.slack))
            };
            let within_slack = |a: Option<(u128, u128)>, b: Option<(u128, u128)>| match (a, b) {
                (Some((x, tx)), Some((y, ty))) => x.abs_diff(y) <= tx + ty,
                _ => false,
            };
            if !within_slack(time(&finishes[0]), time(&finishes[1])) {
                let shown = |finish: &Option<FinishTime>| {
                    finish
                        .as_ref()
                        .map(|finish| finish.text.clone())
                        .unwrap_or_else(|| "not printed".to_string())
                };
                report.divergences.push(Divergence {
                    aspect: "$finish time",
                    message: format!(
                        "reference {}, actual {}",
                        shown(&finishes[0]),
                        shown(&finishes[1])
                    ),
                });
            }
            report.finish = Some(finishes);
        }
    }
    if let Some((reference, actual)) = inputs.exit {
        report.exit = Some((reference, actual));
        if reference != actual {
            report.divergences.push(Divergence {
                aspect: "exit status",
                message: format!("reference {reference}, actual {actual}"),
            });
        }
    }
    Ok(report)
}
