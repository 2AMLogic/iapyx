//! Conformance of elaboration against the pinned suite and both references.
//!
//! The suite that `tools/conformance` runs (`tools/conformance/README.md`)
//! types some of its tests `elaboration`. The selection is the runner's own:
//! what `tools/conformance/conformance list --type elaboration` prints with
//! the clause tags of [`TAGS`], the constants of IEEE 1800 §6.20.2 to §6.20.6
//! and the constant functions of §13.4.3. Each selected test is elaborated
//! here through the entry point of `iapyx::elab`, in-process, and through both
//! pinned references in the modes that stop before simulation: Icarus Verilog
//! compiles the test and no `vvp` runs it, Verilator reads it with
//! `--lint-only` and builds no model. What each of the three did is a
//! [`State`], and it must be the state the test's row records in
//! `docs/elaboration-conformance.md`: that table is the baseline, its header
//! names the pinned versions, and a moved pin that changes the selection or an
//! outcome fails here until the record is made again.
//!
//! A test the suite expects to be rejected is met only by `rejected`: a tool
//! that reports a construct unsupported, refuses the text, times out or
//! crashes has not found the error. A test iapyx reports `unsupported` or
//! `rejected` names iapyx's first diagnostic, which the run shows at its source
//! location, and the words the coverage table (`docs/elaboration-coverage.md`)
//! uses for the construct that is not elaborated.
//!
//! The runner fetches the pinned suite on a cold cache. An unavailable suite
//! or a missing or mismatched reference skips the test. The `pinned-oracles`
//! CI job sets `IAPYX_REQUIRE_ORACLES` to make these conditions failures.

mod common;

use std::env;
use std::fs::{self, File};
use std::io::Read;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use common::{code_tables, Table};
use iapyx::design::{Code, Diagnostic, Severity};
use iapyx::elab::{elaborate, SourceFile};
use iapyx_syntax::Language;
#[cfg(unix)]
use rustix::process::{kill_process_group, Pid, Signal};

#[path = "../../tools/oracle/pin.rs"]
mod oracle_pin;

const DOC: &str = "../docs/elaboration-conformance.md";
const COVERAGE: &str = "../docs/elaboration-coverage.md";
/// The clause tags of the selection, with `--type elaboration`: IEEE 1800
/// §6.20.2 value parameters, §6.20.3 type parameters, §6.20.4 local
/// parameters, §6.20.5 specify parameters, §6.20.6 const constants and
/// §13.4.3 constant functions.
const TAGS: [&str; 6] = ["6.20.2", "6.20.3", "6.20.4", "6.20.5", "6.20.6", "13.4.3"];
const TOOLS: [&str; 3] = ["iapyx", "Icarus Verilog", "Verilator"];
/// The record's mark for a cell that does not apply.
const NONE: &str = "—";
/// The time limit of one run of a reference.
const LIMIT: Duration = Duration::from_secs(120);
/// The most output to read from a single reference run.
const OUTPUT_LIMIT: u64 = 1024 * 1024;

/// What a tool did with a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Accepted it.
    Elaborated,
    /// Refused it at elaboration, with an error about the design's meaning.
    Rejected,
    /// Named a construct it does not support.
    Unsupported,
    /// Failed while preprocessing or parsing the test.
    NotParsed,
    /// Exceeded the time limit.
    TimedOut,
    /// A signal, internal error or another failure of the tool itself.
    Crashed,
}

impl State {
    const ALL: [State; 6] = [
        State::Elaborated,
        State::Rejected,
        State::Unsupported,
        State::NotParsed,
        State::TimedOut,
        State::Crashed,
    ];

    fn word(self) -> &'static str {
        match self {
            State::Elaborated => "elaborated",
            State::Rejected => "rejected",
            State::Unsupported => "unsupported",
            State::NotParsed => "not parsed",
            State::TimedOut => "timeout",
            State::Crashed => "crashed",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.word() == word)
    }

    /// How many tests hold the state, for the record's sentence; `None` when
    /// none does.
    fn part(self, count: usize) -> Option<String> {
        (count > 0).then(|| match self {
            State::Elaborated => format!("elaborates {count}"),
            State::Rejected => format!("rejects {count}"),
            State::Unsupported => format!("reports {count} as unsupported"),
            State::NotParsed => format!("does not parse {count}"),
            State::TimedOut => format!("times out on {count}"),
            State::Crashed => format!("crashes on {count}"),
        })
    }

    /// The counts of the states, in the order of [`State::ALL`], as one
    /// sentence: `elaborates 15 and rejects 1`.
    fn sentence(counts: [usize; 6]) -> String {
        let parts: Vec<String> = Self::ALL
            .iter()
            .zip(counts)
            .filter_map(|(state, count)| state.part(count))
            .collect();
        let Some((last, first)) = parts.split_last() else {
            return "does nothing".to_owned();
        };
        if first.is_empty() {
            last.clone()
        } else if let [one] = first {
            format!("{one} and {last}")
        } else {
            format!("{}, and {last}", first.join(", "))
        }
    }
}

/// What the suite expects a simulator to do with a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    Accept,
    Reject,
}

impl Expect {
    /// The word of the record's `Expects` cell.
    fn from_record_word(word: &str) -> Option<Self> {
        match word {
            "accept" => Some(Self::Accept),
            "reject" => Some(Self::Reject),
            _ => None,
        }
    }

    /// The word `list` prints for the expectation, read by the runner from
    /// the test's `:should_fail_because:` line.
    fn from_runner_word(word: &str) -> Option<Self> {
        match word {
            "pass" => Some(Self::Accept),
            "fail" => Some(Self::Reject),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Reject => "reject",
        }
    }

