//! Clockvars have the dimensions of their underlying signals (§11.5.1, §14.3).

use super::*;

const DECLARATIONS: &str = "
  logic clk;
  logic [3:0] q, d;
  logic [1:0][3:0] matrix;
  clocking cb @(posedge clk);
    output q, matrix;
    input d;
  endclocking
";

#[test]
fn clockvar_reads_and_drives_select_one_dimension_at_a_time() {
    let work = Scratch::new("iapyx-elab", "clockvar-selects");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for hierarchy in [false, true] {
        for (statement, excess) in [
            ("cb.q[2][1] <= 1;", Some("[1]")),
            ("x = cb.d[2][1];", Some("[1]")),
            ("cb.q[2] <= 1;", None),
            ("cb.q[3:2] <= 1;", None),
            ("cb.matrix[1][2] <= 1;", None),
            ("x = cb.d[2];", None),
        ] {
            let module = if hierarchy {
                format!("module child;{DECLARATIONS}endmodule\nmodule top; child u();")
            } else {
                format!("module top;{DECLARATIONS}")
            };
            let statement = if hierarchy {
                statement.replace("cb.", "u.cb.")
            } else {
                statement.to_owned()
            };
            let program = format!("{module}\n  logic x;\n  initial {statement}\nendmodule\n");
            let parsed = Language::SystemVerilog.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
            if let Some(excess) = excess {
                let [error] = found.diagnostics.as_slice() else {
                    panic!("{statement}: {}", found.render());
                };
                assert_eq!(error.code, Code::Clocking, "{}", found.render());
                let location = error.loc.expect("located select");
                assert_eq!(
                    location.start as usize,
                    program.rfind(excess).unwrap(),
                    "{}",
                    found.render()
                );
                assert_eq!(found.design.sources().text(location), Some(excess));
                assert!(found.has_errors());
            } else {
                assert!(
                    found.design.is_complete() && found.diagnostics.is_empty(),
                    "{statement}: {}",
                    found.render()
                );
            }
            fs::write(&source, &program).unwrap();
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
                if *simulator == "iverilog" {
                    assert!(
                        !accepted && stderr.contains("syntax error"),
                        "{simulator} {version}, {statement}: {stderr}"
                    );
                } else {
                    assert_eq!(
                        accepted,
                        excess.is_none(),
                        "{simulator} {version}, {statement}: {stderr}"
                    );
                    if excess.is_some() {
                        assert!(
                            stderr.contains("select"),
                            "{simulator} {version}, {statement}: {stderr}"
                        );
                    }
                }
            }
        }
    }
}

/// A clockvar written `name = expression` has the dimensions of the
/// expression (§14.5), whatever the object of its own name is declared as.
#[test]
fn explicitly_bound_clockvars_have_the_dimensions_of_their_expression() {
    let work = Scratch::new("iapyx-elab", "clockvar-bound-selects");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for hierarchy in [false, true] {
        for direction in ["input", "output"] {
            for (tap, bound, select, excess) in [
                ("", "bus", "[2]", None),
                ("", "bus[3:2]", "[0]", None),
                ("", "matrix[1]", "[2]", None),
                ("", "{bus[1], bus[0]}", "[1]", None),
                ("[3:0]", "bus[0]", "[0]", Some("[0]")),
                ("[3:0]", "matrix[1]", "[2][0]", Some("[0]")),
            ] {
                // A concatenation of nets or variables is driven as well,
                // and is sampled alone here.
                if direction == "output" && bound.starts_with('{') {
                    continue;
                }
                let declarations = format!(
                    "\n  logic clk;\n  logic {tap} tap;\n  logic [3:0] bus;\n  \
                     logic [1:0][3:0] matrix;\n  clocking cb @(posedge clk);\n    \
                     {direction} tap = {bound};\n  endclocking\n"
                );
                let (module, path) = if hierarchy {
                    (
                        format!("module child;{declarations}endmodule\nmodule top; child u();"),
                        "u.cb",
                    )
                } else {
                    (format!("module top;{declarations}"), "cb")
                };
                let statement = if direction == "input" {
                    format!("x = {path}.tap{select};")
                } else {
                    format!("{path}.tap{select} <= 1;")
                };
                let program = format!("{module}\n  logic x;\n  initial {statement}\nendmodule\n");
                let parsed = Language::SystemVerilog.parse(&program);
                assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
                let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
                if let Some(excess) = excess {
                    let [error] = found.diagnostics.as_slice() else {
                        panic!("{program}{}", found.render());
                    };
                    assert_eq!(error.code, Code::Clocking, "{}", found.render());
                    let location = error.loc.expect("located select");
                    assert_eq!(
                        location.start as usize,
                        program.rfind(excess).unwrap(),
                        "{program}{}",
                        found.render()
                    );
                } else {
                    assert!(
                        found.design.is_complete() && found.diagnostics.is_empty(),
                        "{program}{}",
                        found.render()
                    );
                }
                fs::write(&source, &program).unwrap();
                for (simulator, _, version) in &references {
                    // Icarus Verilog refuses every clocking block.
                    if *simulator == "iverilog" {
                        continue;
                    }
                    let flags = reference_flags(simulator, Language::SystemVerilog);
                    let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
                    assert_eq!(
                        accepted,
                        excess.is_none(),
                        "{simulator} {version}, {program}{stderr}"
                    );
                }
            }
        }
    }
}
