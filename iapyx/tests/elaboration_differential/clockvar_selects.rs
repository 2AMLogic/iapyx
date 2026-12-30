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
