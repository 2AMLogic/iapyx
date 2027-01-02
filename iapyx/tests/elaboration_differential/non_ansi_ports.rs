//! Non-ANSI lists can repeat references and expose only part of a net
//! (IEEE 1800-2017 §23.2.2.1). Check the slots as well as the diagnostics.

use super::*;

#[test]
fn repeated_port_references_tie_the_inputs_together() {
    let work = Scratch::new("iapyx-elab", "tied-ports");
    let source = work.path().join("top.sv");
    let references = references();
    for (actuals, expected, value) in [
        ("a, a, y", [Some("a"), Some("a")], "1"),
        (".a(b), .y(y)", [Some("b"), None], "0"),
        (".a, .y", [Some("a"), None], "1"),
        (".*", [Some("a"), Some("a")], "1"),
        (".a(b), .*", [Some("b"), Some("a")], "x"),
        (".*, .a()", [None, Some("a")], "1"),
    ] {
        let program = format!(
            "module leaf(a, a, y); input a; output y; assign y = a; endmodule\n\
             module top; wire a = 1'b1, b = 1'b0; wire y; leaf u({actuals});\n\
               initial #1 $display(\"%b\", y); endmodule\n"
        );
        let (errors, found) = errors(&program, Language::SystemVerilog).unwrap();
        assert!(errors.is_empty(), "{}", found.render());
        let design = &found.design;
        let child = design.instance(instance_of(&found, "top.u"));
        let connected = |slot: usize| {
            child.connections[slot]
                .expr
                .map(|expr| design.expr_text(expr))
        };
        assert_eq!(
            [connected(0), connected(1)],
            expected.map(|name| name.map(str::to_owned)),
            "{actuals}"
        );
        assert_eq!(connected(2).as_deref(), Some("y"));
        fs::write(&source, program).unwrap();
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let output = run_iverilog(&source, work.path(), 0).unwrap();
                assert_eq!(lines(&output), [value], "{actuals}: {version}");
            } else {
                let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &source);
                assert!(
                    !accepted && printed.contains("Duplicate declaration of port"),
                    "{version}: {printed}"
                );
            }
        }
    }
}

#[test]
fn two_explicit_ports_cannot_define_the_same_name() {
    let program = "module top(.A(a), .A(b)); input a,b; endmodule\n";
    let errors = errors_without_notes(program, Language::SystemVerilog).unwrap();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].1.contains("`A` is declared twice"));
    let work = Scratch::new("iapyx-elab", "repeated-alias");
    let source = work.path().join("top.sv");
    fs::write(&source, program).unwrap();
    for (simulator, _, version) in references() {
        let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &source);
        assert_eq!(accepted, simulator == "iverilog", "{version}: {printed}");
        if !accepted {
            assert!(
                printed.contains("Unsupported: complex ports"),
                "{version}: {printed}"
            );
        }
    }
}

/// A parallel path joins each source bit to one destination bit (§30.4.5).
/// Only a[1] connects to a port, so a[0] cannot be a path source (§30.4.1).
#[test]
fn a_path_requires_a_port_for_every_bit_of_the_terminal() {
    let program = concat!(
        "module top(a[1], y); input [1:0] a; output [1:0] y; assign y = a;\n",
        "  specify (a => y) = 1; endspecify endmodule\n",
    );
    let work = Scratch::new("iapyx-elab", "partly-listed-port");
    let source = work.path().join("top.sv");
    fs::write(&source, program).unwrap();
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let error = module_paths(program, language).unwrap_err();
        assert!(error.contains("`a` is not fully connected"), "{error}");
        for (simulator, _, version) in references() {
            let mut flags = reference_flags(simulator, language);
            if simulator == "iverilog" {
                flags.push("-gspecify");
            }
            let (accepted, printed) =
                reference_stderr(simulator, &flags, &source, &source.with_extension("vvp"));
            assert!(accepted, "{version}: {printed}");
            if simulator == "verilator" {
                assert!(printed.contains("SPECIFYIGN"), "{version}: {printed}");
            }
        }
    }
}