    /// Whether a state is what the expectation asks of the tool. An expected
    /// rejection is met by a rejection and by nothing else.
    fn met_by(self, state: State) -> bool {
        matches!(
            (self, state),
            (Self::Accept, State::Elaborated) | (Self::Reject, State::Rejected)
        )
    }
}

/// What a tool did, with what it printed.
struct Observation {
    state: State,
    evidence: String,
}

/// One test of the selection, with what the runner gives a simulator for it:
/// the metadata lines the suite documents, read as its `make_test` reads them.
struct Test {
    /// The test's path under the suite's `tests/`.
    path: String,
    /// The runner's expectation, `pass` or `fail`.
    expected: String,
    /// Each file of the test and its path under `tests/`.
    files: Vec<(PathBuf, String)>,
    incdirs: Vec<PathBuf>,
    defines: Vec<String>,
    /// The top module: the test's `:top_module:`, else a module named `top`,
    /// else the first module.
    top: String,
    icarus_flags: Vec<String>,
    verilator_flags: Vec<String>,
}

/// How a run of a reference ended: its exit status, `None` when a signal
/// ended it, with up to `OUTPUT_LIMIT` bytes of output.
struct Ran {
    status: Option<i32>,
    output: String,
    timed_out: bool,
    output_truncated: bool,
}

/// A row of the record.
struct Row {
    path: String,
    expects: Expect,
    /// iapyx, Icarus Verilog and Verilator.
    states: [State; 3],
    /// iapyx's first diagnostic, without its location; empty when none is
    /// recorded.
    diagnostic: String,
    /// The words of the coverage table for the construct not elaborated.
    coverage: String,
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(relative: &str) -> String {
    let path = crate_dir().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{relative}: {error}"))
}

/// The suite's `:key: value` lines of a text, the first of each key, as the
/// runner's `read_metadata` keeps them.
fn metadata(text: &str) -> Vec<(String, String)> {
    let mut meta: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some((key, value)) = trimmed
            .strip_prefix(':')
            .and_then(|rest| rest.split_once(':'))
        else {
            continue;
        };
        if key.is_empty()
            || !key.chars().all(|character| {
                character.is_ascii_alphabetic() || character == '_' || character == '-'
            })
        {
            continue;
        }
        if !meta.iter().any(|(seen, _)| seen == key) {
            meta.push((key.to_owned(), value.trim().to_owned()));
        }
    }
    meta
}

/// The value of a metadata key.
fn value<'a>(meta: &'a [(String, String)], key: &str) -> Option<&'a str> {
    meta.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// The text without its comments, a line break kept where one was.
fn strip_comments(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '/' if chars.peek() == Some(&'/') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        clean.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut previous = ' ';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    if next == '\n' {
                        clean.push('\n');
                    }
                    previous = next;
                }
            }
            _ => clean.push(character),
        }
    }
    clean
}

/// The top module the runner guesses for a text (`guess_top`): a module named
/// `top`, else the first module declared.
fn guess_top(text: &str) -> Option<String> {
    let is_name =
        |character: char| character.is_ascii_alphanumeric() || character == '_' || character == '$';
    let mut names = Vec::new();
    for line in strip_comments(text).lines() {
        let rest = line.trim_start();
        for keyword in ["macromodule", "module"] {
            if let Some(after) = rest.strip_prefix(keyword) {
                if let Some(after) = after.strip_prefix(char::is_whitespace) {
                    let name: String = after
                        .chars()
                        .take_while(|character| is_name(*character))
                        .collect();
                    if !name.is_empty() {
                        names.push(name);
                    }
                }
                break;
            }
        }
    }
    names
        .iter()
        .find(|name| name.as_str() == "top")
        .or_else(|| names.first())
        .cloned()
}

fn make_test(tests: &Path, path: &str, expected: &str) -> Test {
    let shown = |file: &Path| {
        file.strip_prefix(tests)
            .unwrap_or(file)
            .to_string_lossy()
            .into_owned()
    };
    let file = tests.join(path);
    let text = fs::read_to_string(&file)
        .unwrap_or_else(|error| panic!("read {}: {error}", file.display()));
    let meta = metadata(&text);
    let list = |key: &str| -> Vec<String> {
        value(&meta, key)
            .map(|value| value.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default()
    };
    let names = list("files");
    let directories = list("incdirs");
    Test {
        path: path.to_owned(),
        expected: expected.to_owned(),
        files: if names.is_empty() {
            vec![(file.clone(), path.to_owned())]
        } else {
            names
                .iter()
                .map(|name| {
                    let file = tests.join(name);
                    (file.clone(), shown(&file))
                })
                .collect()
        },
        incdirs: if directories.is_empty() {
            vec![file.parent().expect("the test's directory").to_path_buf()]
        } else {
            directories.iter().map(|name| tests.join(name)).collect()
        },
        defines: list("defines"),
        top: value(&meta, "top_module")
            .filter(|top| !top.is_empty())
            .map(str::to_owned)
            .or_else(|| guess_top(&text))
            .unwrap_or_else(|| "top".to_owned()),
        icarus_flags: list("runner_iverilog_flags"),
        verilator_flags: list("runner_verilator_flags"),
    }
}

/// The conformance runner, `tools/conformance/conformance`.
fn runner() -> PathBuf {
    crate_dir().join("../tools/conformance/conformance")
}

/// Find the pinned suite, fetching it through the runner when uncached.
fn suite_dir() -> Option<PathBuf> {
    let output = Command::new("python3")
        .arg(runner())
        .arg("path")
        .output()
        .ok()?;
    let path = String::from_utf8(output.stdout).ok()?;
    let path = path.trim();
    (!path.is_empty() && Path::new(path).is_dir()).then(|| PathBuf::from(path))
}

/// The selected tests, in the runner's path order.
fn selection(suite: &Path) -> Vec<Test> {
    let output = Command::new("python3")
        .arg(runner())
        .args(["list", "--type", "elaboration"])
        .args(TAGS.iter().flat_map(|tag| ["--tag", tag]))
        .output()
        .unwrap_or_else(|error| panic!("run the conformance runner: {error}"));
    assert!(
        output.status.success(),
        "the conformance runner did not list the selection: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tests = suite.join("tests");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let path = fields.next()?;
            let expected = fields.nth(2)?;
            Some(make_test(&tests, path, expected))
        })
        .collect()
}

