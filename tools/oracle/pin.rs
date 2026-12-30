//! The pin check of the reference simulators, and the discovery of them on
//! `PATH` that the differential tests share.
//! `iapyx-value/tests/differential.rs`,
//! `iapyx-preproc/tests/differential.rs`,
//! `iapyx/tests/differential_common/mod.rs`, `iapyx/tests/typing_differential.rs`,
//! `iapyx/tests/scan_differential.rs`,
//! `iapyx/tests/gate_differential.rs`,
//! `iapyx/tests/udp_differential.rs`,
//! `iapyx/tests/elaboration_conformance.rs`,
//! `iapyx-syntax/tests/conformance.rs` and
//! `tools/result-compare/tests/oracle.rs` include this file with `#[path]`.
//!
//! Each including test crate compiles its own copy, so `CARGO_MANIFEST_DIR`
//! names that crate and the pins file is its `../tools/oracle/pins.toml`:
//! every includer that reads the pins file is a workspace member at the root
//! of the workspace. The execute check of [`find_tool`] needs `rustix` with
//! its `fs` feature, a Unix dev-dependency of every includer.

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

/// The flag a reference prints its version with.
pub fn version_flag(name: &str) -> &'static str {
    if name == "iverilog" {
        "-V"
    } else {
        "--version"
    }
}

/// The version a reference prints: the first word after the label of the
/// banner its version flag prints, the token `tools/oracle/oracle` compares.
pub fn reported_version(name: &str, stdout: &str) -> Option<String> {
    let label = if name == "iverilog" {
        "Icarus Verilog version "
    } else {
        "Verilator "
    };
    let at = stdout.find(label)? + label.len();
    stdout[at..].split_whitespace().next().map(str::to_owned)
}

/// Fail unless `program` reports the version `pins.toml` pins for `name`,
/// whether or not `IAPYX_REQUIRE_ORACLES` is set.
pub fn check_pin(name: &str, program: &OsStr) {
    let flag = version_flag(name);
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
    check_banner(name, &shown, &String::from_utf8_lossy(&output.stdout));
}

/// Fail unless `stdout`, what `shown` printed with its version flag, reports
/// the version `pins.toml` pins for `name`.
fn check_banner(name: &str, shown: &str, stdout: &str) {
    let flag = version_flag(name);
    let Some(reported) = reported_version(name, stdout) else {
        panic!("{shown} {flag} prints no version banner: {stdout:?}")
    };
    let pinned = pinned_version(name);
    assert_eq!(
        reported, pinned,
        "{name} ({shown}) reports {reported}; tools/oracle/pins.toml pins {pinned}. \
         Put the pinned wrappers first on PATH (tools/oracle/README.md)"
    );
}

/// The first line of the banner the reference `name` on `PATH` prints with
/// its version flag, trimmed, for a recorded run to name the versions it
/// measured. Best effort: the stdout is read whether or not the command
/// succeeded, a first line of whitespace only is returned empty, and a
/// reference that cannot be run or prints no line gives `unknown`.
#[allow(dead_code)] // the value, typing and gate differential tests alone call it
pub fn version_banner(name: &str) -> String {
    Command::new(name)
        .arg(version_flag(name))
        .output()
        .map_or_else(
            |_| "unknown".to_string(),
            |out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .map_or_else(|| "unknown".to_string(), |line| line.trim().to_string())
            },
        )
}

/// The first executable `command` on `path`: the first directory of it
/// that holds a file of that name this process may execute, which is the
/// one a spawn of the bare name runs. `None` when `path` is unset or no
/// directory of it holds one.
pub fn find_tool(command: &OsStr, path: Option<&OsStr>) -> Option<PathBuf> {
    let path = path?;
    env::split_paths(path)
        .map(|dir| dir.join(command))
        .find(|binary| {
            #[cfg(unix)]
            if rustix::fs::access(binary, rustix::fs::Access::EXEC_OK).is_err() {
                return false;
            }
            binary.is_file()
        })
}

/// What the reference `name` on `PATH` prints with its version flag, or
/// `None` when it cannot be run or the command fails.
fn simulator(name: &str) -> Option<String> {
    let output = Command::new(name).arg(version_flag(name)).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `true` when the reference simulator `name` is on `PATH`; otherwise the
/// comparisons against it are dropped. With `IAPYX_REQUIRE_ORACLES` set the
/// test panics instead, since that is where the simulators are guaranteed,
/// and the one found must report the pinned version.
#[allow(dead_code)] // the other including tests take what they find or select their own binary
pub fn have_reference(name: &str, needs: &str) -> bool {
    match find_tool(OsStr::new(name), env::var_os("PATH").as_deref()) {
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

/// The references on `PATH`, by name, path and version. A missing one is
/// reported and skipped, unless the pinned-oracles job requires it.
#[allow(dead_code)] // the other including tests take what they find or select their own binary
pub fn references() -> Vec<(&'static str, PathBuf, String)> {
    let required = env::var_os("IAPYX_REQUIRE_ORACLES").is_some();
    ["iverilog", "verilator"]
        .into_iter()
        .filter_map(|name| match simulator(name) {
            Some(stdout) => {
                if required {
                    check_banner(name, name, &stdout);
                }
                let version = stdout.lines().next().unwrap_or_default().to_owned();
                Some((name, PathBuf::from(name), version))
            }
            None => {
                assert!(
                    !required,
                    "{name} is not installed; the pinned wrappers should be on PATH"
                );
                eprintln!("SKIP {name}: not installed");
                None
            }
        })
        .collect()
}
