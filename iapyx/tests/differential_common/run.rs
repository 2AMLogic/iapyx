//! The reference build-and-run sequence of the display, string output, scan,
//! plusargs, memory file, file and user-defined primitive differential tests:
//! `iverilog -g2012` then `vvp -n`, or `verilator --binary` then the model.
//! Every command runs in the build directory.
//!
//! It is apart from `mod.rs` so that the suites that include that file for
//! the references alone do not compile it.

// Each including suite uses a part of this.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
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
        let mut command = if self.vvp {
            let mut command = Command::new("vvp");
            command.arg("-n").arg(&self.path);
            command
        } else {
            Command::new(&self.path)
        };
        command.current_dir(&self.dir);
        command
    }
}

/// Builds `source` with `simulator` in `dir`: the program, or what the build
/// that failed printed. Builds of different `stem` in one directory do not
/// collide.
pub fn try_build(simulator: &str, dir: &Path, stem: &str, source: &str) -> Result<Program, Output> {
    let file = dir.join(format!("{stem}.sv"));
    fs::write(&file, source).expect("the source");
    let vvp = simulator == "iverilog";
    let (mut command, path) = if vvp {
        let path = dir.join(format!("{stem}.vvp"));
        let mut command = Command::new("iverilog");
        command.args(["-g2012", "-o"]).arg(&path).arg(&file);
        (command, path)
    } else {
        let objects = dir.join(format!("obj_{stem}"));
        let mut command = Command::new("verilator");
        command
            .args(["--binary", "--timing", "-j", "2"])
            .args(["-Wno-fatal", "-Wno-lint", "-Wno-style", "--Mdir"])
            .arg(&objects)
            .args(["-o", "model"])
            .arg(&file);
        (command, objects.join("model"))
    };
    let out = command
        .current_dir(dir)
        .output()
        .expect("run the reference");
    if !out.status.success() {
        return Err(out);
    }
    Ok(Program {
        path,
        dir: dir.to_owned(),
        vvp,
    })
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
