//! The reference build-and-run sequence of the display, string output, scan,
//! plusargs, memory file, file and user-defined primitive differential tests:
//! `iverilog -g2012` then `vvp -n`, or `verilator --binary` then the model.
//! Every command runs in the build directory, and finds the programs and the
//! files that the caller's working directory would: a relative `PATH` entry or
//! build directory is taken from there.
//!
//! It is apart from `mod.rs` so that the suites that include that file for
//! the references alone do not compile it.

// Each including suite uses a part of this.
#![allow(dead_code)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{self, Path, PathBuf};
use std::process::{Command, Output};

/// A source built by a reference, to run any number of times.
pub struct Program {
    path: PathBuf,
    dir: PathBuf,
    vvp: bool,
}

impl Program {
    /// A fresh command that runs the program, for a caller to add arguments.
    pub fn command(&self) -> Command {
        if self.vvp {
            let mut command = command_in("vvp", &self.dir);
            command.arg("-n").arg(&self.path);
            command
        } else {
            command_in(&self.path, &self.dir)
        }
    }
}

/// `path`, a value of `PATH`, with every entry made absolute. An empty entry
/// is the working directory.
pub fn absolute_search_path(path: &OsStr) -> OsString {
    let entries = env::split_paths(path).map(|entry| {
        let entry = if entry.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &entry
        };
        path::absolute(entry).expect("the working directory")
    });
    env::join_paths(entries).expect("a `PATH`")
}

/// A command that runs `program` in `dir`. The child's `PATH` is where it is
/// looked up, so that the change of directory does not change which is found.
fn command_in(program: impl AsRef<OsStr>, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(dir);
    if let Some(path) = env::var_os("PATH") {
        command.env("PATH", absolute_search_path(&path));
    }
    command
}

/// Builds `source` with `simulator` in `dir`: the program, or what the build
/// that failed printed. Builds of different `stem` in one directory do not
/// collide.
pub fn try_build(simulator: &str, dir: &Path, stem: &str, source: &str) -> Result<Program, Output> {
    // The children run in `dir`, so a relative one would be applied twice.
    let dir = path::absolute(dir).expect("the working directory");
    let file = dir.join(format!("{stem}.sv"));
    fs::write(&file, source).expect("the source");
    let vvp = simulator == "iverilog";
    let (mut command, path) = if vvp {
        let path = dir.join(format!("{stem}.vvp"));
        let mut command = command_in("iverilog", &dir);
        command.args(["-g2012", "-o"]).arg(&path).arg(&file);
        (command, path)
    } else {
        let objects = dir.join(format!("obj_{stem}"));
        let mut command = command_in("verilator", &dir);
        command
            .args(["--binary", "--timing", "-j", "2"])
            .args(["-Wno-fatal", "-Wno-lint", "-Wno-style", "--Mdir"])
            .arg(&objects)
            .args(["-o", "model"])
            .arg(&file);
        (command, objects.join("model"))
    };
    let out = command.output().expect("run the reference");
    if !out.status.success() {
        return Err(out);
    }
    Ok(Program { path, dir, vvp })
}

/// [`try_build`] of a source the reference has to accept.
pub fn build(simulator: &str, dir: &Path, stem: &str, source: &str) -> Program {
    try_build(simulator, dir, stem, source).unwrap_or_else(|out| {
        panic!(
            "{simulator} failed to build ({}):\n{}",
            out.status,
            text(&out)
        )
    })
}

/// Runs `command`, which has to succeed: its standard output.
pub fn stdout(command: &mut Command) -> Vec<u8> {
    let out = command.output().expect("run a reference");
    assert!(
        out.status.success(),
        "{command:?} failed ({}):\n{}",
        out.status,
        text(&out)
    );
    out.stdout
}

/// What a command printed, standard output then standard error.
pub fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}
