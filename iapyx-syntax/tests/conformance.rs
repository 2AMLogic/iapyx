//! Differential parse of the conformance suite against Icarus Verilog in
//! its Verilog-2005 mode.
//!
//! The suite (`tools/conformance/README.md`) carries no Verilog-2005 tag,
//! so the set is defined by the oracle: every test that Icarus Verilog
//! accepts with `-g2005` is a Verilog-2005 test the references accept, and
//! this crate must parse each of them without an error. A file the oracle
//! parses and refuses later, at elaboration, is valid syntax as far as the
//! oracle can tell and is required the same way: an unknown module type is
//! the common case, and a production that occurs only in such files would
//! otherwise never reach the parser. The oracle's exit status counts the
//! errors of every stage alike, so the stage is read from its stderr: a
//! `syntax error` line is the parser's, and the summary of a failed
//! elaboration, a file with no top-level module or a `sorry` follows a
//! parse that succeeded. A refusal with neither is a preprocessor failure
//! or a construct the parser takes and refuses for the generation; such a
//! file is not required to parse, and those it refuses for its syntax are
//! parsed only to count the ones this parser takes without a diagnostic.
//!
//! Icarus Verilog that is not on `PATH` is reported and skipped, so the
//! test still runs where none is installed. The `pinned-oracles` CI job
//! sets `IAPYX_REQUIRE_ORACLES`, which makes a missing simulator fail the
//! test instead. `IAPYX_CONFORMANCE_IVERILOG` names another binary. The
//! files of [`MISREAD`] are the exception in the elaboration bucket:
//! SystemVerilog that the oracle reads as Verilog-2005 and this parser
//! rejects.
//!
//! The second test asks the same of IEEE 1800: of the directories of the
//! suite whose subject `parse_systemverilog` reads, every test that a
//! reference parses it must parse, against Icarus Verilog in its
//! `-g2012` mode and Verilator's lint. `IAPYX_CONFORMANCE_VERILATOR` names
//! that binary, and the files of [`SV_DEFERRED`] are the exception: the
//! verification half of the language, which is not read yet.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::thread;

/// Files Icarus Verilog reads as Verilog-2005 although they are
/// SystemVerilog. It reads the constructs of the later language in this
/// mode and refuses most of them with `requires SystemVerilog`, but a few
/// pass without a refusal: a declaration of one of its types is read as an
/// instantiation, `bit [7:0] a;` as an instance of a module type `bit`,
/// and an assertion as an instance of `assert`. The elaborator then reports
/// the unknown type, which looks like a valid file that does not elaborate
/// but is no evidence that the text is Verilog-2005. Each entry is a file
/// of the suite and the oracle's line that shows the misreading; this
/// parser rejects every one of them, as the grammar of IEEE 1364-2005
/// requires.
const MISREAD: [(&str, &str); 10] = [
    (
        "chapter-16/16.2--assert0.sv",
        "error: Unknown module type: assert",
    ),
    (
        "chapter-16/16.2--assume0.sv",
        "error: Unknown module type: assume",
    ),
    (
        "chapter-16/16.2--cover0.sv",
        "error: Unknown module type: cover",
    ),
    (
        "chapter-7/arrays/associative/integral.sv",
        "error: Unknown module type: int",
    ),
    (
        "chapter-7/arrays/unpacked/equality.sv",
        "error: Unknown module type: bit",
    ),
    (
        "chapter-7/arrays/unpacked/onebit.sv",
        "error: Unknown module type: bit",
    ),
    (
        "chapter-7/arrays/unpacked/operations.sv",
        "error: Unknown module type: bit",
    ),
    (
        "chapter-7/arrays/unpacked/slice-equality.sv",
        "error: Unknown module type: bit",
    ),
    (
        "chapter-7/arrays/unpacked/slice.sv",
        "error: Unknown module type: bit",
    ),
    (
        "chapter-7/arrays/unpacked/variable-slice.sv",
        "error: Unknown module type: bit",
    ),
];

