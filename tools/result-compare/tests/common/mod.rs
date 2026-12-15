#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

pub const HEAD: &str = "\
$timescale 1ps $end
$scope module tb $end
$var wire 1 ! clk $end
$var reg 4 \" q [3:0] $end
$scope module dut $end
$var reg 4 % q [3:0] $end
$upscope $end
$upscope $end
$enddefinitions $end
";

pub const COUNTER: &str = "\
#0
$dumpvars
0!
bx %
bx \"
$end
#5000
1!
b0 %
b0 \"
#10000
0!
#15000
1!
b1 %
b1 \"
#20000
0!
#25000
1!
b10 %
b10 \"
";

pub const LOG: &str = "start t=0\nq=6 at 82000 r=3.500000\nVCD info: dumpfile dump.vcd opened for output.\n../tb.v:15: $finish called at 82000 (1ps)\n";

pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("result-compare-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

pub fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).expect("the file is written");
    path
}

pub fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_result-compare"))
}

pub struct Output {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn run(args: &[&str]) -> Output {
    let output = Command::new(binary())
        .args(args)
        .output()
        .expect("the binary runs");
    Output {
        status: output.status.code().expect("a status"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Runs a command in a directory and fails the test with its output when
/// the command does not exit 0.
pub fn succeed(command: &mut Command, dir: &Path, what: &str) -> String {
    let output = command
        .current_dir(dir)
        .output()
        .unwrap_or_else(|error| panic!("{what}: {}", error));
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "{what} exited {:?}:\n{text}",
        output.status
    );
    text
}
