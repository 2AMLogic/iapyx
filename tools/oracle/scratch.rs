//! The scratch-directory lifecycle that the differential tests, the conformance
//! tests, the preprocessor's tests of includes on disk, the result comparator's
//! tests and the tests of the `iapyx` command share:
//! `iapyx-value/tests/differential.rs`, `iapyx-preproc/tests/differential.rs`,
//! `iapyx-preproc/tests/preprocess.rs`, `iapyx-syntax/tests/conformance.rs`,
//! `tools/result-compare/tests/common/mod.rs` and, under `iapyx/tests/`,
//! `typing_differential.rs`, `elaboration_differential.rs`, `files.rs`,
//! `file_differential.rs`,
//! `name_resolution_differential.rs`, `display_differential.rs`, `sformat_differential.rs`,
//! `memfile_differential.rs`, `plusargs_differential.rs`,
//! `scan_differential.rs`, `gate_differential.rs`, `udp_differential.rs`,
//! `elaboration_conformance.rs`
//! and `cli.rs` include this file with `#[path]`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// A fresh directory for the sources one test generates, at
/// `<temp_dir>/<prefix>-<tag>-<pid>`; a directory an earlier run left there is
/// removed first. Dropping it removes the directory again, unless
/// `IAPYX_DIFF_KEEP` is set to any value, an empty string included, which
/// keeps it for inspection and prints `keeping <path>`.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(prefix: &str, tag: &str) -> Scratch {
        let dir = env::temp_dir().join(format!("{prefix}-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch directory");
        Scratch(dir)
    }

    /// The directory's path.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if env::var_os("IAPYX_DIFF_KEEP").is_none() {
            let _ = fs::remove_dir_all(&self.0);
        } else {
            eprintln!("keeping {}", self.0.display());
        }
    }
}