/// The sizes of the three buckets at the pinned revision of the suite
/// (`tools/conformance/suite.toml`) and of the oracle
/// (`tools/oracle/pins.toml`): the files accepted, the files refused for
/// syntax and the files parsed and refused at elaboration. The pins fix
/// both, so the sizes are fixed too, and the test asserts them: a moved
/// pin that changes the set the oracle accepts, or the wording of a
/// diagnostic the stage is read from, moves files between the buckets and
/// would otherwise show only as a smaller required set that still passes.
/// `README.md` records the same numbers.
const ACCEPTED: usize = 187;
const REFUSED_FOR_SYNTAX: usize = 753;
const REFUSED_AT_ELABORATION: usize = 76;

/// What Icarus Verilog does with a file in its Verilog-2005 mode.
enum Outcome {
    /// Accepted.
    Parses,
    /// Refused before elaboration: a `syntax error`, a construct the
    /// generation refuses, or a preprocessor failure.
    SyntaxError,
    /// Parsed without an error, then refused by a later stage.
    ElaborationFailure,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits inside the repository")
        .to_path_buf()
}

/// Where the pinned suite was unpacked, or `None` when it was not fetched.
fn suite_dir() -> Option<PathBuf> {
    let script = repo_root().join("tools/conformance/conformance");
    let output = Command::new("python3")
        .arg(&script)
        .arg("path")
        .output()
        .ok()?;
    let path = String::from_utf8(output.stdout).ok()?;
    let path = path.trim();
    (!path.is_empty() && Path::new(path).is_dir()).then(|| PathBuf::from(path))
}

fn iverilog() -> Option<PathBuf> {
    let named = env::var_os("IAPYX_CONFORMANCE_IVERILOG").map(PathBuf::from);
    named.or_else(|| {
        env::var_os("PATH").and_then(|paths| {
            env::split_paths(&paths)
                .map(|dir| dir.join("iverilog"))
                .find(|binary| binary.is_file())
        })
    })
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "sv") {
            files.push(path);
        }
    }
}

/// Runs Icarus Verilog on the file in its Verilog-2005 mode.
fn run(binary: &Path, tests: &Path, file: &Path) -> std::io::Result<Output> {
    Command::new(binary)
        .args(["-g2005", "-o", "/dev/null", "-I", "include"])
        .arg(file.strip_prefix(tests).unwrap_or(file))
        .current_dir(tests)
        .output()
}

/// What Icarus Verilog does with the file as Verilog-2005. Its exit status
/// counts the errors of every stage alike, so a refusal is told apart by
/// its stderr ([`Outcome::refused`]).
fn accepts(binary: &Path, tests: &Path, file: &Path) -> Outcome {
    match run(binary, tests, file) {
        Ok(output) if output.status.success() => Outcome::Parses,
        Ok(output) => Outcome::refused(&String::from_utf8_lossy(&output.stderr)),
        Err(_) => Outcome::SyntaxError,
    }
}

impl Outcome {
    /// The outcome of a file the oracle did not accept, read from its
    /// stderr: a line ending in `syntax error` is the parser's refusal, a
    /// line of a later stage means the parse succeeded, and anything else
    /// is a refusal before elaboration.
    fn refused(stderr: &str) -> Outcome {
        const LATER: [&str; 4] = [
            "error(s) during elaboration",
            "Elaboration failed",
            "No top level modules",
            "sorry:",
        ];
        if stderr.lines().any(|line| line.ends_with("syntax error")) {
            return Outcome::SyntaxError;
        }
        let later = stderr
            .lines()
            .any(|line| LATER.iter().any(|text| line.contains(text)));
        if later {
            Outcome::ElaborationFailure
        } else {
            Outcome::SyntaxError
        }
    }
}

