//! Direction of a fixed unpacked slice in a procedural `if` (IEEE 1800-2017
//! §7.4.6). Icarus Verilog accepts the assignment only in the untaken
//! branch. Verilator checks the direction in both branches.

use super::*;

#[test]
fn a_reversed_unpacked_slice_in_an_untaken_branch_agrees_with_icarus() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "reversed-unpacked-slice");
    let path = work.path().join("top.sv");
    let language = Language::SystemVerilog;
    for (condition, taken) in [("N > 2", false), ("N == 2", true)] {
        let source = format!(
            "module top #(parameter N = 2);\n  logic [7:0] m [0:3], b [0:1];\n  \
             initial if ({condition}) b = m[2:N-1];\nendmodule\n"
        );
        let errors = errors_without_notes(&source, language).unwrap();
        if taken {
            assert_eq!(
                errors,
                [(
                    place(&source, "[2:N-1]"),
                    "the slice reverses the declared array direction".to_owned()
                )]
            );
        } else {
            assert!(errors.is_empty(), "{errors:?}");
        }
        fs::write(&path, &source).unwrap();
        for (simulator, _, version) in &references {
            let (accepted, printed) = read_by(simulator, language, &path);
            let expected = *simulator == "iverilog" && !taken;
            assert_eq!(accepted, expected, "{version}, {condition}: {printed}");
            if *simulator == "verilator" {
                assert!(printed.contains("reversed range order"), "{printed}");
            }
        }
    }
}
