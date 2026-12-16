#[path = "../../../tools/oracle/pin.rs"]
mod oracle_pin;

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn simulator(name: &str, flag: &str) -> Option<(PathBuf, String)> {
    let output = Command::new(name).arg(flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    Some((PathBuf::from(name), version))
}

pub fn references() -> Vec<(&'static str, PathBuf, String)> {
    let required = env::var_os("IAPYX_REQUIRE_ORACLES").is_some();
    [("iverilog", "-V"), ("verilator", "--version")]
        .into_iter()
        .filter_map(|(name, flag)| match simulator(name, flag) {
            Some((path, version)) => {
                oracle_pin::require_pin(name);
                Some((name, path, version))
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