#[test]
fn every_verilog_2005_test_of_the_suite_parses() {
    let Some(suite) = suite_dir() else {
        eprintln!("skipped: the conformance suite is not fetched");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let Some(iverilog) = iverilog() else {
        eprintln!("skipped: Icarus Verilog is not on PATH");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let version = Command::new(&iverilog)
        .arg("-V")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    let version = version.lines().next().unwrap_or("").to_string();
    eprintln!("oracle: {version}");
    let tests = suite.join("tests");
    let mut files = Vec::new();
    collect(&tests, &mut files);
    files.retain(|path| {
        !path
            .strip_prefix(&tests)
            .is_ok_and(|rel| rel.starts_with("uvm") || rel.starts_with("testbenches"))
    });
    let mut parsed = Vec::new();
    let mut syntax = Vec::new();
    let mut elaborated = Vec::new();
    for file in &files {
        match accepts(&iverilog, &tests, file) {
            Outcome::Parses => parsed.push(file.clone()),
            Outcome::SyntaxError => syntax.push(file.clone()),
            Outcome::ElaborationFailure => elaborated.push(file.clone()),
        }
    }
    eprintln!(
        "{} tests in the suite: {} accepted by Icarus Verilog as Verilog-2005, {} refused for syntax, {} parsed and refused at elaboration",
        files.len(),
        parsed.len(),
        syntax.len(),
        elaborated.len()
    );
    assert_eq!(
        (parsed.len(), syntax.len(), elaborated.len()),
        (ACCEPTED, REFUSED_FOR_SYNTAX, REFUSED_AT_ELABORATION),
        "the sizes of the buckets (accepted, refused for syntax, refused at elaboration) are not the recorded ones: a moved pin changed the set the oracle accepts, or the wording of a diagnostic the stage is read from. Check what moved, then re-record the sizes here and in README.md"
    );
    // Every entry of MISREAD still holds: the oracle still reads the file
    // as Verilog-2005 and reports the line that shows the misreading, and
    // the parser still rejects it. A moved pin that changes any of the
    // three is reported here, not left as a stale entry.
    let mut misread = Vec::new();
    let mut stale = Vec::new();
    for (name, line) in MISREAD {
        let file = tests.join(name);
        if !elaborated.contains(&file) {
            stale.push(format!(
                "{name}: no longer parsed and refused at elaboration"
            ));
            continue;
        }
        let stderr = run(&iverilog, &tests, &file)
            .map(|output| String::from_utf8_lossy(&output.stderr).into_owned())
            .unwrap_or_default();
        if !stderr.contains(line) {
            stale.push(format!("{name}: the oracle no longer reports `{line}`"));
        } else if fs::read_to_string(&file).is_ok_and(|source| iapyx_syntax::parse(&source).is_ok())
        {
            stale.push(format!("{name}: no longer rejected by the parser"));
        } else {
            misread.push(file);
        }
    }
    assert!(
        stale.is_empty(),
        "entries of MISREAD that no longer hold:\n{}",
        stale.join("\n")
    );
    eprintln!(
        "{} of the files refused at elaboration are SystemVerilog that Icarus Verilog read as Verilog-2005 (MISREAD), which this parser rejects",
        misread.len()
    );
    // A text macro can change the tokens of a file: a `define` body may
    // open a string that the file closes after the substitution. The
    // parser's input is preprocessed text (docs/architecture.md), so a
    // file that uses a text macro and does not parse as written is parsed
    // again after the oracle's preprocessor (`iverilog -E`), and that
    // must be clean. Every file must still round-trip as written.
    let scratch =
        std::env::temp_dir().join(format!("iapyx-syntax-conformance-{}", std::process::id()));
    fs::create_dir_all(&scratch).unwrap();
    let mut failures = Vec::new();
    let mut preprocessed = 0;
    let required: Vec<&PathBuf> = parsed
        .iter()
        .chain(elaborated.iter().filter(|file| !misread.contains(*file)))
        .collect();
    for file in &required {
        let source = fs::read_to_string(file).unwrap();
        let parse = iapyx_syntax::parse(&source);
        if parse.syntax().text() != source {
            failures.push(format!("{}: the tree does not round-trip", file.display()));
        }
        if !parse.is_ok() {
            let out = scratch.join(file.file_name().unwrap());
            let status = Command::new(&iverilog)
                .args(["-g2005", "-E", "-o"])
                .arg(&out)
                .arg(file.strip_prefix(&tests).unwrap_or(file))
                .current_dir(&tests)
                .output()
                .map(|output| output.status.success())
                .unwrap_or(false);
            let text = fs::read_to_string(&out).unwrap_or_default();
            let _ = fs::remove_file(&out);
            let again = iapyx_syntax::parse(&text);
            let clean = status && again.is_ok();
            if clean {
                preprocessed += 1;
            } else {
                failures.push(parse.render(&file.display().to_string()));
            }
        }
    }
    eprintln!("{preprocessed} of them parsed after the oracle's preprocessor");
    assert!(
        failures.is_empty(),
        "{} of {} Verilog-2005 tests did not parse:\n{}",
        failures.len(),
        required.len(),
        failures.join("\n")
    );
    // Every file of the suite, parsed or not, round-trips through the tree.
    let not_round_tripping = files
        .iter()
        .filter(|file| {
            fs::read_to_string(file)
                .map(|source| iapyx_syntax::parse(&source).syntax().text() != source)
                .unwrap_or(false)
        })
        .count();
    assert_eq!(
        not_round_tripping, 0,
        "files of the suite that do not round-trip"
    );
    // A file the oracle refuses for syntax may be SystemVerilog the
    // generation refuses; the parser must not accept it silently either.
    // Such a file may still fit the grammar, so only a count is recorded.
    let silently = syntax
        .iter()
        .filter(|file| {
            fs::read_to_string(file)
                .map(|source| iapyx_syntax::parse(&source).is_ok())
                .unwrap_or(false)
        })
        .count();
    eprintln!(
        "{} of {} files Icarus Verilog refuses for syntax parse without a diagnostic",
        silently,
        syntax.len()
    );
}

// ---- IEEE 1800 -------------------------------------------------------------
//
// The same question for SystemVerilog: every test of the directories whose
// subject this parser reads that a reference parses, it must parse. The
// references run in their SystemVerilog modes, Icarus Verilog with `-g2012`
// as `tools/conformance/conformance` runs it and Verilator with `--lint-only
// --timing -Wno-fatal`, the preset's flags without the build. A file counts
// as parsed by a reference when that reference reports no syntax error in
// it: its exit status also counts the errors of elaboration, of unsupported
// constructs and of types, which come after a parse that succeeded. Icarus
// Verilog refuses many legal constructs of IEEE 1800 for its syntax, so the
// set is the union over the two: a file either reference parses is one the
// standard's grammar covers as far as the references can tell.

/// The directories of the suite whose subject is the synthesizable half of
/// IEEE 1800 that `parse_systemverilog` reads, each with what it covers.
/// The suite numbers its chapters by the clauses its tests cite.
const SV_SCOPE: [(&str, &str); 20] = [
    ("chapter-5", "lexical conventions: time literals, structure and array literals, attributes"),
    ("chapter-6", "data types"),
    ("chapter-7", "aggregate data types: structures, unions, packed, unpacked, dynamic, associative and queue arrays"),
    ("chapter-9", "processes"),
    ("chapter-10", "assignment statements"),
    ("chapter-11", "operators and expressions"),
    ("chapter-12", "procedural programming statements"),
    ("chapter-13", "tasks and functions"),
    ("chapter-20", "utility system tasks and functions"),
    ("chapter-21", "input and output system tasks and functions"),
    ("chapter-23", "module definitions"),
    ("chapter-25", "interfaces"),
    ("chapter-26", "packages"),
    ("generic/desc", "descriptions under compiler directives"),
    ("generic/empty", "files whose content is empty or excluded by a directive"),
    ("generic/number", "number literals in parameters"),
    ("generic/preproc", "text macros"),
    ("generic/struct", "structures"),
    ("generic/typedef", "type definitions"),
    ("generic/union", "unions"),
];

/// Files of those directories that a reference parses and this parser
/// rejects as written, because they use a construct of the verification
/// half of IEEE 1800, which is not read yet. Each entry is a file of the
/// suite and the keyword the file uses; an entry whose file no longer
/// needs it is reported, so the list only shrinks.
const SV_DEFERRED: [(&str, &str); 4] = [
    ("chapter-6/6.20.6--const.sv", "class"),
    ("chapter-7/arrays/associative/class.sv", "class"),
    ("chapter-9/9.4.2.4--event_sequence.sv", "sequence"),
    ("chapter-11/11.10.3--empty_string.sv", "assert"),
];

fn verilator() -> Option<PathBuf> {
    let named = env::var_os("IAPYX_CONFORMANCE_VERILATOR").map(PathBuf::from);
    named.or_else(|| {
        env::var_os("PATH").and_then(|paths| {
            env::split_paths(&paths)
                .map(|dir| dir.join("verilator"))
                .find(|binary| binary.is_file())
        })
    })
}

/// Whether a file of the suite is in a directory of [`SV_SCOPE`].
fn sv_in_scope(file: &Path, tests: &Path) -> bool {
    let relative = file.strip_prefix(tests).unwrap_or(file);
    SV_SCOPE
        .iter()
        .any(|(directory, _)| relative.starts_with(directory))
}

/// The top module a test names, as the runner finds it: its `:top_module:`
/// line, else a module named `top`, else the first module of the file.
fn sv_top_module(source: &str) -> Option<String> {
    const NAMED: &str = ":top_module:";
    if let Some(line) = source
        .lines()
        .find(|line| line.trim_start().starts_with(NAMED))
    {
        let name = line.trim_start()[NAMED.len()..].trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    let is_name =
        |character: char| character.is_alphanumeric() || character == '_' || character == '$';
    let text = strip_comments(source);
    let mut names = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find("module") {
        let start = at + found;
        let end = start + "module".len();
        at = end;
        let before = &text[..start];
        let opens = before.ends_with("macro")
            || before
                .chars()
                .next_back()
                .is_none_or(|character| !is_name(character));
        let after = &text[end..];
        let name: String = after
            .chars()
            .take_while(|character| is_name(*character))
            .collect();
        if opens
            && after.starts_with(|character: char| character.is_whitespace())
            && !name.is_empty()
        {
            names.push(name);
        }
    }
    names
        .iter()
        .find(|name| name.as_str() == "top")
        .or_else(|| names.first())
        .cloned()
}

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

/// The group of a test, relative to the suite's `tests`: its chapter, or
/// one of the `generic` directories.
fn sv_directory(file: &Path, tests: &Path) -> String {
    let relative = file.strip_prefix(tests).unwrap_or(file);
    let mut parts = relative.iter().map(|part| part.to_string_lossy());
    let first = parts.next().unwrap_or_default();
    let second = parts.next();
    match (first.as_ref(), second) {
        ("generic", Some(second)) => format!("generic/{second}"),
        _ => first.into_owned(),
    }
}

/// What Icarus Verilog does with a file as IEEE 1800, in the mode the
/// conformance runner uses for it.
fn sv_icarus(binary: &Path, tests: &Path, file: &Path) -> Outcome {
    let run = Command::new(binary)
        .args(["-g2012", "-o", "/dev/null", "-I"])
        .arg(file.parent().unwrap_or(tests))
        .arg(file.strip_prefix(tests).unwrap_or(file))
        .current_dir(tests)
        .output();
    match run {
        Ok(output) if output.status.success() => Outcome::Parses,
        Ok(output) => Outcome::refused(&String::from_utf8_lossy(&output.stderr)),
        Err(_) => Outcome::SyntaxError,
    }
}

/// What Verilator does with a file: its lint reads the whole grammar and
/// reports a syntax error as such, and everything it refuses after parsing,
/// an unsupported construct or a type it cannot elaborate, as another
/// error.
fn sv_verilator(binary: &Path, tests: &Path, file: &Path) -> Outcome {
    let Ok(source) = fs::read_to_string(file) else {
        return Outcome::SyntaxError;
    };
    let mut command = Command::new(binary);
    command.args(["--lint-only", "--timing", "-Wno-fatal"]);
    command.arg(format!("-I{}", file.parent().unwrap_or(tests).display()));
    if let Some(top) = sv_top_module(&source) {
        command.args(["--top-module", &top]);
    }
    command
        .arg(file.strip_prefix(tests).unwrap_or(file))
        .current_dir(tests)
        .stderr(Stdio::piped());
    match command.output() {
        Ok(output) if output.status.success() => Outcome::Parses,
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let syntax = stderr
                .lines()
                .any(|line| line.contains("%Error") && line.contains("syntax error"));
            if syntax {
                Outcome::SyntaxError
            } else {
                Outcome::ElaborationFailure
            }
        }
        Err(_) => Outcome::SyntaxError,
    }
}

/// Whether a test declares itself illegal (`:should_fail_because:`), which
/// a reference may refuse for its syntax and so may this parser.
fn sv_should_fail(source: &str) -> bool {
    source
        .lines()
        .any(|line| line.trim_start().starts_with(":should_fail_because:"))
}

/// Whether a word occurs in a file outside its comments and strings.
fn sv_uses(source: &str, word: &str) -> bool {
    let text = strip_comments(source);
    text.split(|character: char| {
        !(character.is_alphanumeric() || character == '_' || character == '$')
    })
    .any(|token| token == word)
}

#[test]
fn every_systemverilog_test_of_the_covered_directories_parses() {
    let Some(suite) = suite_dir() else {
        eprintln!("skipped: the conformance suite is not fetched");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        eprintln!("skipped: Icarus Verilog or Verilator is not on PATH");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    for (name, binary) in [("Icarus Verilog", &iverilog), ("Verilator", &verilator)] {
        let version = Command::new(binary)
            .arg(if name == "Verilator" {
                "--version"
            } else {
                "-V"
            })
            .output()
            .map(|output| {
                let text = [output.stdout, output.stderr].concat();
                String::from_utf8_lossy(&text).into_owned()
            })
            .unwrap_or_default();
        let first = version
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("");
        eprintln!("oracle: {first}");
    }
    let tests = suite.join("tests");
    let mut files = Vec::new();
    collect(&tests, &mut files);
    let scoped: Vec<PathBuf> = files
        .iter()
        .filter(|file| sv_in_scope(file, &tests))
        .cloned()
        .collect();
    // Both references read every file of the covered directories, two
    // files at a time: Verilator's lint is the slow one.
    let outcomes = Mutex::new(Vec::new());
    let queue = Mutex::new(scoped.clone());
    thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| loop {
                let next = queue.lock().ok().and_then(|mut queue| {
                    let index = queue.len().checked_sub(1)?;
                    Some(queue.swap_remove(index))
                });
                let Some(file) = next else { break };
                let outcome = (
                    file.clone(),
                    sv_icarus(&iverilog, &tests, &file),
                    sv_verilator(&verilator, &tests, &file),
                );
                if let Ok(mut outcomes) = outcomes.lock() {
                    outcomes.push(outcome);
                }
            });
        }
    });
    let outcomes = outcomes.into_inner().unwrap_or_default();
    let parsed =
        |outcome: &Outcome| matches!(outcome, Outcome::Parses | Outcome::ElaborationFailure);
    let either = outcomes
        .iter()
        .filter(|(_, a, b)| parsed(a) || parsed(b))
        .count();
    let both = outcomes
        .iter()
        .filter(|(_, a, b)| parsed(a) && parsed(b))
        .count();
    let icarus_only = outcomes
        .iter()
        .filter(|(_, a, b)| parsed(a) && !parsed(b))
        .count();
    eprintln!(
        "{} tests in the covered directories: {} parsed by both references, {} by Verilator alone, {} by Icarus Verilog alone, {} by neither",
        scoped.len(),
        both,
        either - both - icarus_only,
        icarus_only,
        scoped.len() - either
    );
    // Every entry of SV_DEFERRED still holds: a reference parses the file,
    // the file uses the keyword, and this parser still rejects it. An
    // entry whose file parses is reported, so the list only shrinks.
    let scratch = std::env::temp_dir().join(format!(
        "iapyx-syntax-conformance-sv-{}",
        std::process::id()
    ));
    fs::create_dir_all(&scratch).unwrap();
    let mut stale = Vec::new();
    let mut deferred = Vec::new();
    for (name, keyword) in SV_DEFERRED {
        let file = tests.join(name);
        let Some(source) = fs::read_to_string(&file).ok() else {
            stale.push(format!("{name}: not in the suite"));
            continue;
        };
        let Some((_, a, b)) = outcomes.iter().find(|(path, _, _)| *path == file) else {
            stale.push(format!("{name}: not in a covered directory"));
            continue;
        };
        if !parsed(a) && !parsed(b) {
            stale.push(format!("{name}: no reference parses it any more"));
        } else if !sv_uses(&source, keyword) {
            stale.push(format!("{name}: no longer uses `{keyword}`"));
        } else if sv_clean(&source, &iverilog, &tests, &file, &scratch).is_some() {
            stale.push(format!("{name}: parsed by this parser"));
        } else {
            deferred.push(file);
        }
    }
    assert!(
        stale.is_empty(),
        "entries of SV_DEFERRED that no longer hold:\n{}",
        stale.join("\n")
    );
    eprintln!(
        "{} parsed by a reference are left to the verification half of the language (SV_DEFERRED): {}",
        deferred.len(),
        SV_DEFERRED
            .iter()
            .map(|(name, _)| name.rsplit('/').next().unwrap_or(name))
            .collect::<Vec<_>>()
            .join(", ")
    );
    // A test that a reference parses is required to parse, unless it
    // declares itself illegal or is deferred above. A file that does not
    // parse as written is parsed again after the oracle's preprocessor, as
    // in the Verilog-2005 test.
    let mut failures = Vec::new();
    let mut preprocessed = Vec::new();
    let mut required = 0;
    let mut by_directory: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (file, a, b) in &outcomes {
        if !parsed(a) && !parsed(b) {
            continue;
        }
        let source = fs::read_to_string(file).unwrap();
        if deferred.contains(file) || sv_should_fail(&source) {
            continue;
        }
        required += 1;
        let directory = sv_directory(file, &tests);
        let counts = by_directory.entry(directory).or_insert((0, 0));
        counts.0 += 1;
        let clean = sv_clean(&source, &iverilog, &tests, file, &scratch);
        match clean {
            Some(true) => counts.1 += 1,
            Some(false) => {
                counts.1 += 1;
                preprocessed.push(
                    file.strip_prefix(&tests)
                        .unwrap_or(file)
                        .display()
                        .to_string(),
                );
            }
            None => failures.push(format!("{}: {}", file.display(), first_diagnostic(&source))),
        }
    }
    for (directory, (required, parsed)) in &by_directory {
        eprintln!("  {directory}: {parsed} of {required} parsed");
    }
    eprintln!(
        "{required} tests a reference parses: {} parsed, {} of them after the oracle's preprocessor ({})",
        required - failures.len(),
        preprocessed.len(),
        preprocessed.join(", ")
    );
    assert!(
        failures.is_empty(),
        "{} of {required} SystemVerilog tests a reference parses did not parse:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // Every file of the suite round-trips through the tree, read as IEEE
    // 1800, the directories this parser does not read yet included.
    let not_round_tripping = files
        .iter()
        .filter(|file| {
            fs::read_to_string(file)
                .map(|source| {
                    let parse = iapyx_syntax::parse_systemverilog(&source);
                    parse.syntax().text() != source
                })
                .unwrap_or(false)
        })
        .count();
    assert_eq!(
        not_round_tripping, 0,
        "files of the suite that do not round-trip"
    );
    let _ = fs::remove_dir_all(&scratch);
}

