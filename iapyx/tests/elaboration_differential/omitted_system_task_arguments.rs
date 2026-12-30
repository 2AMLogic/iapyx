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

/// Each invalid call is the only one in its source. An unrelated rejection
/// must not mask a reference starting to accept one of these forms.
const INVALID: &[(&str, &str)] = &[
    (
        "a = $signed(a,);",
        "an argument of the system function `$signed` cannot be left out",
    ),
    (
        "a = $clog2(,);",
        "an argument of the system function `$clog2` cannot be left out",
    ),
    (
        "a = $random(,);",
        "an argument of the system function `$random` cannot be left out",
    ),
    (
        "$clog2(,);",
        "an argument of the system function `$clog2` cannot be left out",
    ),
    (
        "$fdisplay(, \"abc\");",
        "an argument of the system task `$fdisplay` cannot be left out",
    ),
    (
        "q = $countdrivers(, q);",
        "an argument of the system function `$countdrivers` cannot be left out",
    ),
    (
        "q = $fread(mem, fd, 0, 2,,);",
        "`$fread` takes at most 4 arguments",
    ),
];

/// The generation of Icarus Verilog and the language of Verilator each
/// language of elaboration is compared with.
const LANGUAGES: [(Language, &str, &str); 2] = [
    (Language::Verilog2005, "-g2005", "1364-2005"),
    (Language::SystemVerilog, "-g2012", "1800-2017"),
];

fn program(statements: &str) -> String {
    format!(
        "module top;\n  reg a;\n  integer q, fd;\n  reg [7:0] mem[0:3];\n  initial begin\n    a = 1;\n    {statements}\n  end\nendmodule\n"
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
        ("$display(,);", "  \n", None),
        ("$write(,);", "  ", None),
    ] {
        let program = program(statements);
        index += 1;
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (language, generation, standard) in LANGUAGES {
            assert_eq!(
                errors_without_notes(&program, language).unwrap(),
                [],
                "{statements}"
            );
            for (simulator, _, version) in &references {
                if *simulator == "iverilog" {
                    let printed = run_iverilog_as(generation, &source, work.path(), index);
                    assert_eq!(
                        printed.as_deref(),
                        Ok(icarus),
                        "{version} {generation}: {statements}"
                    );
                    continue;
                }
                let ran = run_verilator_as(Some(standard), &source, work.path(), index);
                match (verilator, ran) {
                    (Some(expected), Ok(printed)) => {
                        // The model reports its run after what the design
                        // prints.
                        assert!(
                            printed.starts_with(expected),
                            "{version} {standard}: {statements}: {printed:?}"
                        );
                    }
                    (None, Err(error)) => assert!(error.contains("syntax error"), "{error}"),
                    (_, other) => panic!("{version} {standard}: {statements}: {other:?}"),
                }
            }
        }
    }
    for &(statement, message) in INVALID {
        let program = program(statement);
        index += 1;
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (language, generation, standard) in LANGUAGES {
            let errors = errors_without_notes(&program, language).unwrap();
            assert_eq!(errors.len(), 1, "{statement}: {errors:?}");
            assert_eq!(errors[0].1, message, "{statement}");
            for (simulator, _, version) in &references {
                let ran = if *simulator == "iverilog" {
                    run_iverilog_as(generation, &source, work.path(), index)
                } else {
                    run_verilator_as(Some(standard), &source, work.path(), index)
                };
                assert!(ran.is_err(), "{version} reads `{statement}`: {ran:?}");
            }
        }
    }
}