/// The version a reference prints, read as `tools/oracle/pin.rs` reads it.
fn reported_version(name: &str, stdout: &str) -> Option<String> {
    let label = match name {
        "iverilog" => "Icarus Verilog version ",
        _ => "Verilator ",
    };
    let at = stdout.find(label)? + label.len();
    stdout[at..].split_whitespace().next().map(str::to_owned)
}

/// A reference: the binary its variable names, else the first one on `PATH`,
/// when it reports the version `tools/oracle/pins.toml` pins: the record
/// holds for that version and no other. `None` when it cannot be run or
/// reports another version, which fails the test with `IAPYX_REQUIRE_ORACLES`
/// set and skips it otherwise.
fn oracle(name: &str, version_flag: &str, variable: &str) -> Option<PathBuf> {
    let program = env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(name));
    let output = Command::new(&program).arg(version_flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let reported = reported_version(name, &String::from_utf8_lossy(&output.stdout));
    let pinned = oracle_pin::pinned_version(name);
    if reported.as_deref() != Some(pinned.as_str()) {
        if env::var_os("IAPYX_REQUIRE_ORACLES").is_some() {
            oracle_pin::check_pin(name, program.as_os_str());
        }
        eprintln!("skipping {name}: it reports {reported:?}, not the pinned {pinned}");
        return None;
    }
    Some(program)
}

/// Run a reference for at most `limit` and kill its process group on timeout
/// where supported. A file captures both streams so output collection never
/// has to wait for a descendant to close an inherited descriptor.
fn run_bounded(command: &mut Command, limit: Duration, output_path: &Path) -> Ran {
    let output = File::create(output_path).expect("create the tool's output file");
    let stderr = output
        .try_clone()
        .expect("duplicate the tool's output file");
    #[cfg(unix)]
    command.process_group(0);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(stderr)
        .spawn()
        .unwrap_or_else(|error| panic!("run {command:?}: {error}"));

    let deadline = Instant::now() + limit;
    let (status, timed_out) = loop {
        if let Some(status) = child
            .try_wait()
            .unwrap_or_else(|error| panic!("wait for {command:?}: {error}"))
        {
            break (status, false);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            #[cfg(unix)]
            let group_killed = kill_process_group(Pid::from_child(&child), Signal::KILL).is_ok();
            #[cfg(not(unix))]
            let group_killed = false;
            if !group_killed {
                child.kill().expect("kill the tool");
            }
            break (child.wait().expect("reap the tool"), true);
        }
        thread::sleep(remaining.min(Duration::from_millis(20)));
    };

    let output = File::open(output_path).expect("open the tool's output file");
    let size = output
        .metadata()
        .expect("stat the tool's output file")
        .len();
    let mut captured = Vec::new();
    output
        .take(size.min(OUTPUT_LIMIT))
        .read_to_end(&mut captured)
        .expect("read the tool's output file");
    let output_truncated = size > OUTPUT_LIMIT;
    let mut output = String::from_utf8_lossy(&captured).into_owned();
    if output_truncated {
        output.push_str("\n[oracle output truncated]");
    }
    Ran {
        status: status.code(),
        output,
        timed_out,
        output_truncated,
    }
}

/// Use the strongest evidence of failure first. Rejection requires a
/// diagnostic specific to elaboration. An unclassified failure earns no credit.
fn reference_state(ran: &Ran, names: [&dyn Fn(&str) -> bool; 4]) -> State {
    if ran.timed_out {
        return State::TimedOut;
    }
    let Some(code) = ran.status else {
        return State::Crashed;
    };
    if code == 0 {
        return State::Elaborated;
    }
    // Shells and drivers report failed execs as 126/127 and signals as
    // 128 + signal. Incomplete logs cannot establish the cause of failure.
    if !(1..126).contains(&code) || ran.output_truncated {
        return State::Crashed;
    }
    for (state, matches) in [
        (State::Crashed, names[0]),
        (State::NotParsed, names[1]),
        (State::Unsupported, names[2]),
        (State::Rejected, names[3]),
    ] {
        if ran.output.lines().any(matches) {
            return state;
        }
    }
    State::Crashed
}

