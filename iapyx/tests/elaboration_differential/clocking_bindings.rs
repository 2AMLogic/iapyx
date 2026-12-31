//! A clocking signal written `name = expression` is bound to the expression
//! (§14.5) and needs no object of its name.

use super::*;

/// Where `iapyx` reports and what the references say of one program.
struct Case {
    signal: &'static str,
    /// An object declared beside the block.
    object: &'static str,
    statement: &'static str,
    /// The text each diagnostic of `iapyx` stands at.
    reported: &'static [&'static str],
    verilator_reads: bool,
}

const fn read(signal: &'static str, object: &'static str, statement: &'static str) -> Case {
    Case {
        signal,
        object,
        statement,
        reported: &[],
        verilator_reads: true,
    }
}

#[test]
fn a_clocking_signal_bound_to_an_expression_needs_no_object_of_its_name() {
    let work = Scratch::new("iapyx-elab", "clocking-bindings");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    let cases = [
        read("input tap = bus", "", "x = cb.tap[2];"),
        read("output tap = bus", "", "cb.tap[2] <= 1;"),
        read("inout tap = bus", "", "x = cb.tap[2];"),
        read("inout tap = bus", "", "cb.tap[2] <= 1;"),
        read("input tap = bus + 4'd1", "", "x = cb.tap[3];"),
        // The object of the name is one bit wide and takes no part.
        read("input tap = bus", "logic tap;", "x = cb.tap[2];"),
        read("output tap = bus", "logic tap;", "cb.tap[2] <= 1;"),
        Case {
            signal: "input tap",
            object: "",
            statement: "",
            reported: &["tap"],
            verilator_reads: false,
        },
        Case {
            signal: "input tap = nope",
            object: "",
            statement: "",
            reported: &["nope"],
            verilator_reads: false,
        },
    ];
    for hierarchy in [false, true] {
        for case in &cases {
            let declarations = format!(
                "  logic clk;\n  logic [3:0] bus;\n  {}\n  clocking cb @(posedge clk);\n    \
                 {};\n  endclocking\n",
                case.object, case.signal
            );
            let (module, statement) = if hierarchy {
                (
                    format!("module child;\n{declarations}endmodule\nmodule top;\n  child u();"),
                    case.statement.replace("cb.", "u.cb."),
                )
            } else {
                (
                    format!("module top;\n{declarations}"),
                    case.statement.to_owned(),
                )
            };
            let initial = if statement.is_empty() {
                String::new()
            } else {
                format!("initial {statement}")
            };
            let program = format!("{module}\n  logic x;\n  {initial}\nendmodule\n");
            let parsed = Language::SystemVerilog.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
            let reported: Vec<_> = found
                .diagnostics
                .iter()
                .map(|error| {
                    let loc = error.loc.expect("located diagnostic");
                    found.design.sources().text(loc).expect("source text")
                })
                .collect();
            assert_eq!(reported, case.reported, "{program}\n{}", found.render());
            if case.reported.is_empty() {
                assert!(found.design.is_complete(), "{program}");
            }
            fs::write(&source, &program).unwrap();
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
                if *simulator == "iverilog" {
                    assert!(
                        !accepted && stderr.contains("syntax error"),
                        "{simulator} {version}, {program}: {stderr}"
                    );
                } else {
                    assert_eq!(
                        accepted, case.verilator_reads,
                        "{simulator} {version}, {program}: {stderr}"
                    );
                }
            }
        }
    }
}
