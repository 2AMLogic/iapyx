//! A differential test of elaboration is a file of its own in this directory
//! (#1046). Before, every test of the target was a function of its root, and
//! two changes that each added one met on the last line of the root, as two
//! that each added a row met on the last row of the table of the
//! disagreements. `build.rs` declares a module per file of this directory,
//! so a change that adds a test adds a file and writes no line another
//! change writes.
//!
//! A module is named in lower snake case for what its tests pin and opens
//! with `use super::*;`, which brings the helpers of the root and its
//! imports. `pinned-oracles` runs it with the references required, as it
//! runs every test of the target. `cargo fmt` does not read the directory:
//! `every_module_of_the_directory_is_formatted` passes each module to it,
//! and `every_file_of_the_directory_is_a_module_of_the_target` holds the
//! directory against the list `build.rs` wrote. A scratch directory of a
//! test is tagged for the module, so two modules do not share one.

use super::*;

/// A module of the directory is compiled into the target: its program is
/// read by elaboration and by both references, and the paths and the
/// parameters the three print are the same.
#[test]
fn a_module_of_the_directory_runs_beside_the_references() {
    const PROGRAM: &str = concat!(
        "module leaf #(parameter P = 1); initial $display(\"%m P=%0d\", P); endmodule\n",
        "module top; leaf u(); leaf #(.P(3)) v(); endmodule\n",
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "module-of-the-directory");
    let source = work.path().join("top.v");
    fs::write(&source, PROGRAM).expect("the source");
    let ours = ours(PROGRAM, Language::Verilog2005).expect("elaboration reads the program");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let reference = if *simulator == "iverilog" {
            run_iverilog_as("-g2005", &source, work.path(), index)
        } else {
            run_verilator_as(Some("1364-2005"), &source, work.path(), index)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(lines(&reference), ours, "{simulator} {version}");
    }
}
