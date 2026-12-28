//! The Icarus Verilog compile-and-run sequence that the value, the typing and
//! the gate differential tests share: `iapyx-value/tests/differential.rs`,
//! `iapyx/tests/typing_differential.rs` and `iapyx/tests/gate_differential.rs`
//! include this file with `#[path]`.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Write `source` to `<stem>.v` in `dir`, compile it with `iverilog -g2012`
/// to `<stem>.vvp` and run that with `vvp -n`; the run's standard output.
/// A failed compile panics with the diagnostics and the first `excerpt`
/// lines of the source, and never runs `vvp`; a failed run panics with the
/// runtime's standard error.
pub fn run(dir: &Path, stem: &str, source: &str, excerpt: usize) -> String {
    let file = dir.join(format!("{stem}.v"));
    fs::write(&file, source).unwrap();
    let out = Command::new("iverilog")
        .args(["-g2012", "-o"])
        .arg(dir.join(format!("{stem}.vvp")))
        .arg(&file)
        .output()
        .expect("run iverilog");
    assert!(
        out.status.success(),
        "iverilog failed:\n{}\nsource:\n{}",
        String::from_utf8_lossy(&out.stderr),
        source.lines().take(excerpt).collect::<Vec<_>>().join("\n")
    );
    let out = Command::new("vvp")
        .arg("-n")
        .arg(dir.join(format!("{stem}.vvp")))
        .output()
        .expect("run vvp");
    assert!(
        out.status.success(),
        "vvp failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}
