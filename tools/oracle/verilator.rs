//! The Verilator build-and-run sequence that the value, the typing and the
//! gate differential tests share: `iapyx-value/tests/differential.rs`,
//! `iapyx/tests/typing_differential.rs` and `iapyx/tests/gate_differential.rs`
//! include this file with `#[path]`.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Write `source` to `<stem>.<extension>` in `dir`, build it there with
/// `verilator --binary -Wno-fatal -Wno-lint -Wno-style --Mdir <obj_dir> -o
/// <model>` and run the built model; the run's standard output. Verilator puts
/// the model at `<obj_dir>/<model>`, and an absolute `model` leaves the object
/// directory, as `Path::join` resolves it. A failed build panics with the
/// diagnostics and never runs the model; a failed run panics with the model's
/// standard error.
pub fn run(
    dir: &Path,
    stem: &str,
    extension: &str,
    source: &str,
    obj_dir: &Path,
    model: &Path,
) -> String {
    let file = dir.join(format!("{stem}.{extension}"));
    fs::write(&file, source).unwrap();
    let out = Command::new("verilator")
        .args([
            "--binary",
            "-Wno-fatal",
            "-Wno-lint",
            "-Wno-style",
            "--Mdir",
        ])
        .arg(obj_dir)
        .arg("-o")
        .arg(model)
        .arg(&file)
        .current_dir(dir)
        .output()
        .expect("run verilator");
    assert!(
        out.status.success(),
        "verilator failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(obj_dir.join(model))
        .output()
        .expect("run verilator model");
    assert!(
        out.status.success(),
        "verilator model failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}