/// Remove a trailing source line or column number.
fn before_source_number(text: &str) -> Option<&str> {
    let (before, number) = text.rsplit_once(':')?;
    (!before.is_empty() && !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(before)
}

fn icarus_error(line: &str) -> Option<&str> {
    let (location, message) = line.split_once(": error: ")?;
    before_source_number(location)?;
    Some(message)
}

fn icarus_state(ran: &Ran) -> State {
    reference_state(
        ran,
        [
            &|line| {
                line.contains("internal error")
                    || line.starts_with("Segmentation fault")
                    || line.starts_with("Aborted")
                    || line.starts_with("Killed")
                    || (line.starts_with("sh: ")
                        && (line.ends_with(": not found") || line.ends_with(": Permission denied")))
            },
            &|line| {
                line.ends_with("syntax error")
                    || line.starts_with("Preprocessor failed with ")
                    || icarus_error(line)
                        .is_some_and(|message| message.starts_with("Invalid `timescale directive"))
            },
            &|line| line.contains("sorry:"),
            &|line| {
                icarus_error(line).is_some_and(|message| {
                    message.starts_with("Unknown module type: ")
                        || message.starts_with("Unable to bind parameter ")
                })
            },
        ],
    )
}

fn verilator_error(line: &str) -> Option<&str> {
    let (kind, diagnostic) = line.split_once(": ")?;
    if kind != "%Error" && !kind.starts_with("%Error-") {
        return None;
    }
    let (location, message) = diagnostic.split_once(": ")?;
    before_source_number(before_source_number(location)?)?;
    Some(message)
}

fn verilator_state(ran: &Ran) -> State {
    reference_state(
        ran,
        [
            &|line| {
                line.split_once(':')
                    .is_some_and(|(kind, _)| kind.eq_ignore_ascii_case("%Error-Internal"))
                    || line.starts_with("%Error: Verilator threw signal ")
            },
            &|line| {
                (line.starts_with("%Error") && line.contains("syntax error"))
                    || verilator_error(line).is_some_and(|message| {
                        message.starts_with("Cannot find include file:")
                            || message.starts_with("Define or directive not defined:")
                            || message.starts_with("Expecting define name.")
                    })
            },
            &|line| {
                line.split_once(':')
                    .is_some_and(|(kind, _)| kind.eq_ignore_ascii_case("%Error-UNSUPPORTED"))
            },
            &|line| {
                verilator_error(line).is_some_and(|message| {
                    message.starts_with("Expecting expression to be constant")
                })
            },
        ],
    )
}

/// An unsupported construct takes precedence over other elaboration errors.
fn iapyx_state(diagnostics: &[Diagnostic]) -> State {
    if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == Code::Unsupported)
    {
        State::Unsupported
    } else if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        State::Rejected
    } else {
        State::Elaborated
    }
}

/// The first lines a reference printed, for a report.
fn evidence(output: &str) -> String {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join(" / ")
}

/// iapyx on the test: each file parsed as IEEE 1800 and the design elaborated
/// from the top module the runner picks.
fn ours(test: &Test) -> Observation {
    let mut files = Vec::new();
    for (file, name) in &test.files {
        let text = fs::read_to_string(file)
            .unwrap_or_else(|error| panic!("read {}: {error}", file.display()));
        let parsed = Language::SystemVerilog.parse(&text);
        if !parsed.is_ok() {
            return Observation {
                state: State::NotParsed,
                evidence: parsed.render(name),
            };
        }
        files.push(SourceFile::new(name.clone(), parsed));
    }
    let found = elaborate(files, Some(&test.top));
    Observation {
        state: iapyx_state(&found.diagnostics),
        evidence: found.render(),
    }
}

/// Icarus Verilog on the test: the runner's preset, and no `vvp` after it.
fn icarus(binary: &Path, test: &Test, work: &Path) -> Observation {
    let mut command = Command::new(binary);
    command.arg("-g2012").arg("-o").arg(work.join("top.vvp"));
    command.args(
        test.incdirs
            .iter()
            .map(|dir| format!("-I{}", dir.display())),
    );
    command.args(test.defines.iter().map(|define| format!("-D{define}")));
    command.args(&test.icarus_flags);
    for (file, _) in &test.files {
        command.arg(file);
    }
    let ran = run_bounded(&mut command, LIMIT, &work.join("icarus.log"));
    Observation {
        state: icarus_state(&ran),
        evidence: evidence(&ran.output),
    }
}

/// Verilator on the test: the runner's preset with `--lint-only` for
/// `--binary`, so that it elaborates and builds no model.
fn verilator(binary: &Path, test: &Test, work: &Path) -> Observation {
    let mut command = Command::new(binary);
    command.args(["--lint-only", "--timing", "-Wno-fatal"]);
    command.arg("--top-module").arg(&test.top);
    command.args(
        test.incdirs
            .iter()
            .map(|dir| format!("-I{}", dir.display())),
    );
    command.args(test.defines.iter().map(|define| format!("-D{define}")));
    command.args(&test.verilator_flags);
    command.arg("--Mdir").arg(work.join("obj_dir"));
    for (file, _) in &test.files {
        command.arg(file);
    }
    let ran = run_bounded(&mut command, LIMIT, &work.join("verilator.log"));
    Observation {
        state: verilator_state(&ran),
        evidence: evidence(&ran.output),
    }
}

/// A cell of a table as the test reads it: trimmed, without the backticks
/// that mark code.
fn clean(cell: &str) -> String {
    cell.replace('`', "").trim().to_owned()
}

/// A cell that may hold the record's mark for none, read as empty then.
fn optional(cell: &str) -> String {
    let cell = clean(cell);
    if cell == NONE {
        String::new()
    } else {
        cell
    }
}

fn state_word(cell: &str) -> State {
    let word = clean(cell);
    State::from_word(&word).unwrap_or_else(|| panic!("`{word}` is not a state of the record"))
}

/// The record of the document: its table, whose header must name the three
/// tools with the versions `tools/oracle/pins.toml` pins for the references.
fn record(doc: &str) -> Table {
    let icarus = format!("Icarus Verilog {}", oracle_pin::pinned_version("iverilog"));
    let verilator = format!("Verilator {}", oracle_pin::pinned_version("verilator"));
    let wanted: Vec<String> = [
        "Test",
        "Expects",
        "iapyx",
        &icarus,
        &verilator,
        "iapyx's first diagnostic",
        "Not elaborated",
    ]
    .iter()
    .map(|cell| clean(cell))
    .collect();
    let found = code_tables(doc)
        .into_iter()
        .find(|table| {
            table
                .header
                .first()
                .is_some_and(|cell| clean(cell) == "Test")
        })
        .unwrap_or_else(|| panic!("{DOC} has no table of the record"));
    assert_eq!(
        found.header.iter().map(|cell| clean(cell)).collect::<Vec<_>>(),
        wanted,
        "the header of the record in {DOC} does not name the tools at the versions tools/oracle/pins.toml pins"
    );
    found
}