/// `Some(true)` when `source` parses as IEEE 1800 without a diagnostic;
/// `Some(false)` when it parses after the oracle's preprocessor; `None`
/// when it does not. The preprocessed text is written to a file in
/// `scratch`, never to stdout, where the runner would read the `:assert:`
/// strings of the source as assertions.
fn sv_clean(
    source: &str,
    iverilog: &Path,
    tests: &Path,
    file: &Path,
    scratch: &Path,
) -> Option<bool> {
    if iapyx_syntax::parse_systemverilog(source).is_ok() {
        return Some(true);
    }
    let out = scratch.join(file.file_name().unwrap());
    let status = Command::new(iverilog)
        .args(["-g2012", "-E", "-o"])
        .arg(&out)
        .arg("-I")
        .arg(file.parent().unwrap_or(tests))
        .arg(file.strip_prefix(tests).unwrap_or(file))
        .current_dir(tests)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);
    let text = fs::read_to_string(&out).unwrap_or_default();
    let _ = fs::remove_file(&out);
    (status && iapyx_syntax::parse_systemverilog(&text).is_ok()).then_some(false)
}

/// The first diagnostic of a source read as IEEE 1800, as one line.
fn first_diagnostic(source: &str) -> String {
    let parse = iapyx_syntax::parse_systemverilog(source);
    parse
        .render("test.sv")
        .lines()
        .next()
        .unwrap_or("no diagnostic")
        .to_string()
}
