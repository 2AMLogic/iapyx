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
//! The test selects the simulator named by `IAPYX_CONFORMANCE_IVERILOG`
//! or the first executable `iverilog` on `PATH`. It skips when no
//! simulator is found. The `pinned-oracles` CI job sets
//! `IAPYX_REQUIRE_ORACLES`, which requires the selected simulator to
//! report the version in `tools/oracle/pins.toml`. The test includes
//! the version check and the `PATH` lookup from `tools/oracle/pin.rs` with
//! `#[path]`, as the differential suites do.
//! The files of [`MISREAD`] are the exception in the elaboration bucket:
//! SystemVerilog that the oracle reads as Verilog-2005 and this parser
//! rejects.
//!
//! The second test asks the same of IEEE 1800: of the directories of the
//! suite whose subject `parse_systemverilog` reads, every test that a
//! reference parses it must parse, against Icarus Verilog in its
//! `-g2012` mode and Verilator's lint. `IAPYX_CONFORMANCE_VERILATOR` names
//! that binary, and the files of [`SV_DEFERRED`] are the exception: a
//! construct of the verification half of the language that is not read
//! yet, of which the suite holds none at the pinned revision.
//!
//! The suite holds no chapter for checkers (§17), so the third test probes
//! their forms by hand ([`CHECKER_PROBES`]): every probe parses here, and a
//! probe a reference parses must. It holds no test of a member, a method
//! call or a select written after the argument list of a call either, so
//! the fourth test probes those forms by hand ([`POST_CALL_PROBES`]): every
//! probe parses here, Verilator reads each and Icarus Verilog refuses each
//! at syntax, as `docs/syntax.md` records. Nor one of a member or a method
//! call written after a parenthesized expression or after a cast, which the
//! fifth test probes by hand ([`PAREN_AND_CAST_PROBES`]) to the same
//! verdict. Nor one of a statement that opens with `(`: the sixth test
//! probes a method called on a receiver in parentheses by hand
//! ([`PAREN_STATEMENT_PROBES`]) to that verdict again, and the seventh
//! probes an assignment to the expression in parentheses or to a member of
//! it ([`PAREN_LVALUE_PROBES`]), which Annex A derives no left-hand side
//! for: refused here and by Icarus Verilog, and read by Verilator when the
//! left-hand side is a member, as `docs/syntax.md` records.

use std::collections::BTreeMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::thread;

#[path = "../../tools/oracle/pin.rs"]
mod oracle_pin;

#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

#[path = "../../tools/oracle/strip_comments.rs"]
mod oracle_strip_comments;

use oracle_scratch::Scratch;
use oracle_strip_comments::strip_comments;

/// Files Icarus Verilog reads as Verilog-2005 although they are
/// SystemVerilog. It reads the constructs of the later language in this
/// mode and refuses most of them with `requires SystemVerilog`, but a few
/// pass without a refusal: a declaration of one of its types is read as an
/// instantiation, `bit [7:0] a;` as an instance of a module type `bit`. The
/// elaborator then reports the unknown type, which looks like a valid file
/// that does not elaborate but is no evidence that the text is
/// Verilog-2005. Each entry is a file of the suite and the oracle's line
/// that shows the misreading; this parser rejects every one of them, as the
/// grammar of IEEE 1364-2005 requires. An assertion written `assert #0
/// (...)` it reads the same way, as an instance of a primitive `assert`
/// with a bare delay. This parser now reads that too, so those files are
/// among the files required to parse. The grammar does not derive them: a
/// `udp_instance` has at least two terminals. This parser counts them only
/// where the instantiation carries a drive strength, which a module
/// instance cannot have; a bare `#` may be a module's parameter value, so
/// `assert #0 (...)` is not counted (#1013).
const MISREAD: [(&str, &str); 7] = [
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
    select_oracle(
        "iverilog",
        env::var_os("IAPYX_CONFORMANCE_IVERILOG"),
        env::var_os("PATH"),
        env::var_os("IAPYX_REQUIRE_ORACLES").is_some(),
    )
}