/// The rows of the record, in its order.
fn rows(table: &Table) -> Vec<Row> {
    table
        .rows
        .iter()
        .map(|cells| {
            assert_eq!(cells.len(), 7, "a row of seven cells: {cells:?}");
            let cells: Vec<String> = cells.to_vec();
            let [path, expects, iapyx, icarus, verilator, diagnostic, coverage] =
                cells.try_into().expect("seven cells");
            let expects = clean(&expects);
            Row {
                path: clean(&path),
                expects: Expect::from_record_word(&expects)
                    .unwrap_or_else(|| panic!("`{expects}` is neither accept nor reject")),
                states: [
                    state_word(&iapyx),
                    state_word(&icarus),
                    state_word(&verilator),
                ],
                diagnostic: optional(&diagnostic),
                coverage: optional(&coverage),
            }
        })
        .collect()
}

/// What the coverage table leaves unelaborated: its fourth column, a cell
/// per row.
fn not_elaborated(doc: &str) -> Vec<String> {
    let table = code_tables(doc)
        .into_iter()
        .find(|table| {
            table
                .header
                .first()
                .is_some_and(|cell| clean(cell) == "Section")
        })
        .unwrap_or_else(|| panic!("{COVERAGE} has no coverage table"));
    assert_eq!(
        clean(&table.header[3]),
        "What is not elaborated",
        "the fourth column of the coverage table in {COVERAGE}"
    );
    table.rows.iter().map(|cells| clean(&cells[3])).collect()
}

/// The file and the message of a rendered diagnostic, a line of the shape
/// `file:line:column: error: message`.
fn located(line: &str) -> Option<(&str, &str)> {
    let (location, message) = line.split_once(": error: ")?;
    let file = before_source_number(before_source_number(location)?)?;
    Some((file, message))
}

