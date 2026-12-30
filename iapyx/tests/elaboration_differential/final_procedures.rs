//! Statement restrictions of a final procedure (IEEE 1800-2017 §9.2.3, §13.4).

use super::*;

const DECLARATIONS: &str = "
module child;
  task t; #2; endtask
endmodule
module top;
  child u();
  logic x;
  event e;
  task t; #1; endtask
  task fast; x = 1; endtask
  function void f(); x = 1; endfunction
";

#[test]
fn final_checks_the_statement_that_would_block() {
    let work = Scratch::new("iapyx-elab", "final-procedures");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    // Each reference reads one statement at a time. A refusal in an earlier
    // statement must not make a later case appear to pass.
    for (statement, refusal, icarus, verilator) in [
        ("#1;", Some((Code::Timing, "#1")), false, false),
        ("x <= #1 1;", Some((Code::Timing, "#1")), false, false),
        ("x = #1 1;", Some((Code::Timing, "#1")), false, false),
        ("@e;", Some((Code::Timing, "@e")), false, true),
        ("x = @(e) 1;", Some((Code::Timing, "@(e)")), false, true),
        (
            "begin if (x) repeat (2) wait (x); end",
            Some((Code::Timing, "wait")),
            false,
            true,
        ),
        ("t();", Some((Code::Call, "t()")), false, true),
        ("if (x) fast();", Some((Code::Call, "fast()")), false, true),
        (
            "repeat (2) u.t();",
            Some((Code::Call, "u.t()")),
            false,
            true,
        ),
        ("fork x = 1; join", Some((Code::Timing, "fork")), true, true),
        (
            "fork x = 1; join_any",
            Some((Code::Timing, "fork")),
            true,
            true,
        ),
        ("x <= 1;", None, false, false),
        ("fork x = 1; join_none", None, true, true),
        ("fork begin #1; u.t(); end join_none", None, false, false),
        ("begin x = 1; f(); $display(x); -> e; end", None, true, true),
    ] {
        for procedure in ["final", "initial"] {
            let program = format!("{DECLARATIONS}  {procedure} {statement}\nendmodule\n");
            let parsed = Language::SystemVerilog.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
            match refusal.filter(|_| procedure == "final") {
                Some((code, token)) => {
                    let [error] = found.diagnostics.as_slice() else {
                        panic!("{statement}: {}", found.render());
                    };
                    assert_eq!(error.code, code, "{statement}: {}", found.render());
                    let start = error.loc.expect("located error").start as usize;
                    let expected =
                        program.rfind(statement).unwrap() + statement.find(token).unwrap();
                    assert_eq!(start, expected, "{statement}: {}", found.render());
                    assert!(error.message.contains("§9.2.3"), "{}", found.render());
                    assert!(found.has_errors());
                }
                None => assert!(
                    found.design.is_complete() && found.diagnostics.is_empty(),
                    "{procedure} {statement}: {}",
                    found.render()
                ),
            }
            if procedure == "final" {
                fs::write(&source, &program).unwrap();
                for (simulator, _, version) in &references {
                    let flags = reference_flags(simulator, Language::SystemVerilog);
                    let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
                    let expected = if *simulator == "iverilog" {
                        icarus
                    } else {
                        verilator
                    };
                    assert_eq!(
                        accepted, expected,
                        "{simulator} {version}, {statement}: {stderr}"
                    );
                }
            }
        }
    }
}