/// Resolve the override or find the first executable for the oracle on `PATH`.
/// Look up bare command names on `PATH` and resolve explicit relative paths
/// from the caller's directory. Make the result absolute so the suite can
/// run it from its own directory, preserving the filename the pinned
/// launchers read to identify the simulator. In required mode, check the
/// selected simulator against the version pin.
fn select_oracle(
    tool: &str,
    named: Option<OsString>,
    path: Option<OsString>,
    required: bool,
) -> Option<PathBuf> {
    let found = match named {
        // A bare name is a command, looked up on `PATH` as a spawn would.
        Some(name) if Path::new(&name).components().count() == 1 && !name.is_empty() => {
            oracle_pin::find_tool(&name, path.as_deref())?
        }
        Some(name) => PathBuf::from(name),
        None => oracle_pin::find_tool(OsStr::new(tool), path.as_deref())?,
    };
    let found = std::path::absolute(&found).unwrap_or(found);
    if required {
        oracle_pin::check_pin(tool, found.as_os_str());
    }
    Some(found)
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
    let scratch = Scratch::new("iapyx-syntax-conformance", "verilog-2005");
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
            let out = scratch.path().join(file.file_name().unwrap());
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

/// The directories of the suite whose subject `parse_systemverilog` reads,
/// the synthesizable half of IEEE 1800 and its verification half, each
/// with what it covers. The suite numbers its chapters by the clauses its
/// tests cite; it holds no chapter for checkers (§17), functional coverage
/// (§19) or the direct programming interface (§35).
const SV_SCOPE: [(&str, &str); 29] = [
    ("chapter-5", "lexical conventions: time literals, structure and array literals, attributes"),
    ("chapter-6", "data types"),
    ("chapter-7", "aggregate data types: structures, unions, packed, unpacked, dynamic, associative and queue arrays"),
    ("chapter-8", "classes: properties, methods, constructors, inheritance, interface classes and parameterized classes"),
    ("chapter-9", "processes"),
    ("chapter-10", "assignment statements"),
    ("chapter-11", "operators and expressions"),
    ("chapter-12", "procedural programming statements"),
    ("chapter-13", "tasks and functions"),
    ("chapter-14", "clocking blocks"),
    ("chapter-15", "mailboxes, semaphores and named events"),
    ("chapter-16", "assertions: immediate and concurrent, properties and sequences"),
    ("chapter-18", "constraints and randomization: constraint blocks, dist, solve before, randcase and randsequence"),
    ("chapter-20", "utility system tasks and functions"),
    ("chapter-21", "input and output system tasks and functions"),
    ("chapter-23", "module definitions"),
    ("chapter-24", "program blocks"),
    ("chapter-25", "interfaces"),
    ("chapter-26", "packages"),
    ("generic/desc", "descriptions under compiler directives"),
    ("generic/empty", "files whose content is empty or excluded by a directive"),
    ("generic/number", "number literals in parameters"),
    ("generic/preproc", "text macros"),
    ("generic/struct", "structures"),
    ("generic/typedef", "type definitions"),
    ("generic/union", "unions"),
    ("generic/class", "classes and parameterized classes"),
    ("generic/iface", "interface classes"),
    ("generic/member", "the members of a class: properties, methods and constructors"),
];

/// Files of those directories that a reference parses and this parser
/// rejects as written, because they use a construct this parser does not
/// read yet. Each entry is a file of the suite and the keyword the file
/// uses; an entry whose file no longer needs it is reported, so the list
/// only shrinks. Empty at the pinned revision.
const SV_DEFERRED: [(&str, &str); 0] = [];

fn verilator() -> Option<PathBuf> {
    select_oracle(
        "verilator",
        env::var_os("IAPYX_CONFORMANCE_VERILATOR"),
        env::var_os("PATH"),
        env::var_os("IAPYX_REQUIRE_ORACLES").is_some(),
    )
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

/// What Verilator does with a file, and whether what it reports after
/// parsing is a construct it does not support, its `%Error-UNSUPPORTED`.
fn sv_verilator_detailed(binary: &Path, tests: &Path, file: &Path) -> (Outcome, bool) {
    let source =
        fs::read_to_string(file).unwrap_or_else(|error| panic!("read {}: {error}", file.display()));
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
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("run {} on {}: {error}", binary.display(), file.display()));
    if output.status.success() {
        return (Outcome::Parses, false);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.code() == Some(1) && stderr.contains("%Error"),
        "{} failed to lint {} ({}): {stderr}",
        binary.display(),
        file.display(),
        output.status
    );
    let syntax = stderr
        .lines()
        .any(|line| line.contains("%Error") && line.contains("syntax error"));
    let unsupported = stderr
        .lines()
        .any(|line| line.contains("%Error-UNSUPPORTED"));
    if syntax {
        (Outcome::SyntaxError, unsupported)
    } else {
        (Outcome::ElaborationFailure, unsupported)
    }
}

/// What Verilator does with a file: its lint reads the whole grammar and
/// reports a syntax error as such, and everything it refuses after parsing,
/// an unsupported construct or a type it cannot elaborate, as another
/// error.
fn sv_verilator(binary: &Path, tests: &Path, file: &Path) -> Outcome {
    sv_verilator_detailed(binary, tests, file).0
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
            .unwrap_or_else(|error| panic!("read the version of {}: {error}", binary.display()));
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
    let scratch = Scratch::new("iapyx-syntax-conformance", "sv");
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
        } else if sv_clean(&source, &iverilog, &tests, &file, scratch.path()).is_some() {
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
        let clean = sv_clean(&source, &iverilog, &tests, file, scratch.path());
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
}

// ---- checkers (§17) ---------------------------------------------------------
//
// The suite holds no chapter for checkers, so their forms are probed by
// hand. Each probe of `CHECKER_PROBES` is a checker with what it exercises,
// and the references read it in their SystemVerilog modes, as above: a
// probe a reference parses must parse here. What a reference reports is
// kept apart, because it says different things about a form. A syntax error
// refuses the form. Verilator's unsupported construct, its
// `%Error-UNSUPPORTED`, and its other errors come after a parse that
// succeeded, so the probe counts as parsed; the two are recorded apart
// here, and in `docs/syntax.md`.

/// Probes of the checker of §17 (§A.1.8), each with what it exercises.
const CHECKER_PROBES: &[(&str, &str)] = &[
    (
        "a checker at the compilation-unit scope, its ports, an assertion and its end label",
        "checker check_valid(input bit clk, input bit valid);\n\
         assert property (@(posedge clk) valid);\n\
         endchecker : check_valid\n\
         module top(input bit clk, valid);\n\
         check_valid u(clk, valid);\n\
         endmodule\n",
    ),
    (
        "a checker in a module, with no end label",
        "module top(input logic a);\n\
         checker c;\n\
         int x;\n\
         endchecker\n\
         int y;\n\
         endmodule\n",
    ),
    (
        "ports of each direction and formal type, with an attribute and a packed dimension",
        "checker c ((* keep *) input logic [3:0] a, output bit b, untyped u, sequence s, \
         property p, logic q);\n\
         int x;\n\
         endchecker : c\n\
         module top(input logic [3:0] a, output bit b);\n\
         c u1(a, b, a, a, a, a);\n\
         endmodule\n",
    ),
    (
        "port defaults: a constant, a port's name, a sequence and a property",
        "checker c (input logic a, input logic b = 0, input logic c = a, \
         input logic d = a ##1 b, input logic e = a |-> b);\n\
         int x;\n\
         endchecker : c\n\
         module top(input logic a);\n\
         c u1(a);\n\
         endmodule\n",
    ),
    (
        "an event-expression port default",
        "checker c(input bit clk, input event ev = posedge clk);\n\
         endchecker\n\
         module top(input bit clk); c u(clk); endmodule\n",
    ),
    (
        "initial, always_ff, final and continuous assignment in a checker",
        "checker c(input bit clk, input bit a);\n\
         bit x, y;\n\
         initial x = 0;\n\
         always_ff @(posedge clk) x <= a;\n\
         final $display(\"done\");\n\
         assign y = x;\n\
         endchecker\n\
         module top(input bit clk, a); c u(clk, a); endmodule\n",
    ),
    (
        "a named checker instance in a checker",
        "checker child(input bit a); endchecker\n\
         checker c(input bit a); child u(a); endchecker\n\
         module top(input bit a); c u(a); endmodule\n",
    ),
    (
        "an empty checker item",
        "checker c; ; endchecker\n\
         module top; c u(); endmodule\n",
    ),
    (
        "an elaboration system task and a rand declaration in checker generate blocks",
        "checker c;\n\
         if (1) begin : g1 $info(\"checking\"); end\n\
         if (1) begin : g2 rand bit x; end\n\
         endchecker\n\
         module top; c u(); endmodule\n",
    ),
    (
        "a random variable",
        "checker c (input logic a);\n\
         rand int r;\n\
         int x;\n\
         endchecker : c\n\
         module top(input logic a);\n\
         c u1(a);\n\
         endmodule\n",
    ),
    (
        "data declarations: const, static, var, a typedef, a named type, an unpacked \
         dimension and a queue",
        "checker c (input logic a);\n\
         int x;\n\
         const int k = 1;\n\
         static int s;\n\
         var logic v;\n\
         typedef logic [7:0] byte_t;\n\
         byte_t b;\n\
         byte_t arr [4];\n\
         int q[$];\n\
         endchecker : c\n\
         module top(input logic a);\n\
         c u1(a);\n\
         endmodule\n",
    ),
    (
        "a `nettype` declaration",
        "checker c (input logic a);\n\
         nettype logic nt;\n\
         int x;\n\
         endchecker : c\n\
         module top(input logic a);\n\
         c u1(a);\n\
         endmodule\n",
    ),
    (
        "an `event` variable",
        "checker c (input logic a);\n\
         event e;\n\
         int x;\n\
         endchecker : c\n\
         module top(input logic a);\n\
         c u1(a);\n\
         endmodule\n",
    ),
    (
        "a package import and the type it brings",
        "package p;\n\
         typedef int word_t;\n\
         endpackage : p\n\
         checker c (input logic a);\n\
         import p::*;\n\
         word_t w;\n\
         endchecker : c\n\
         module top(input logic a);\n\
         c u1(a);\n\
         endmodule\n",
    ),
    (
        "a function with its lifetime and its end label",
        "checker c (input logic a);\n\
         function automatic int f(int y);\n\
         return y + 1;\n\
         endfunction : f\n\
         int x;\n\
         endchecker : c\n\
         module top(input logic a);\n\
         c u1(a);\n\
         endmodule\n",
    ),
    (
        "a checker in a checker",
        "checker outer (input logic a);\n\
         checker inner (input logic b);\n\
         int x;\n\
         endchecker : inner\n\
         int y;\n\
         endchecker : outer\n\
         module top(input logic a);\n\
         outer u1(a);\n\
         endmodule\n",
    ),
    (
        "a property and a sequence declared in the body, with ports",
        "checker c (input logic clk, input logic a);\n\
         sequence s1 (logic x);\n\
         x ##1 !x;\n\
         endsequence : s1\n\
         property p1 (logic x);\n\
         @(posedge clk) x |=> !x;\n\
         endproperty : p1\n\
         int y;\n\
         endchecker : c\n\
         module top(input logic clk, a);\n\
         c u1(clk, a);\n\
         endmodule\n",
    ),
    (
        "`let` declarations in the body and a use of each",
        "checker c (input logic clk, input logic a);\n\
         let is_hi(x) = x == 1;\n\
         let big = a > 2;\n\
         a2: assert property (@(posedge clk) is_hi(a));\n\
         a3: assert property (@(posedge clk) big);\n\
         endchecker : c\n\
         module top(input logic clk, a);\n\
         c u1(clk, a);\n\
         endmodule\n",
    ),
    (
        "a covergroup with a coverage option, bins and a cross",
        "checker c (input logic clk, input logic [1:0] a);\n\
         covergroup cg @(posedge clk);\n\
         option.per_instance = 1;\n\
         cp: coverpoint a { bins lo = {[0:1]}; bins hi = {[2:3]}; }\n\
         x: cross cp, cp { ignore_bins i = binsof(cp) intersect {0}; }\n\
         endgroup : cg\n\
         int y;\n\
         endchecker : c\n\
         module top(input logic clk, input logic [1:0] a);\n\
         c u1(clk, a);\n\
         endmodule\n",
    ),
    (
        "a genvar, and the generate constructs: a loop, a conditional, a case and a region",
        "checker c (input logic clk, input logic a);\n\
         genvar i;\n\
         for (i = 0; i < 2; i++) begin : g\n\
         int x;\n\
         end\n\
         if (1) begin : h\n\
         int y;\n\
         end else begin : k\n\
         int z;\n\
         end\n\
         case (1) 1: begin : c1 int w; end default: begin : c2 int v; end endcase\n\
         generate\n\
         int q;\n\
         endgenerate\n\
         for (genvar j = 0; j < 2; j++) begin : g2\n\
         assert property (@(posedge clk) a);\n\
         end\n\
         endchecker : c\n\
         module top(input logic clk, a);\n\
         c u1(clk, a);\n\
         endmodule\n",
    ),
    (
        "a default disable condition, a clocking block, a default clocking block and a \
         global one",
        "checker c (input logic clk, input logic rst);\n\
         int x;\n\
         default disable iff rst;\n\
         clocking cb @(posedge clk); input x; endclocking\n\
         default clocking db @(posedge clk); input x; endclocking\n\
         global clocking gb @(posedge clk); endclocking\n\
         a1: assert property (@(posedge clk) x);\n\
         endchecker : c\n\
         module top(input logic clk, rst);\n\
         c u1(clk, rst);\n\
         endmodule\n",
    ),
    (
        "assertions in the body: a labelled concurrent assertion, deferred immediate \
         assertions, and the cover, assume and restrict forms",
        "checker c (input logic clk, input logic a);\n\
         int x;\n\
         a1: assert property (@(posedge clk) a) else $error(\"no\");\n\
         assert #0 (x == 0);\n\
         c1: cover final (a);\n\
         restrict property (@(posedge clk) a);\n\
         cover property (@(posedge clk) !a);\n\
         assume property (@(posedge clk) a);\n\
         endchecker : c\n\
         module top(input logic clk, a);\n\
         c u1(clk, a);\n\
         endmodule\n",
    ),
    (
        "the elaboration system tasks",
        "checker c (input logic a);\n\
         $error(\"in checker\");\n\
         $warning(\"w\");\n\
         $fatal(1, \"bye\");\n\
         $info(\"hi\");\n\
         $fatal;\n\
         endchecker : c\n\
         module top(input logic a);\n\
         c u1(a);\n\
         endmodule\n",
    ),
    (
        "an empty checker, with and without empty parentheses",
        "checker c;\n\
         endchecker\n\
         checker d ();\n\
         endchecker : d\n\
         module top;\n\
         c u1();\n\
         endmodule\n",
    ),
    (
        "attributes on the declaration, on a port and on an item",
        "(* kind = \"chk\" *)\n\
         checker c ((* keep *) input logic clk, input logic a);\n\
         (* note *) int x;\n\
         (* keep *) a1: assert property (@(posedge clk) a);\n\
         endchecker : c\n\
         module top(input logic clk, a);\n\
         c u1(clk, a);\n\
         endmodule\n",
    ),
    (
        "a checker declared in a generate block of a module",
        "module top(input logic a);\n\
         if (1) begin : g\n\
         checker d (input logic b);\n\
         int y;\n\
         endchecker : d\n\
         d u2(a);\n\
         end\n\
         int x;\n\
         endmodule\n",
    ),
];

/// What a reference does with a probe.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    /// Parsed, and nothing reported.
    Clean,
    /// Parsed, and then reported as a construct the reference does not support.
    Unsupported,
    /// Parsed, and then refused by a stage after parsing.
    Later,
    /// Refused for its syntax.
    SyntaxError,
}