fn scratch_directory(test: &str) -> PathBuf {
    let work = env::temp_dir().join(format!("iapyx-elab-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("a scratch directory");
    work
}

/// Every unsupported iapyx case must identify its gap in the coverage table.
/// A rejected case may also identify a corresponding gap.
fn coverage_reference_error(row: &Row, not_elaborated: &[String]) -> Option<String> {
    if row.coverage.is_empty() {
        return (row.states[0] == State::Unsupported).then(|| {
            format!(
                "{}: an unsupported iapyx case must name a gap in {COVERAGE}",
                row.path
            )
        });
    }
    (!not_elaborated
        .iter()
        .any(|cell| cell.contains(&row.coverage)))
    .then(|| {
        format!(
            "{}: `{}` is not among what the coverage table leaves unelaborated",
            row.path, row.coverage
        )
    })
}

#[test]
fn every_selected_test_has_its_recorded_outcome_in_iapyx_and_both_references() {
    let Some(suite) = suite_dir() else {
        eprintln!("skipped: could not locate or fetch the pinned conformance suite");
        assert!(
            env::var_os("IAPYX_REQUIRE_ORACLES").is_none(),
            "could not locate or fetch the pinned conformance suite; run tools/conformance/conformance fetch for details"
        );
        return;
    };
    let (Some(icarus_binary), Some(verilator_binary)) = (
        oracle("iverilog", "-V", "IAPYX_CONFORMANCE_IVERILOG"),
        oracle("verilator", "--version", "IAPYX_CONFORMANCE_VERILATOR"),
    ) else {
        eprintln!("skipped: Icarus Verilog or Verilator is not on PATH at the pinned version");
        assert!(
            env::var_os("IAPYX_REQUIRE_ORACLES").is_none(),
            "Icarus Verilog or Verilator is not installed or reports another version than tools/oracle/pins.toml pins; the pinned wrappers should be on PATH"
        );
        return;
    };
    let tests = selection(&suite);
    assert!(
        !tests.is_empty(),
        "the selection is empty: `tools/conformance/conformance list --type elaboration` with the tags {TAGS:?} names no test"
    );
    let doc = read(DOC);
    let rows = rows(&record(&doc));
    let not_elaborated = not_elaborated(&read(COVERAGE));
    let mut failures = Vec::new();

    let recorded: Vec<&str> = rows.iter().map(|row| row.path.as_str()).collect();
    let selected: Vec<&str> = tests.iter().map(|test| test.path.as_str()).collect();
    if recorded != selected {
        failures.push(format!(
            "the rows of the record are not the selection, in the order the runner lists it:\n  recorded: {recorded:?}\n  selected: {selected:?}\nRun the three tools at the pinned revision and write the record again"
        ));
    }

    let work = scratch_directory("conformance");
    let mut counts = [[0; 6]; 3];
    let mut met = [0; 3];
    for (index, (test, row)) in tests.iter().zip(&rows).enumerate() {
        let directory = work.join(format!("t{index}"));
        fs::create_dir_all(&directory).expect("the test's directory");
        let observations = [
            ours(test),
            icarus(&icarus_binary, test, &directory),
            verilator(&verilator_binary, test, &directory),
        ];
        let shown: Vec<String> = TOOLS
            .iter()
            .zip(&observations)
            .map(|(tool, observed)| format!("{tool} {}", observed.state.word()))
            .collect();
        eprintln!(
            "{} (expects {}): {}",
            test.path,
            row.expects.word(),
            shown.join("; ")
        );
        for (tool, observed) in TOOLS.iter().zip(&observations) {
            if observed.state != State::Elaborated {
                eprintln!("  {tool}: {}", observed.evidence.trim());
            }
        }
        if Expect::from_runner_word(&test.expected) != Some(row.expects) {
            failures.push(format!(
                "{}: the record expects {} and the suite {}",
                test.path,
                row.expects.word(),
                test.expected
            ));
        }
        for (tool, (observed, recorded)) in observations.iter().zip(row.states).enumerate() {
            counts[tool][State::ALL
                .iter()
                .position(|state| *state == observed.state)
                .expect("a state")] += 1;
            met[tool] += usize::from(row.expects.met_by(observed.state));
            if observed.state != recorded {
                failures.push(format!(
                    "{}: {} recorded `{}`, did `{}`: {}",
                    test.path,
                    TOOLS[tool],
                    recorded.word(),
                    observed.state.word(),
                    observed.evidence.trim()
                ));
            }
        }
        let first = observations[0]
            .evidence
            .lines()
            .find(|line| line.contains(": error: "))
            .unwrap_or_default();
        match row.states[0] {
            State::Elaborated => {
                if !row.diagnostic.is_empty() || !row.coverage.is_empty() {
                    failures.push(format!(
                        "{}: the record says iapyx elaborates the test and names `{}` and `{}`",
                        test.path, row.diagnostic, row.coverage
                    ));
                }
            }
            State::Unsupported | State::Rejected => {
                match located(first) {
                    Some((file, message)) if test.files.iter().any(|(_, name)| name == file) => {
                        if message.replace('`', "") != row.diagnostic {
                            failures.push(format!(
                                "{}: the record names iapyx's first diagnostic `{}`; iapyx prints `{message}`",
                                test.path, row.diagnostic
                            ));
                        }
                    }
                    _ => failures.push(format!(
                        "{}: iapyx's first diagnostic does not stand at a line and a column of the test: {first}",
                        test.path
                    )),
                }
                failures.extend(coverage_reference_error(row, &not_elaborated));
            }
            _ => {}
        }
    }
    let _ = fs::remove_dir_all(&work);

    let icarus_version = oracle_pin::pinned_version("iverilog");
    let verilator_version = oracle_pin::pinned_version("verilator");
    let totals = format!(
        "{} tests: iapyx {}; Icarus Verilog {} {}; Verilator {} {}.",
        tests.len(),
        State::sentence(counts[0]),
        icarus_version,
        State::sentence(counts[1]),
        verilator_version,
        State::sentence(counts[2])
    );
    let met_sentence = format!(
        "The suite's expectations are met for {} tests by iapyx, for {} by Icarus Verilog {icarus_version} and for {} by Verilator {verilator_version}.",
        met[0], met[1], met[2]
    );
    eprintln!("{totals} {met_sentence}");
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    for sentence in [totals, met_sentence] {
        if !flat(&doc).contains(&flat(&sentence)) {
            failures.push(format!("the record in {DOC} does not say `{sentence}`"));
        }
    }
    assert!(
        failures.is_empty(),
        "the record in {DOC} is not what the tools did:\n{}",
        failures.join("\n")
    );
}

#[test]
fn a_refusal_is_read_from_the_stage_the_tool_names() {
    let ran = |status: Option<i32>, output: &str| Ran {
        status,
        output: output.to_owned(),
        timed_out: false,
        output_truncated: false,
    };
    assert_eq!(
        icarus_state(&ran(Some(0), "warning: something\n")),
        State::Elaborated
    );
    assert_eq!(
        verilator_state(&ran(Some(0), "- Verilator: Walltime 0.005 s\n")),
        State::Elaborated
    );
    assert_eq!(
        icarus_state(&ran(Some(2), "top.sv:3: syntax error\n")),
        State::NotParsed
    );
    assert_eq!(
        icarus_state(&ran(
            Some(1),
            "top.sv:16: sorry: unpacked array parameters are not supported yet.\n"
        )),
        State::Unsupported
    );
    assert_eq!(
        icarus_state(&ran(
            Some(2),
            "top.sv:4: error: Unknown module type: leaf\n"
        )),
        State::Rejected
    );
    assert_eq!(
        icarus_state(&ran(Some(1), "internal error: pg.c:00: bogus\n")),
        State::Crashed
    );
    assert_eq!(
        verilator_state(&ran(
            Some(1),
            "%Error: top.sv:3:1: syntax error\n%Error: Exiting due to 1 error(s)\n"
        )),
        State::NotParsed
    );
    assert_eq!(
        verilator_state(&ran(
            Some(1),
            "%Error-UNSUPPORTED: top.sv:5:3: Parameter is not compatible\n"
        )),
        State::Unsupported
    );
    assert_eq!(
        verilator_state(&ran(
            Some(1),
            "%Error: top.sv:19:16: Expecting expression to be constant, but variable isn't const: 'delay'\n"
        )),
        State::Rejected
    );
    assert_eq!(
        verilator_state(&ran(
            Some(1),
            "%Error-Internal: top.sv:3:1: Internal Error\n"
        )),
        State::Crashed
    );
    for state in [
        icarus_state(&ran(None, "")),
        verilator_state(&ran(None, "")),
    ] {
        assert_eq!(state, State::Crashed);
    }
    for state in [
        icarus_state(&Ran {
            status: None,
            output: "top.sv:3: syntax error\n".to_owned(),
            timed_out: true,
            output_truncated: false,
        }),
        verilator_state(&Ran {
            status: None,
            output: "%Error-Internal: x\n".to_owned(),
            timed_out: true,
            output_truncated: false,
        }),
    ] {
        assert_eq!(state, State::TimedOut);
    }
}

#[test]
fn only_elaboration_diagnostics_earn_reference_rejection_credit() {
    let timescale = "top.sv:23: error: Invalid `timescale directive.";
    let binding = "top.sv:19: error: Unable to bind parameter `delay' in `top'";
    let include = "%Error: top.sv:23:10: Cannot find include file: 'missing.svh'";
    let constant = "%Error: top.sv:19:16: Expecting expression to be constant, but variable isn't const: 'delay'";
    let mixed_icarus = format!("{binding}\n{timescale}");
    let mixed_verilator = format!("{constant}\n{include}");
    for (classify, output, expected) in [
        (
            icarus_state as fn(&Ran) -> State,
            timescale,
            State::NotParsed,
        ),
        (icarus_state, binding, State::Rejected),
        (icarus_state, mixed_icarus.as_str(), State::NotParsed),
        (
            icarus_state,
            "top.sv:24: Include file missing.svh not found\nPreprocessor failed with 1 errors.",
            State::NotParsed,
        ),
        (
            icarus_state,
            "top.sv:23: error: Unrecognized diagnostic",
            State::Crashed,
        ),
        (verilator_state, include, State::NotParsed),
        (verilator_state, constant, State::Rejected),
        (verilator_state, mixed_verilator.as_str(), State::NotParsed),
        (
            verilator_state,
            "%Error: top.sv:23:10: Define or directive not defined: '`MISSING'",
            State::NotParsed,
        ),
        (
            verilator_state,
            "%Error: top.sv:23:10: Unrecognized diagnostic",
            State::Crashed,
        ),
    ] {
        let ran = Ran {
            status: Some(1),
            output: output.to_owned(),
            timed_out: false,
            output_truncated: false,
        };
        let state = classify(&ran);
        assert_eq!(state, expected, "{output}");
        assert_eq!(Expect::Reject.met_by(state), expected == State::Rejected);
    }
}

#[test]
fn backend_failures_do_not_meet_an_expected_rejection() {
    let design_error = "%Error: top.sv:19:16: Expecting expression to be constant";
    let cases = [
        (
            verilator_state as fn(&Ran) -> State,
            143,
            format!("{design_error}\n%Error: Verilator threw signal 15"),
        ),
        (
            verilator_state,
            1,
            "%Error: Verilator threw signal 15".into(),
        ),
        (verilator_state, 1, "%Error: Invalid option: --bad".into()),
        (
            verilator_state,
            1,
            format!("{design_error}\n%Error: Verilator threw signal 15"),
        ),
        (
            icarus_state,
            1,
            "top.sv:4: error: Unknown module type: leaf\nSegmentation fault (core dumped)".into(),
        ),
        (icarus_state, 127, "sh: 1: /tools/ivl: not found".into()),
        (icarus_state, 1, "iverilog: cannot open command file".into()),
        (icarus_state, 1, String::new()),
    ];
    for (classify, code, output) in cases {
        let ran = Ran {
            status: Some(code),
            output,
            timed_out: false,
            output_truncated: false,
        };
        let state = classify(&ran);
        assert!(!Expect::Reject.met_by(state), "exit {code}: {}", ran.output);
        assert_eq!(state, State::Crashed);
    }
}

#[cfg(unix)]
#[test]
fn a_child_inheriting_output_cannot_extend_the_timeout() {
    let work = scratch_directory("timeout");
    let started = Instant::now();
    let ran = run_bounded(
        Command::new("sh").args(["-c", "sleep 4 & printf '%s\n' \"$!\"; wait"]),
        Duration::from_millis(200),
        &work.join("output.log"),
    );
    let elapsed = started.elapsed();
    fs::remove_dir_all(work).expect("remove the test's scratch directory");
    assert!(ran.timed_out);
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");

    let pid = ran
        .output
        .trim()
        .parse::<u32>()
        .expect("the descendant's PID");
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        let status = Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .expect("inspect the descendant");
        let state = String::from_utf8_lossy(&status.stdout);
        // A slain orphan may still be listed as a zombie until it is reaped.
        if state.trim().is_empty() || state.trim_start().starts_with('Z') {
            break;
        }
        assert!(Instant::now() < deadline, "descendant {pid} still running");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn iapyx_diagnostics_are_a_rejection_unless_one_names_an_unsupported_construct() {
    use iapyx::design::{Loc, Section};

    let loc = Loc::new(0, 0, 1);
    let unsupported = Diagnostic::unsupported(Section::Specify, loc, "a specify block");
    let error = Diagnostic::error(Code::Parameter, loc, "`delay` is a specparam");
    let warning = Diagnostic {
        severity: Severity::Warning,
        ..error.clone()
    };
    assert_eq!(iapyx_state(&[]), State::Elaborated);
    assert_eq!(iapyx_state(&[warning]), State::Elaborated);
    assert_eq!(iapyx_state(std::slice::from_ref(&error)), State::Rejected);
    assert_eq!(
        iapyx_state(std::slice::from_ref(&unsupported)),
        State::Unsupported
    );
    assert_eq!(iapyx_state(&[unsupported, error]), State::Unsupported);
}

#[test]
fn only_a_rejection_meets_an_expected_rejection() {
    for state in State::ALL {
        assert_eq!(
            Expect::Accept.met_by(state),
            state == State::Elaborated,
            "accept: {state:?}"
        );
        assert_eq!(
            Expect::Reject.met_by(state),
            state == State::Rejected,
            "reject: {state:?}"
        );
    }
}

#[test]
fn the_record_is_read_from_its_table() {
    let icarus = oracle_pin::pinned_version("iverilog");
    let verilator = oracle_pin::pinned_version("verilator");
    let doc = format!(
        "Intro.\n\n| Tool | Command |\n|---|---|\n| iapyx | none |\n\n\
         | Test | Expects | iapyx | Icarus Verilog {icarus} | Verilator {verilator} | iapyx's first diagnostic | Not elaborated |\n\
         |---|---|---|---|---|---|---|\n\
         | `chapter-6/6.20.2--parameter.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |\n\
         | `chapter-6/6.20.5--specparam_inv.sv` | reject | `rejected` | `elaborated` | `rejected` | `delay` is a specparam: it gives a delay or a timing check its value, and cannot be read in a constant expression | — |\n\
         | `chapter-6/6.20.6--const.sv` | accept | `unsupported` | `elaborated` | `elaborated` | a class declaration (IEEE 1800 clause 8) is not elaborated yet | class and an interface class |\n"
    );
    let rows = rows(&record(&doc));
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].path, "chapter-6/6.20.2--parameter.sv");
    assert_eq!(rows[0].expects, Expect::Accept);
    assert_eq!(rows[0].states, [State::Elaborated; 3]);
    assert_eq!(rows[0].diagnostic, "");
    assert_eq!(rows[0].coverage, "");
    assert_eq!(rows[1].path, "chapter-6/6.20.5--specparam_inv.sv");
    assert_eq!(rows[1].expects, Expect::Reject);
    assert_eq!(
        rows[1].states,
        [State::Rejected, State::Elaborated, State::Rejected]
    );
    assert_eq!(
        rows[1].diagnostic,
        "delay is a specparam: it gives a delay or a timing check its value, and cannot be read in a constant expression"
    );
    assert_eq!(rows[1].coverage, "");
    assert_eq!(rows[2].path, "chapter-6/6.20.6--const.sv");
    assert_eq!(rows[2].expects, Expect::Accept);
    assert_eq!(
        rows[2].states,
        [State::Unsupported, State::Elaborated, State::Elaborated]
    );
    assert_eq!(
        rows[2].diagnostic,
        "a class declaration (IEEE 1800 clause 8) is not elaborated yet"
    );
    assert_eq!(rows[2].coverage, "class and an interface class");
    let other = doc.replace(&format!("Icarus Verilog {icarus}"), "Icarus Verilog 12.0");
    assert!(
        std::panic::catch_unwind(|| record(&other)).is_err(),
        "a header that names another version is refused"
    );
}

#[test]
fn an_unsupported_record_row_requires_a_coverage_reference() {
    let mut rows = rows(&record(&read(DOC)));
    let coverage = not_elaborated(&read(COVERAGE));
    for row in rows
        .iter_mut()
        .filter(|row| row.states[0] == State::Unsupported)
    {
        assert_eq!(coverage_reference_error(row, &coverage), None);
        row.coverage.clear();
        assert!(coverage_reference_error(row, &coverage).is_some());
        row.coverage = "a missing coverage entry".into();
        assert!(coverage_reference_error(row, &coverage).is_some());
    }
}

#[test]
fn a_diagnostic_line_is_split_into_its_file_and_its_message() {
    assert_eq!(
        located(
            "chapter-6/6.20.5--specparam_inv.sv:19:16: error: `delay` is a specparam: it gives a delay or a timing check its value, and cannot be read in a constant expression"
        ),
        Some((
            "chapter-6/6.20.5--specparam_inv.sv",
            "`delay` is a specparam: it gives a delay or a timing check its value, and cannot be read in a constant expression"
        ))
    );
    assert_eq!(
        located("top.sv:7:18: error: `MISSING` does not name a parameter"),
        Some(("top.sv", "`MISSING` does not name a parameter"))
    );
    assert_eq!(located("top.sv:16: error: no column"), None);
    assert_eq!(located("no location here"), None);
}

#[test]
fn the_top_module_and_the_metadata_are_the_runners() {
    let source = "/*\n:name: probe\n:tags: 6.20.2\n:tags: 6.20.3\n:top_module: chip\n:files: a.sv b.svh\n*/\n\
                  module other; endmodule\n";
    let meta = metadata(source);
    assert_eq!(value(&meta, "name"), Some("probe"));
    assert_eq!(value(&meta, "tags"), Some("6.20.2"));
    assert_eq!(value(&meta, "files"), Some("a.sv b.svh"));
    assert_eq!(value(&meta, "defines"), None);
    assert_eq!(guess_top(source).as_deref(), Some("other"));
    assert_eq!(
        guess_top("// module hidden;\nmodule leaf; endmodule\nmodule top; endmodule\n").as_deref(),
        Some("top")
    );
    assert_eq!(
        guess_top("macromodule m; endmodule\n").as_deref(),
        Some("m")
    );
    assert_eq!(guess_top("module; endmodule\nendmodule\n"), None);
    assert_eq!(strip_comments("a /* x\n y */ b // c\nd"), "a \n b \nd");
}

#[test]
fn the_counts_of_the_states_are_one_sentence() {
    assert_eq!(
        State::sentence([10, 0, 6, 0, 0, 0]),
        "elaborates 10 and reports 6 as unsupported"
    );
    assert_eq!(
        State::sentence([15, 1, 0, 0, 0, 0]),
        "elaborates 15 and rejects 1"
    );
    assert_eq!(
        State::sentence([0, 0, 1, 0, 0, 0]),
        "reports 1 as unsupported"
    );
    assert_eq!(State::sentence([0; 6]), "does nothing");
    assert_eq!(
        State::sentence([1, 1, 1, 1, 1, 1]),
        "elaborates 1, rejects 1, reports 1 as unsupported, does not parse 1, times out on 1, and crashes on 1"
    );
    for (word, state) in [
        ("elaborated", State::Elaborated),
        ("rejected", State::Rejected),
        ("unsupported", State::Unsupported),
        ("not parsed", State::NotParsed),
        ("timeout", State::TimedOut),
        ("crashed", State::Crashed),
    ] {
        assert_eq!(State::from_word(word), Some(state));
    }
    assert_eq!(State::from_word("failed"), None);
}

#[test]
fn a_reference_s_version_is_read_from_its_banner() {
    assert_eq!(
        reported_version(
            "iverilog",
            "Icarus Verilog version 13.0 (stable) (v13_0)\nCopyright ...\n"
        )
        .as_deref(),
        Some("13.0")
    );
    assert_eq!(
        reported_version("verilator", "Verilator 5.054 2026-11-01 rev vUNKNOWN\n").as_deref(),
        Some("5.054")
    );
    assert_eq!(reported_version("iverilog", "nothing here\n"), None);
}
