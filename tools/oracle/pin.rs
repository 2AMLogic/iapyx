//! The pin check of the reference simulators, and the discovery of them on
//! `PATH` that the value and typing differential tests share.
//! `iapyx-value/tests/differential.rs`,
//! `iapyx-preproc/tests/differential.rs`,
//! `iapyx/tests/differential_common/mod.rs`, `iapyx/tests/typing_differential.rs`,
//! `iapyx/tests/elaboration_conformance.rs` and
//! `iapyx-syntax/tests/conformance.rs` include this file with `#[path]`.
//!
//! Each including test crate compiles its own copy, so `CARGO_MANIFEST_DIR`
//! names that crate and the pins file is its `../tools/oracle/pins.toml`:
//! every includer is a workspace member at the root of the workspace.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// The version `tools/oracle/pins.toml` pins for a simulator: the quoted
/// `version` of its section, read as `tools/oracle/oracle` reads the file.
pub fn pinned_version(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/oracle/pins.toml");
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let mut section = "";
    for line in text.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            section = header.trim_end_matches(']');
        } else if section == name {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "version" {
                    let value = value.trim();
                    return value
                        .strip_prefix('"')
                        .and_then(|quoted| quoted.split('"').next())
                        .unwrap_or(value)
                        .to_owned();
                }
            }
        }
    }
    panic!("{path} pins no version for {name}")
}

/// With `IAPYX_REQUIRE_ORACLES` set, fail unless the simulator on `PATH`
/// reports the version `pins.toml` pins: the same token `tools/oracle/oracle`
/// compares, so a required run never measures another build. Without the
/// variable any version runs and its banner is only printed.
#[allow(dead_code)] // the conformance test checks the binary it selects: `check_pin`
pub fn require_pin(name: &str) {
    require_pin_of(name, OsStr::new(name));
}

/// [`require_pin`] for the binary a test actually runs: `program` is what
/// the test executes for the simulator `name`, a path or a name for `PATH`,
/// so the version checked is the version measured.
pub fn require_pin_of(name: &str, program: &OsStr) {
    if env::var_os("IAPYX_REQUIRE_ORACLES").is_none() {
        return;
    }
    check_pin(name, program);
}

/// Fail unless `program` reports the version `pins.toml` pins for `name`,
/// whether or not `IAPYX_REQUIRE_ORACLES` is set.
pub fn check_pin(name: &str, program: &OsStr) {
    let flag = if name == "iverilog" {
        "-V"
    } else {
        "--version"
    };
    let label = if name == "iverilog" {
        "Icarus Verilog version "
    } else {
        "Verilator "
    };
    let shown = program.to_string_lossy();
    let output = Command::new(program)
        .arg(flag)
        .output()
        .unwrap_or_else(|error| panic!("run {shown} {flag}: {error}"));
    assert!(
        output.status.success(),
        "{shown} {flag} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let Some(reported) = stdout
        .find(label)
        .and_then(|at| stdout[at + label.len()..].split_whitespace().next())
    else {
        panic!("{shown} {flag} prints no version banner: {stdout:?}")
    };
    let pinned = pinned_version(name);
    assert_eq!(
        reported, pinned,
        "{name} ({shown}) reports {reported}; tools/oracle/pins.toml pins {pinned}. \
         Put the pinned wrappers first on PATH (tools/oracle/README.md)"
    );
}

fn find_tool(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// `true` when the reference simulator `name` is on `PATH`; otherwise the
/// comparisons against it are dropped. With `IAPYX_REQUIRE_ORACLES` set the
/// test panics instead, since that is where the simulators are guaranteed,
/// and the one found must report the pinned version.
#[allow(dead_code)] // the other including tests take what they find or select their own binary
pub fn have_reference(name: &str, needs: &str) -> bool {
    match find_tool(name) {
        Some(_) => {
            require_pin(name);
            true
        }
        None if env::var_os("IAPYX_REQUIRE_ORACLES").is_some() => {
            panic!("{name} is not on PATH and IAPYX_REQUIRE_ORACLES is set; {needs}")
        }
        None => {
            eprintln!("SKIP: {name} is not on PATH; {needs}");
            false
        }
    }
}
