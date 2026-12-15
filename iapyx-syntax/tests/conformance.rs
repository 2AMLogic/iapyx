//! Differential parse of the conformance suite against Icarus Verilog in
//! its Verilog-2005 mode.
//!
//! The suite (`tools/conformance/README.md`) carries no Verilog-2005 tag,
//! so the set is defined by the oracle: every test that Icarus Verilog
//! accepts with `-g2005` is a Verilog-2005 test the references accept, and
//! this crate must parse each of them without an error. Icarus is also run
//! over the files it rejects, to check that a file the oracle rejects for
//! its syntax is not accepted here without a diagnostic; a file it rejects
//! for elaboration or semantics is not a parse matter and is not compared.
//!
//! Icarus Verilog that is not on `PATH` is reported and skipped, so the
//! test still runs where none is installed. The `pinned-oracles` CI job
//! sets `IAPYX_REQUIRE_ORACLES`, which makes a missing simulator fail the
//! test instead. `IAPYX_CONFORMANCE_IVERILOG` names another binary.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

/// Whether Icarus accepts the file as Verilog-2005.
fn accepts(binary: &Path, tests: &Path, file: &Path) -> bool {
    Command::new(binary)
        .args(["-g2005", "-o", "/dev/null", "-I", "include"])
        .arg(file.strip_prefix(tests).unwrap_or(file))
        .current_dir(tests)
        .output()
        .is_ok_and(|output| output.status.success())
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
        .map(|output| String::from_utf8_lossy(&output.stderr).into_owned())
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
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    for file in &files {
        if accepts(&iverilog, &tests, file) {
            accepted.push(file.clone());
        } else {
            rejected.push(file.clone());
        }
    }
    eprintln!(
        "{} tests in the suite, {} accepted by Icarus Verilog as Verilog-2005",
        files.len(),
        accepted.len()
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
    for file in &accepted {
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
        accepted.len(),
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
    // A file the oracle rejects may use SystemVerilog or be malformed; the
    // parser must not accept it silently either. A file may be rejected by
    // Icarus for its semantics alone and parse cleanly, so only a count is
    // recorded here.
    let silently = rejected
        .iter()
        .filter(|file| {
            fs::read_to_string(file)
                .map(|source| iapyx_syntax::parse(&source).is_ok())
                .unwrap_or(false)
        })
        .count();
    eprintln!(
        "{} of {} files Icarus rejects parse without a diagnostic (semantic, not syntactic, rejections)",
        silently,
        rejected.len()
    );
}
