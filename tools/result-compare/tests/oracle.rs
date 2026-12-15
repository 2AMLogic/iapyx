//! The two references on one design written here, with the dumps and logs
//! they produce. The test runs when `iverilog`, `vvp` and `verilator` are
//! on the PATH (the pinned ones through `tools/oracle`), and is skipped
//! otherwise.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::scratch;
use result_compare::{vcd, waveform, Inputs};

const DESIGN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/designs/counter");

fn on_path(tool: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(tool))
            .find(|path| path.is_file())
    })
}

fn available() -> bool {
    ["iverilog", "vvp", "verilator"]
        .iter()
        .all(|tool| on_path(tool).is_some())
}

fn sources() -> Vec<PathBuf> {
    ["counter.v", "tb.v", "top.v"]
        .iter()
        .map(|name| Path::new(DESIGN).join(name))
        .collect()
}

fn capture(command: &mut Command, dir: &Path, what: &str) -> i32 {
    let output = command
        .current_dir(dir)
        .output()
        .unwrap_or_else(|error| panic!("{what}: {error}"));
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::write(dir.join("output.log"), &text).expect("the log is written");
    assert!(
        output.status.success(),
        "{what} exited {:?}:\n{text}",
        output.status
    );
    output.status.code().unwrap_or(-1)
}

struct Run {
    dir: PathBuf,
    status: i32,
}

fn icarus(build: &Path) -> Run {
    let dir = build.join("icarus");
    std::fs::create_dir_all(&dir).expect("the directory is made");
    let mut compile = Command::new("iverilog");
    compile
        .arg("-g2012")
        .args(["-s", "iapyx_top"])
        .arg("-o")
        .arg("sim.vvp");
    compile.args(sources());
    let output = compile.current_dir(&dir).output().expect("iverilog runs");
    assert!(
        output.status.success(),
        "iverilog exited {:?}:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let mut run = Command::new("vvp");
    run.arg("sim.vvp");
    let status = capture(&mut run, &dir, "vvp");
    Run { dir, status }
}

fn verilator(build: &Path) -> Run {
    let dir = build.join("verilator");
    std::fs::create_dir_all(&dir).expect("the directory is made");
    let mut compile = Command::new("verilator");
    compile.args(["--binary", "--timing", "--trace", "-j", "2", "-Wno-fatal"]);
    compile
        .args(["--top-module", "iapyx_top"])
        .arg("--Mdir")
        .arg("obj_dir");
    compile.args(sources());
    let output = compile.current_dir(&dir).output().expect("verilator runs");
    assert!(
        output.status.success(),
        "verilator exited {:?}:\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let status = capture(
        &mut Command::new(dir.join("obj_dir").join("Viapyx_top")),
        &dir,
        "the model",
    );
    Run { dir, status }
}

/// Both references on the design, built once for every test of this file.
fn runs() -> &'static (Run, Run) {
    static RUNS: std::sync::OnceLock<(Run, Run)> = std::sync::OnceLock::new();
    RUNS.get_or_init(|| {
        let build = scratch("oracle");
        (icarus(&build), verilator(&build))
    })
}

fn inputs(reference: &Run, actual: &Run, options: waveform::Options) -> Inputs {
    Inputs {
        vcd: Some((reference.dir.join("dump.vcd"), actual.dir.join("dump.vcd"))),
        log: Some((
            reference.dir.join("output.log"),
            actual.dir.join("output.log"),
        )),
        exit: Some((reference.status, actual.status)),
        waveform: options,
        ..Default::default()
    }
}

#[test]
fn the_references_compare_equal_on_the_counter() {
    if !available() {
        eprintln!("SKIP: iverilog, vvp or verilator is not on the PATH");
        return;
    }
    let (icarus, verilator) = runs();
    let options = waveform::Options {
        intersection: false,
        known_start: true,
    };
    for run in [icarus, verilator] {
        let report =
            result_compare::compare(&inputs(run, run, options)).expect("the files are read");
        assert!(report.equal(), "{:?}", report.divergences);
    }
    let report =
        result_compare::compare(&inputs(icarus, verilator, options)).expect("the files are read");
    assert!(report.equal(), "{:?}", report.divergences);
    let summary = report.waveform.expect("the dumps were compared");
    assert_eq!(summary.last_time, Some(82_000_000));
    assert_eq!(report.lines, Some(2));
    assert_eq!(report.exit, Some((0, 0)));
}

#[test]
fn the_two_state_start_is_the_first_strict_divergence() {
    if !available() {
        eprintln!("SKIP: iverilog, vvp or verilator is not on the PATH");
        return;
    }
    let (icarus, verilator) = runs();
    let report = result_compare::compare(&inputs(icarus, verilator, waveform::Options::default()))
        .expect("the files are read");
    let first = report.divergences.first().expect("the starts differ");
    assert_eq!(first.aspect, "waveform");
    assert!(
        first
            .message
            .contains(" at time 0 (1ps): reference xxxx, actual 0000"),
        "{}",
        first.message
    );
    assert!(first.message.contains(".q at time 0"), "{}", first.message);
}

#[test]
fn a_perturbed_dump_fails_naming_the_signal_and_the_time() {
    if !available() {
        eprintln!("SKIP: iverilog, vvp or verilator is not on the PATH");
        return;
    }
    let (icarus, _) = runs();
    let text = std::fs::read_to_string(icarus.dir.join("dump.vcd")).expect("the dump is read");
    let last_step = text.rfind("\n#").expect("the dump has time markers");
    let without_last = &text[..text[..last_step]
        .rfind("\n#")
        .expect("a second time marker")
        + 1];
    let dump = vcd::parse(without_last).expect("the cut dump parses");
    let reference = vcd::parse(&text).expect("the dump parses");
    match waveform::compare(&reference, &dump, waveform::Options::default()) {
        Err(waveform::Divergence::Value { time, path, .. }) => {
            assert_eq!(time, 80_000_000);
            assert!(path.ends_with("clk"), "{path}");
        }
        other => panic!("expected a value divergence, got {other:?}"),
    }
}
