//! Writes the modules of the differential test of elaboration that live
//! under `tests/elaboration_differential/`, a file each, into `OUT_DIR`.
//!
//! A differential test of elaboration is a file of its own there and nothing
//! else: the root of the test, `tests/elaboration_differential.rs`, includes
//! what is written here, so a change that adds a test adds a file and writes
//! no line another change writes. A list of `mod` declarations kept by hand,
//! or a test appended at the end of the root, made every pair of concurrent
//! changes meet on one line.
//!
//! The file declares a module per `.rs` file of the directory, in the order
//! of the names, and lists the names in `MODULES`, which the test holds
//! against the directory.

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let directory = manifest.join("tests").join("elaboration_differential");
    println!("cargo:rerun-if-changed={}", directory.display());
    let mut modules: Vec<String> = Vec::new();
    match fs::read_dir(&directory) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(module) = name.to_str().and_then(|name| name.strip_suffix(".rs")) else {
                    continue;
                };
                assert!(
                    is_module_name(module),
                    "tests/elaboration_differential/{}: a module is named in lower snake case, \
                     as `a_repeated_wildcard_connection.rs`",
                    name.to_string_lossy()
                );
                modules.push(module.to_owned());
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => panic!("{}: {error}", directory.display()),
    }
    modules.sort();
    let declarations: String = modules
        .iter()
        .map(|module| {
            let path = directory.join(format!("{module}.rs"));
            format!("#[path = {path:?}] mod {module};\n")
        })
        .collect();
    let names = modules
        .iter()
        .map(|module| format!("{module:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let text = format!("{declarations}const MODULES: &[&str] = &[{names}];\n");
    fs::write(out.join("elaboration_differential_modules.rs"), text).expect("write the modules");
}

/// Whether `name` is the name a file of the directory gives its module:
/// lower case ASCII letters, digits and `_`, from a letter.
fn is_module_name(name: &str) -> bool {
    let mut letters = name.bytes();
    letters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && letters.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}