impl Verdict {
    /// Whether the reference's parser read the probe.
    fn parsed(self) -> bool {
        !matches!(self, Verdict::SyntaxError)
    }
}

/// What Icarus Verilog does with a probe.
fn probe_icarus(binary: &Path, scratch: &Path, file: &Path) -> Verdict {
    match sv_icarus(binary, scratch, file) {
        Outcome::Parses => Verdict::Clean,
        Outcome::SyntaxError => Verdict::SyntaxError,
        Outcome::ElaborationFailure => Verdict::Later,
    }
}

/// What Verilator does with a probe.
fn probe_verilator(binary: &Path, scratch: &Path, file: &Path) -> Verdict {
    match sv_verilator_detailed(binary, scratch, file) {
        (Outcome::Parses, _) => Verdict::Clean,
        (Outcome::SyntaxError, _) => Verdict::SyntaxError,
        (Outcome::ElaborationFailure, true) => Verdict::Unsupported,
        (Outcome::ElaborationFailure, false) => Verdict::Later,
    }
}

/// Assignment alternatives are grammar productions, including in statements
/// a constant function skips (IEEE 1800-2017 A.2.4, A.6.2, A.6.7.1).
#[test]
fn pattern_entries_and_dynamic_array_allocations_match_the_reference_parsers() {
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let scratch = Scratch::new("iapyx-syntax-conformance", "assignment-alternatives");
    let file = scratch.path().join("top.sv");
    for (statement, valid) in [
        ("a = '{1, 2};", true),
        ("if (0) a = '{1, default: 0};", false),
        ("d = new[2];", true),
        ("d = new[3](d);", true),
        ("d = (new[2]);", false),
        ("if (0) n = 1 + new[2];", false),
    ] {
        let source = format!(
            "module top; function automatic int f(); int a[2]; int d[]; int n; \
             {statement} return 1; endfunction endmodule\n"
        );
        assert_eq!(
            iapyx_syntax::parse_systemverilog(&source).is_ok(),
            valid,
            "{statement}"
        );
        fs::write(&file, &source).unwrap();
        for (tool, result) in [
            ("Icarus", probe_icarus(&iverilog, scratch.path(), &file)),
            (
                "Verilator",
                probe_verilator(&verilator, scratch.path(), &file),
            ),
        ] {
            assert_eq!(result.parsed(), valid, "{tool}: {statement}: {result:?}");
        }
    }
}

