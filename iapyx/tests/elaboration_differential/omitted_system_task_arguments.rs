//! Arguments of a system task left out, `$display(a,,b)`, and the one after
//! the comma that ends a list, `$display(a,)` (IEEE 1364-2005 §17.1.1;
//! IEEE 1800 §21.2.1, A.8.2): elaboration holds each place, Icarus Verilog
//! 13.0 prints a space for each, and Verilator 5.054 reads some of the
//! forms.

use super::*;

/// The forms both references read, and what both print for them.
const COMMON: (&str, &str) = (
    "$display(a,,a); $display(a,); $display(a,,); $display(\"x\",); $display(\"%0d\",,a);",
    "1 1\n1 \n1  \nx \n321\n",
);

/// A list that opens with an argument left out: Verilator prints no space
/// for it, where Icarus Verilog prints one.
const LEADING: &str = "$display(,a); $display(,,a);";

/// A list of arguments left out alone, which Verilator refuses.
const ALONE: &str = "$display(,); $write(,); $display(\"|\");";

/// A system function, whose value is read, with an argument left out, which
/// elaboration and both references refuse.
const FUNCTIONS: [&str; 3] = ["$signed(a,)", "$clog2(,)", "$random(,)"];

fn program(statements: &str) -> String {
    format!(
        "module top;\n  reg a;\n  initial begin\n    a = 1;\n    {statements}\n  end\nendmodule\n"
    )
}

#[test]
fn omitted_arguments_of_system_tasks_are_read_as_the_references_are_pinned() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "omitted-system-task-arguments");
    let mut index = 0;
    for (statements, icarus, verilator) in [
        (COMMON.0, COMMON.1, Some(COMMON.1)),
        (LEADING, " 1\n  1\n", Some("1\n1\n")),
        (ALONE, "  \n  |\n", None),
    ] {
        let program = program(statements);
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            assert_eq!(
                errors_without_notes(&program, language).unwrap(),
                [],
                "{statements}"
            );
        }
        index += 1;
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let printed = run_iverilog(&source, work.path(), index);
                assert_eq!(printed.as_deref(), Ok(icarus), "{version}: {statements}");
                continue;
            }
            match (verilator, run_verilator(&source, work.path(), index)) {
                (Some(expected), Ok(printed)) => {
                    // The model reports its run after what the design prints.
                    assert!(
                        printed.starts_with(expected),
                        "{version}: {statements}: {printed:?}"
                    );
                }
                (None, Err(error)) => assert!(error.contains("syntax error"), "{error}"),
                (_, other) => panic!("{version}: {statements}: {other:?}"),
            }
        }
    }
    for call in FUNCTIONS {
        let program = program(&format!("a = {call};"));
        let name = call.split('(').next().unwrap();
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let errors = errors_without_notes(&program, language).unwrap();
            assert_eq!(errors.len(), 1, "{call}: {errors:?}");
            assert_eq!(
                errors[0].1,
                format!("an argument of the system function `{name}` cannot be left out")
            );
        }
        index += 1;
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _, version) in &references {
            let ran = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), index)
            } else {
                run_verilator(&source, work.path(), index)
            };
            assert!(ran.is_err(), "{version} reads `{call}`: {ran:?}");
        }
    }
}
