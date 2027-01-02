//! An assignment pattern needs another entry after a comma (IEEE 1800-2017
//! A.6.7.1).

use super::*;

#[test]
fn a_trailing_assignment_pattern_comma_is_a_syntax_error() {
    let work = Scratch::new("iapyx-elab", "trailing-assignment-pattern-commas");
    let references = references();
    let path = work.path().join("top.sv");
    // `@` is where the trailing comma stands. Icarus Verilog refuses the
    // forms marked `false` without the comma too, so it is no reference
    // for them.
    for (statement, icarus) in [
        ("a = '{1, 2@};", true),
        ("a = '{0: 1, 1: 2@};", false),
        ("a = pair_t'{1, 2@};", false),
        ("a = pair_t'{0: 1, 1: 2@};", false),
        ("n = '{'{1, 2@}, '{3, 4}};", true),
        ("n = '{'{1, 2}, '{3, 4}@};", true),
        ("a = '{2{1}@};", false),
        ("'{b, c@} = a;", false),
        ("pair_t'{b, c@} = a;", false),
    ] {
        for (comma, valid) in [(",", false), ("", true)] {
            let program = format!(
                "module top; typedef int pair_t[2]; pair_t a; int n[2][2]; int b, c; \
                 initial begin {} end endmodule\n",
                statement.replace('@', comma)
            );
            let parsed = Language::SystemVerilog.parse(&program);
            assert_eq!(parsed.is_ok(), valid, "{program}{}", parsed.render("top"));
            fs::write(&path, &program).unwrap();
            for (simulator, _, version) in &references {
                if *simulator == "iverilog" && !icarus {
                    continue;
                }
                let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
                // Verilator parses a target over an array and does not
                // elaborate it, so the program without the comma is held
                // to have no syntax error, not to be accepted.
                assert_eq!(
                    stderr.contains("syntax error"),
                    !valid,
                    "{version}: {program}{stderr}"
                );
                assert!(valid || !accepted, "{version}: {program}{stderr}");
            }
        }
    }
}