/// A module holds a module and an interface (IEEE 1800-2017 §23.4, A.1.4
/// `non_port_module_item`), and the parser reads each. The references
/// disagree on all three probes. Icarus Verilog reads both declarations and
/// instantiates the module without ports once, yet names no nested module
/// in an instantiation: `inner i();` is an unknown module type to its
/// elaboration. Verilator parses each and reports it as a construct it does
/// not support.
#[test]
fn nested_modules_and_interfaces_against_the_references() {
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let scratch = Scratch::new("iapyx-syntax-conformance", "nested-declarations");
    let file = scratch.path().join("probe.sv");
    let module = "module inner;\n    initial $display(\"inner\");\n  endmodule";
    for (source, icarus) in [
        (
            format!("module top;\n  {module}\nendmodule\n"),
            Verdict::Clean,
        ),
        (
            format!("module top;\n  {module}\n  inner i();\nendmodule\n"),
            Verdict::Later,
        ),
        (
            "module top;\n  interface inner; endinterface\nendmodule\n".to_string(),
            Verdict::Clean,
        ),
    ] {
        let parsed = iapyx_syntax::parse_systemverilog(&source);
        assert!(parsed.is_ok(), "{source}\n{}", parsed.render("probe.sv"));
        fs::write(&file, &source).unwrap();
        assert_eq!(
            probe_icarus(&iverilog, scratch.path(), &file),
            icarus,
            "{source}"
        );
        assert_eq!(
            probe_verilator(&verilator, scratch.path(), &file),
            Verdict::Unsupported,
            "{source}"
        );
    }
}

#[test]
fn extern_headers_against_the_references() {
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let scratch = Scratch::new("iapyx-syntax-conformance", "extern-headers");
    let file = scratch.path().join("probe.sv");
    for (keyword, end) in [
        ("module", "endmodule"),
        ("macromodule", "endmodule"),
        ("interface", "endinterface"),
        ("program", "endprogram"),
    ] {
        let header = format!("extern {keyword} dut(input logic a);");
        let definition = format!("{keyword} dut(input logic a); {end}");
        let mut probes = vec![
            (
                format!("{header}\n{definition}\nmodule top; dut u(1'b1); endmodule"),
                Verdict::Clean,
            ),
            (
                format!("module top; {header} endmodule"),
                Verdict::Unsupported,
            ),
        ];
        if matches!(keyword, "interface" | "program") {
            probes.push((
                format!("interface host; {header} endinterface\nmodule top; endmodule"),
                Verdict::Unsupported,
            ));
        }
        for (source, verdict) in probes {
            let parsed = iapyx_syntax::parse_systemverilog(&source);
            assert!(parsed.is_ok(), "{source}\n{}", parsed.render("probe.sv"));
            fs::write(&file, &source).unwrap();
            assert_eq!(
                probe_icarus(&iverilog, scratch.path(), &file),
                Verdict::SyntaxError,
                "{source}"
            );
            assert_eq!(
                probe_verilator(&verilator, scratch.path(), &file),
                verdict,
                "{source}"
            );
        }
    }
}

