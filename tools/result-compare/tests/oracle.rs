//! The two references on one design written here, with the dumps and logs
//! they produce. The test runs when `iverilog`, `vvp` and `verilator` are
//! executable on the PATH (the pinned ones through `tools/oracle`), found
//! by the lookup the differential tests share, and is skipped otherwise.

#[path = "../../../tools/oracle/pin.rs"]
mod oracle_pin;

mod common;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::Scratch;
use result_compare::{vcd, waveform, Inputs};

const DESIGN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/designs/counter");

fn available(path: Option<&OsStr>) -> bool {
    ["iverilog", "vvp", "verilator"]
        .iter()
        .all(|tool| oracle_pin::find_tool(OsStr::new(tool), path).is_some())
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
        let build =
            std::env::temp_dir().join(format!("result-compare-oracle-{}", std::process::id()));
        std::fs::create_dir_all(&build).expect("a scratch directory");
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
    if !available(std::env::var_os("PATH").as_deref()) {
        eprintln!("SKIP: iverilog, vvp or verilator is not on the PATH");
        return;
    }
    let (icarus, verilator) = runs();
    let options = waveform::Options {
        intersection: false,
        known_only: true,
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
    if !available(std::env::var_os("PATH").as_deref()) {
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
    if !available(std::env::var_os("PATH").as_deref()) {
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

/// A tool that cannot be executed is not found, so the test is skipped
/// instead of being run against it.
#[cfg(unix)]
#[test]
fn a_file_without_the_execute_bit_is_not_a_tool() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Scratch::new("result-compare", "nonexec");
    for tool in ["iverilog", "vvp", "verilator"] {
        let file = dir.path().join(tool);
        std::fs::write(&file, "").expect("the file is written");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644))
            .expect("the mode is set");
    }
    assert!(
        !available(Some(dir.path().as_os_str())),
        "a file nobody can execute was found on PATH"
    );
    for tool in ["iverilog", "vvp", "verilator"] {
        std::fs::set_permissions(
            dir.path().join(tool),
            std::fs::Permissions::from_mode(0o755),
        )
        .expect("the mode is set");
    }
    assert!(available(Some(dir.path().as_os_str())));
}