#[test]
fn every_checker_probe_a_reference_parses_is_parsed() {
    // The forms the checker row of the coverage table claims are read,
    // references or not.
    let mut unread = Vec::new();
    for &(name, source) in CHECKER_PROBES {
        let parsed = iapyx_syntax::parse_systemverilog(source);
        if !parsed.is_ok() || parsed.syntax().text() != source {
            unread.push(format!("{name}:\n{}", parsed.render("probe.sv")));
        }
    }
    assert!(
        unread.is_empty(),
        "checker probes this parser does not read:\n{}",
        unread.join("\n")
    );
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
    let scratch = Scratch::new("iapyx-syntax-conformance", "checkers");
    let mut failures = Vec::new();
    for (index, (name, source)) in CHECKER_PROBES.iter().enumerate() {
        let file = scratch.path().join(format!("probe{index}.sv"));
        fs::write(&file, source).unwrap();
        let icarus = probe_icarus(&iverilog, scratch.path(), &file);
        let verilator = probe_verilator(&verilator, scratch.path(), &file);
        let _ = fs::remove_file(&file);
        eprintln!("  {name}: Icarus Verilog {icarus:?}, Verilator {verilator:?}");
        if icarus.parsed() || verilator.parsed() {
            let parsed = iapyx_syntax::parse_systemverilog(source);
            if !parsed.is_ok() {
                failures.push(format!(
                    "{name}: {}",
                    parsed.render("probe.sv").lines().next().unwrap_or_default()
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} checker probes a reference parses did not parse:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---- a member, a method call or a select after a call (§A.8.1) ---------------
//
// The suite holds no test of a member, a method call or a select written
// after the argument list of a call either, so those forms are probed by
// hand too. The references part on every one of them: Verilator reads the
// form and Icarus Verilog reports a syntax error at it, so the grammar of
// Annex A decides and Verilator is the reference for the forms, as
// `docs/syntax.md` records. Each probe parses here, Verilator reads it and
// Icarus Verilog refuses it at syntax; a reference that changes its verdict
// moves the form out of that record.

/// Probes of what follows the argument list of a call in IEEE 1800 (§A.8.1
/// `primary`), each with what it exercises.
const POST_CALL_PROBES: &[(&str, &str)] = &[
    (
        "a member of the result of a call",
        "class C; int x; endclass\n\
         function C make(); make = new; endfunction\n\
         module top; initial $display(make().x); endmodule\n",
    ),
    (
        "a method called on the result of a call, a member of it selected, a \
         method call selected, and the chain as a statement",
        "class D; int z[3]; function int g(input int a); g = a; endfunction endclass\n\
         class C; function D f(input int a); f = new; endfunction endclass\n\
         module top;\n\
         C u;\n\
         initial begin\n\
         $display(u.f(1).g(2));\n\
         $display(u.f(3).z[1]);\n\
         $display(u.f(5).g(6)[1]);\n\
         u.f(7).g(8);\n\
         end\n\
         endmodule\n",
    ),
    (
        "a select of the result of a call, in an expression and in the \
         initializer of a net",
        "module top;\n\
         function int f(input int a); f = a; endfunction\n\
         wire [3:0] w = f(32'hA5)[3:0];\n\
         initial $display(f(32'hA5)[7:4]);\n\
         endmodule\n",
    ),
    (
        "a member named by a keyword",
        "module top;\n\
         typedef int q_t[$];\n\
         function q_t bag(); bag = {1, 2}; endfunction\n\
         initial $display(bag().unique);\n\
         endmodule\n",
    ),
    (
        "a `with` clause after a method called on the result of a call",
        "module top;\n\
         typedef int q_t[$];\n\
         function q_t bag(); bag = {1, 2}; endfunction\n\
         initial $display(bag().sum() with (item > 0));\n\
         endmodule\n",
    ),
    (
        "a select of the result of a system call",
        "module top; int n; initial $display($clog2(n)[0]); endmodule\n",
    ),
    (
        "a select of the result of a call through a package",
        "package p; function int f(int x); return x; endfunction endpackage\n\
         module top; initial $display(p::f(1)[3:0]); endmodule\n",
    ),
    (
        "an enum method and an enum query called on the result of a call",
        "typedef enum { A, B } e_t;\n\
         module top;\n\
         function e_t pick(); return B; endfunction\n\
         initial begin\n\
         $display(pick().next());\n\
         $display(pick().num);\n\
         end\n\
         endmodule\n",
    ),
    (
        "an attribute instance before the argument list of a method called on \
         the result of a call",
        "class D; int z[3]; function int g(input int a); g = a; endfunction endclass\n\
         class C; function D f(input int a); f = new; endfunction endclass\n\
         module top;\n\
         C u;\n\
         initial $display(u.f(1).g (* keep *) (2));\n\
         endmodule\n",
    ),
    (
        "a method called on the result of a call, as a sequence match item",
        "class D; function void t(int x); endfunction endclass\n\
         class C; function D f(); f = new; endfunction endclass\n\
         module top;\n\
         logic a, b, clk;\n\
         C u;\n\
         assert property (@(posedge clk) (a, u.f().t(2)) |-> b);\n\
         endmodule\n",
    ),
    (
        "a chain of calls",
        "class C; int z[3]; function C f(int a); f = new; endfunction endclass\n\
         module top;\n\
         C u;\n\
         initial $display(u.f(1).f(2).z[1]);\n\
         endmodule\n",
    ),
];

#[test]
fn every_probe_of_a_suffix_after_a_call_is_read_as_the_references_part() {
    let mut unread = Vec::new();
    for &(name, source) in POST_CALL_PROBES {
        let parsed = iapyx_syntax::parse_systemverilog(source);
        if !parsed.is_ok() || parsed.syntax().text() != source {
            unread.push(format!("{name}:\n{}", parsed.render("probe.sv")));
        }
    }
    assert!(
        unread.is_empty(),
        "probes of a member, a method call or a select after a call that this parser \
         does not read:\n{}",
        unread.join("\n")
    );
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        eprintln!("skipped: Icarus Verilog or Verilator is not on PATH");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let scratch = Scratch::new("iapyx-syntax-conformance", "post-call");
    let mut moved = Vec::new();
    for (index, (name, source)) in POST_CALL_PROBES.iter().enumerate() {
        let file = scratch.path().join(format!("probe{index}.sv"));
        fs::write(&file, source).unwrap();
        let icarus = probe_icarus(&iverilog, scratch.path(), &file);
        let verilator = probe_verilator(&verilator, scratch.path(), &file);
        let _ = fs::remove_file(&file);
        eprintln!("  {name}: Icarus Verilog {icarus:?}, Verilator {verilator:?}");
        if !verilator.parsed() {
            moved.push(format!(
                "{name}: Verilator reports {verilator:?} and does not read the form"
            ));
        }
        if icarus.parsed() {
            moved.push(format!(
                "{name}: Icarus Verilog reports {icarus:?} and reads the form"
            ));
        }
    }
    assert!(
        moved.is_empty(),
        "the references no longer part on a suffix after a call as `docs/syntax.md` \
         records:\n{}",
        moved.join("\n")
    );
}

// ---- a member or a method call after parentheses or a cast (§A.8.1, §6.24) ---
//
// The parentheses are the expression they enclose, and a cast has the type
// written before its apostrophe, so a member after either is read as the
// member of a value of that type is. The suite holds no test of the forms,
// so they are probed by hand as the suffixes of a call are: the references
// part on each, Verilator reading it and Icarus Verilog refusing it at
// syntax, so Verilator is the reference, as `docs/syntax.md` records. Every
// probe parses here, Verilator reads it and Icarus Verilog refuses it at
// syntax.

/// Probes of a member or a method call written after a parenthesized
/// expression or after a cast in IEEE 1800 (§A.8.1 `primary`; §6.24), each
/// with what it exercises.
const PAREN_AND_CAST_PROBES: &[(&str, &str)] = &[
    (
        "a member of a parenthesized name, of a name in parentheses within \
         parentheses and of an indexed element in parentheses",
        "typedef struct packed {int a; int b;} s_t;\n\
         module top;\n\
         s_t v;\n\
         s_t arr[4];\n\
         initial $display((v).a, ((v)).b, (arr[0]).a);\n\
         endmodule\n",
    ),
    (
        "a method called on a parenthesized handle, a method called on its \
         result and a member of a parenthesized call result",
        "class D; int z[3]; function int g(input int a); g = a; endfunction endclass\n\
         class C; int x; function D f(input int a); f = new; endfunction endclass\n\
         function C make(); make = new; endfunction\n\
         module top;\n\
         C c;\n\
         initial begin\n\
         $display((c).f(1).g(2));\n\
         $display((make()).x);\n\
         end\n\
         endmodule\n",
    ),
    (
        "a member of a cast, read in the type the cast names, and of a cast \
         in parentheses",
        "typedef struct packed {int a; int b;} s_t;\n\
         module top;\n\
         int y;\n\
         wire [31:0] w = s_t'(y).a;\n\
         initial $display(s_t'(y).b, (s_t'(y)).a);\n\
         endmodule\n",
    ),
    (
        "a member of a cast the type does not have, which the reference \
         reads and then refuses",
        "typedef struct packed {int a; int b;} s_t;\n\
         module top;\n\
         int y;\n\
         initial $display(s_t'(y).nope);\n\
         endmodule\n",
    ),
    (
        "a member after parentheses in a property, and a method called \
         through parentheses as a sequence match item",
        "typedef struct packed {int a; int b;} s_t;\n\
         class C; function void t(int x); endfunction endclass\n\
         module top(input logic clk, a, b);\n\
         C h;\n\
         s_t s;\n\
         sequence q; first_match(a, (h).t(2)); endsequence\n\
         assert property (@(posedge clk) (s).a |-> b);\n\
         endmodule\n",
    ),
];

#[test]
fn every_probe_of_a_member_after_parentheses_or_a_cast_is_read_as_the_references_part() {
    let mut unread = Vec::new();
    for &(name, source) in PAREN_AND_CAST_PROBES {
        let parsed = iapyx_syntax::parse_systemverilog(source);
        if !parsed.is_ok() || parsed.syntax().text() != source {
            unread.push(format!("{name}:\n{}", parsed.render("probe.sv")));
        }
    }
    assert!(
        unread.is_empty(),
        "probes of a member or a method call after parentheses or a cast that this parser \
         does not read:\n{}",
        unread.join("\n")
    );
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        eprintln!("skipped: Icarus Verilog or Verilator is not on PATH");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let scratch = Scratch::new("iapyx-syntax-conformance", "paren-cast");
    let mut moved = Vec::new();
    for (index, (name, source)) in PAREN_AND_CAST_PROBES.iter().enumerate() {
        let file = scratch.path().join(format!("probe{index}.sv"));
        fs::write(&file, source).unwrap();
        let icarus = probe_icarus(&iverilog, scratch.path(), &file);
        let verilator = probe_verilator(&verilator, scratch.path(), &file);
        let _ = fs::remove_file(&file);
        eprintln!("  {name}: Icarus Verilog {icarus:?}, Verilator {verilator:?}");
        if !verilator.parsed() {
            moved.push(format!(
                "{name}: Verilator reports {verilator:?} and does not read the form"
            ));
        }
        if icarus.parsed() {
            moved.push(format!(
                "{name}: Icarus Verilog reports {icarus:?} and reads the form"
            ));
        }
    }
    assert!(
        moved.is_empty(),
        "the references no longer part on a member after parentheses or a cast as \
         `docs/syntax.md` records:\n{}",
        moved.join("\n")
    );
}

// ---- a statement that opens with a parenthesis (A.6.2, A.6.9) ---
//
// The suite holds no test of a statement that opens with `(` either, so its
// forms are probed by hand. A method called on a receiver in parentheses is
// a subroutine call statement, whose argument list is optional: every probe
// parses here, Verilator reads it and Icarus Verilog refuses it at syntax,
// as for a member after parentheses in an expression. An assignment to the
// expression in parentheses or to a member of it has no left-hand side
// Annex A derives, a `variable_lvalue` (A.8.5), so this parser refuses it
// with a diagnostic, as Icarus Verilog does; Verilator reads the two forms
// whose left-hand side is a member and refuses the third, the disagreement
// `docs/syntax.md` records with the production that decides it.

/// Probes of a method called on a receiver in parentheses at the start of
/// a statement (A.6.9 `subroutine_call_statement`, A.8.2 `method_call`),
/// each with what it exercises.
const PAREN_STATEMENT_PROBES: &[(&str, &str)] = &[
    (
        "a method called on a parenthesized handle as a statement, with \
         an argument, with an empty list and without one",
        "class C; int x; function void m(); endfunction\n\
         function void n(int i); endfunction endclass\n\
         module top;\n\
         C c;\n\
         initial begin\n\
         (c).n(1);\n\
         ((c)).n(2);\n\
         (c).m();\n\
         (c).m;\n\
         end\n\
         endmodule\n",
    ),
    (
        "a method called on the result of a call in parentheses as a \
         statement, and a randomization of it with an inline constraint",
        "class C; int x; function void m(); endfunction endclass\n\
         function C make(); make = new; endfunction\n\
         module top;\n\
         initial begin\n\
         (make()).m();\n\
         (make()).randomize() with { x == 1; };\n\
         end\n\
         endmodule\n",
    ),
    (
        "a method called on a parenthesized min:typ:max expression",
        "class C; function void m(); endfunction endclass\n\
         module top; C a, b, c;\n\
         initial (a:b:c).m();\n\
         endmodule\n",
    ),
    (
        "a member of a parenthesized variable as a statement, which syntax \
         reads as a call and the reference refuses after parsing",
        "typedef struct packed {int a; int b;} s_t;\n\
         module top;\n\
         s_t v;\n\
         initial (v).a;\n\
         endmodule\n",
    ),
];

/// Probes of an assignment to the expression in parentheses or to a member
/// of it at the start of a statement, each with whether Verilator reads it.
const PAREN_LVALUE_PROBES: &[(&str, &str, bool)] = &[
    (
        "an assignment to a member of a parenthesized variable",
        "typedef struct packed {int a; int b;} s_t;\n\
         module top;\n\
         s_t v;\n\
         initial (v).a = 1;\n\
         endmodule\n",
        true,
    ),
    (
        "an assignment to a member of a parenthesized call result",
        "typedef struct packed {int a; int b;} s_t;\n\
         module top;\n\
         function s_t make(); s_t r; return r; endfunction\n\
         initial (make()).a = 1;\n\
         endmodule\n",
        true,
    ),
    (
        "an assignment to a parenthesized variable",
        "module top;\n\
         int a;\n\
         initial (a) = 1;\n\
         endmodule\n",
        false,
    ),
];

#[test]
fn a_method_called_on_a_parenthesized_receiver_is_read_as_the_references_part() {
    let mut unread = Vec::new();
    for &(name, source) in PAREN_STATEMENT_PROBES {
        let parsed = iapyx_syntax::parse_systemverilog(source);
        if !parsed.is_ok() || parsed.syntax().text() != source {
            unread.push(format!("{name}:\n{}", parsed.render("probe.sv")));
        }
    }
    assert!(
        unread.is_empty(),
        "probes of a method called on a receiver in parentheses as a statement that this parser \
         does not read:\n{}",
        unread.join("\n")
    );
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        eprintln!("skipped: Icarus Verilog or Verilator is not on PATH");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let scratch = Scratch::new("iapyx-syntax-conformance", "paren-statement");
    let mut moved = Vec::new();
    for (index, (name, source)) in PAREN_STATEMENT_PROBES.iter().enumerate() {
        let file = scratch.path().join(format!("probe{index}.sv"));
        fs::write(&file, source).unwrap();
        let icarus = probe_icarus(&iverilog, scratch.path(), &file);
        let verilator = probe_verilator(&verilator, scratch.path(), &file);
        let _ = fs::remove_file(&file);
        eprintln!("  {name}: Icarus Verilog {icarus:?}, Verilator {verilator:?}");
        if !verilator.parsed() {
            moved.push(format!(
                "{name}: Verilator reports {verilator:?} and does not read the form"
            ));
        }
        if icarus.parsed() {
            moved.push(format!(
                "{name}: Icarus Verilog reports {icarus:?} and reads the form"
            ));
        }
    }
    assert!(
        moved.is_empty(),
        "the references no longer part on a method called on a receiver in parentheses as a \
         statement as `docs/syntax.md` records:\n{}",
        moved.join("\n")
    );
}

#[test]
fn an_assignment_to_a_left_hand_side_in_parentheses_is_refused_as_the_references_part() {
    let mut read = Vec::new();
    for &(name, source, _) in PAREN_LVALUE_PROBES {
        let parsed = iapyx_syntax::parse_systemverilog(source);
        if !parsed
            .render("probe.sv")
            .contains("is not a left-hand side")
        {
            read.push(format!("{name}:\n{}", parsed.render("probe.sv")));
        }
    }
    assert!(
        read.is_empty(),
        "assignments to the expression in parentheses or to a member of it that this parser \
         does not report as having no left-hand side, which Annex A derives (A.8.5):\n{}",
        read.join("\n")
    );
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        eprintln!("skipped: Icarus Verilog or Verilator is not on PATH");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let scratch = Scratch::new("iapyx-syntax-conformance", "paren-lvalue");
    let mut moved = Vec::new();
    for (index, (name, source, verilator_reads)) in PAREN_LVALUE_PROBES.iter().enumerate() {
        let file = scratch.path().join(format!("probe{index}.sv"));
        fs::write(&file, source).unwrap();
        let icarus = probe_icarus(&iverilog, scratch.path(), &file);
        let verilator = probe_verilator(&verilator, scratch.path(), &file);
        let _ = fs::remove_file(&file);
        eprintln!("  {name}: Icarus Verilog {icarus:?}, Verilator {verilator:?}");
        if icarus.parsed() {
            moved.push(format!(
                "{name}: Icarus Verilog reports {icarus:?} and reads the form"
            ));
        }
        if verilator.parsed() != *verilator_reads {
            let recorded = if *verilator_reads {
                "reads the form"
            } else {
                "refuses the form"
            };
            moved.push(format!(
                "{name}: Verilator reports {verilator:?}, and `docs/syntax.md` records that it \
                 {recorded}"
            ));
        }
    }
    assert!(
        moved.is_empty(),
        "the references no longer part on an assignment to a left-hand side in parentheses as \
         `docs/syntax.md` records:\n{}",
        moved.join("\n")
    );
}

/// Closing labels: the name of the probe, its text, and whether this parser,
/// Icarus Verilog and Verilator read it. The label is one identifier (IEEE
/// 1800 A.1.2, A.5.1), so a scoped name and a keyword are refused.
/// Verilator takes the keyword `new` for an identifier here.
const END_LABEL_PROBES: &[(&str, &str, [bool; 3])] = &[
    (
        "a scoped label of a primitive",
        "primitive inv(output o, input i); table 0 : 1; 1 : 0; endtable\n\
         endprimitive : inv::wrong\n\
         module top(input i, output o); inv u(o, i); endmodule\n",
        [false, false, false],
    ),
    (
        "a keyword as the label of a primitive",
        "primitive \\new (output o, input i); table 0 : 1; 1 : 0; endtable\n\
         endprimitive : new\n\
         module top(input i, output o); \\new u(o, i); endmodule\n",
        [false, false, true],
    ),
    (
        "an escaped keyword as the label of a primitive",
        "primitive \\new (output o, input i); table 0 : 1; 1 : 0; endtable\n\
         endprimitive : \\new \n\
         module top(input i, output o); \\new u(o, i); endmodule\n",
        [true, true, true],
    ),
    (
        "an escaped `::` in the label of a primitive",
        "primitive \\inv::wrong (output o, input i); table 0 : 1; 1 : 0; endtable\n\
         endprimitive : \\inv::wrong \n\
         module top(input i, output o); \\inv::wrong u(o, i); endmodule\n",
        [true, true, true],
    ),
    (
        "a scoped label of a module",
        "module top; endmodule : top::wrong\n",
        [false, false, false],
    ),
    (
        "a scoped label of a function",
        "module top; function void f(); endfunction : f::wrong\nendmodule\n",
        [false, false, false],
    ),
    (
        "the label of a constructor",
        "module top; class c; function new(); endfunction : new endclass endmodule\n",
        [true, true, true],
    ),
];

#[test]
fn a_closing_label_is_one_identifier_as_the_references_part() {
    for &(name, source, [ours, _, _]) in END_LABEL_PROBES {
        let parsed = iapyx_syntax::parse_systemverilog(source);
        assert_eq!(parsed.is_ok(), ours, "{name}: {}", parsed.render("t.sv"));
    }
    let (Some(iverilog), Some(verilator)) = (iverilog(), verilator()) else {
        eprintln!("skipped: Icarus Verilog or Verilator is not on PATH");
        assert!(env::var_os("IAPYX_REQUIRE_ORACLES").is_none());
        return;
    };
    let scratch = Scratch::new("iapyx-syntax-conformance", "end-label");
    for (index, &(name, source, [_, icarus_reads, verilator_reads])) in
        END_LABEL_PROBES.iter().enumerate()
    {
        let file = scratch.path().join(format!("probe{index}.sv"));
        fs::write(&file, source).unwrap();
        let icarus = probe_icarus(&iverilog, scratch.path(), &file);
        let verilator = probe_verilator(&verilator, scratch.path(), &file);
        assert_eq!(icarus.parsed(), icarus_reads, "{name}: Icarus {icarus:?}");
        assert_eq!(
            verilator.parsed(),
            verilator_reads,
            "{name}: Verilator {verilator:?}"
        );
    }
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

/// The selection and the pin check of the test, through
/// [`select_oracle`] with the override and `PATH` given as arguments (the
/// process environment is shared by the parallel tests): both directions of
/// `IAPYX_CONFORMANCE_IVERILOG`, and a relative override.
#[cfg(unix)]
mod selected_binary {
    use super::{oracle_pin, select_oracle};
    use std::env;
    use std::ffi::OsString;
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::panic::catch_unwind;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use tempfile::TempDir;

    /// A directory holding an `iverilog` that reports `version` the way
    /// `iverilog -V` does.
    fn stub(version: &str) -> TempDir {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        // A concurrent spawn can inherit a writable descriptor to a freshly
        // written script and cause ETXTBSY. Only write the banner data here.
        fs::write(dir.path().join("version"), format!("{version}\n")).unwrap();
        symlink(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/iverilog-version.sh"),
            dir.path().join("iverilog"),
        )
        .unwrap();
        dir
    }

    fn pinned() -> String {
        oracle_pin::pinned_version("iverilog")
    }

    fn other() -> String {
        format!("{}.1", pinned())
    }

    /// `target` as a path relative to the working directory of the test.
    fn relative(target: &Path) -> PathBuf {
        let cwd = env::current_dir().unwrap();
        let mut common = 0;
        let (a, b): (Vec<_>, Vec<_>) = (cwd.components().collect(), target.components().collect());
        while common < a.len() && common < b.len() && a[common] == b[common] {
            common += 1;
        }
        let mut path = PathBuf::new();
        for _ in common..a.len() {
            path.push("..");
        }
        b[common..].iter().for_each(|part| path.push(part));
        path
    }

    fn run(
        named: Option<&Path>,
        path_dir: Option<&Path>,
        required: bool,
    ) -> std::thread::Result<Option<PathBuf>> {
        let named = named.map(|path| OsString::from(path.as_os_str()));
        let path = path_dir.map(|dir| OsString::from(dir.as_os_str()));
        catch_unwind(|| select_oracle("iverilog", named, path, required))
    }

    fn assert_pin_diagnostic<T: std::fmt::Debug>(result: std::thread::Result<T>, expected: &str) {
        let panic = result.expect_err("expected the pin check to fail");
        let message = panic.downcast_ref::<String>().expect("pin diagnostic");
        assert!(
            message.contains(expected),
            "unexpected diagnostic: {message}"
        );
    }

    fn assert_version_mismatch(result: std::thread::Result<Option<PathBuf>>) {
        assert_pin_diagnostic(
            result,
            &format!(
                "reports {}; tools/oracle/pins.toml pins {}",
                other(),
                pinned()
            ),
        );
    }

    #[test]
    fn required_verilator_must_launch_and_report_the_pin() {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let missing = dir.path().join("verilator");
        let reported = catch_unwind(|| {
            select_oracle(
                "verilator",
                Some(missing.clone().into_os_string()),
                None,
                true,
            )
        });
        assert_pin_diagnostic(reported, &format!("run {} --version:", missing.display()));

        let source = dir.path().join("probe.sv");
        fs::write(&source, "checker c; endchecker").unwrap();
        let lint = catch_unwind(|| super::probe_verilator(&missing, dir.path(), &source));
        assert_pin_diagnostic(
            lint,
            &format!("run {} on {}", missing.display(), source.display()),
        );
    }

    #[test]
    fn the_override_at_the_pin_passes_with_another_version_first_on_path() {
        let good = stub(&pinned());
        let bad = stub(&other());
        let binary = good.path().join("iverilog");
        let selected = run(Some(&binary), Some(bad.path()), true).unwrap();
        assert_eq!(selected, Some(binary));
    }

    #[test]
    fn the_override_at_another_version_fails_with_the_pin_first_on_path() {
        let bad = stub(&other());
        let good = stub(&pinned());
        assert_version_mismatch(run(
            Some(&bad.path().join("iverilog")),
            Some(good.path()),
            true,
        ));
    }

    #[test]
    fn the_first_iverilog_on_path_is_checked_without_an_override() {
        let bad = stub(&other());
        let good = stub(&pinned());
        assert_version_mismatch(run(None, Some(bad.path()), true));
        assert_eq!(
            run(None, Some(good.path()), true).unwrap(),
            Some(good.path().join("iverilog"))
        );
    }

    #[test]
    fn another_version_is_only_reported_when_oracles_are_not_required() {
        let bad = stub(&other());
        assert_eq!(
            run(None, Some(bad.path()), false).unwrap(),
            Some(bad.path().join("iverilog"))
        );
    }

    #[test]
    fn a_relative_override_is_made_absolute_and_runs_from_another_directory() {
        let dir = stub(&pinned());
        let given = relative(&dir.path().join("iverilog"));
        assert!(given.is_relative());
        let selected = run(Some(&given), None, true).unwrap().unwrap();
        assert!(selected.is_absolute());
        // The suite runs the binary from its own directory.
        let output = Command::new(&selected)
            .arg("-V")
            .current_dir("/")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&output.stdout).contains(&pinned()));
        // A relative override at another version is rejected too.
        let bad = stub(&other());
        let given = relative(&bad.path().join("iverilog"));
        assert_version_mismatch(run(Some(&given), None, true));
    }

    #[test]
    fn a_bare_override_name_is_looked_up_on_path() {
        let good = stub(&pinned());
        let bad = stub(&other());
        // `iverilog` names a command, not a file next to the test: it is the
        // first one on `PATH`, as before the override was made absolute.
        let both = env::join_paths([good.path(), bad.path()]).unwrap();
        let selected = run_with(Some("iverilog"), Some(&both), true).unwrap();
        assert_eq!(selected, Some(good.path().join("iverilog")));
        // Both lookups skip a file that cannot be executed.
        let nonexec = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let shadow = nonexec.path().join("iverilog");
        fs::write(&shadow, "").unwrap();
        fs::set_permissions(shadow, fs::Permissions::from_mode(0o644)).unwrap();
        let fallback = env::join_paths([nonexec.path(), good.path()]).unwrap();
        for name in [Some("iverilog"), None] {
            let selected = run_with(name, Some(&fallback), true).unwrap();
            assert_eq!(selected, Some(good.path().join("iverilog")));
        }
        // The command found on `PATH` is the one checked.
        let both = env::join_paths([bad.path(), good.path()]).unwrap();
        assert_version_mismatch(run_with(Some("iverilog"), Some(&both), true));
        // Not on `PATH` at all: nothing is selected.
        let empty = env::join_paths([bad.path().join("missing")]).unwrap();
        assert_eq!(
            run_with(Some("iverilog"), Some(&empty), true).unwrap(),
            None
        );
        // `./iverilog` stays a path relative to the caller's directory.
        let cwd = env::current_dir().unwrap();
        let selected = run_with(Some("./iverilog"), Some(&both), false).unwrap();
        assert_eq!(selected, Some(cwd.join("iverilog")));
    }

    fn run_with(
        named: Option<&str>,
        path: Option<&OsString>,
        required: bool,
    ) -> std::thread::Result<Option<PathBuf>> {
        let named = named.map(OsString::from);
        let path = path.cloned();
        catch_unwind(|| select_oracle("iverilog", named, path, required))
    }

    #[test]
    fn a_binary_that_prints_no_banner_fails() {
        let result = catch_unwind(|| oracle_pin::check_pin("iverilog", "/bin/true".as_ref()));
        assert_pin_diagnostic(result, "/bin/true -V prints no version banner");
    }
}
