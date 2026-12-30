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

/// A required operand left out, which elaboration and both references
/// refuse: of a function, whether or not its value is read, and of a task.
const REQUIRED: [(&str, &str); 5] = [
    ("a = $signed(a,);", "function `$signed`"),
    ("a = $clog2(,);", "function `$clog2`"),
    ("a = $random(,);", "function `$random`"),
    ("$clog2(,);", "function `$clog2`"),
    ("$fdisplay(, \"abc\");", "task `$fdisplay`"),
];

/// The generation of Icarus Verilog and the language of Verilator each
/// language of elaboration is compared with.
const LANGUAGES: [(Language, &str, &str); 2] = [
    (Language::Verilog2005, "-g2005", "1364-2005"),
    (Language::SystemVerilog, "-g2012", "1800-2017"),
];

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
    for (statement, callee) in REQUIRED {
        let program = program(statement);
        index += 1;
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (language, generation, standard) in LANGUAGES {
            let errors = errors_without_notes(&program, language).unwrap();
            assert_eq!(errors.len(), 1, "{statement}: {errors:?}");
            assert_eq!(
                errors[0].1,
                format!("an argument of the system {callee} cannot be left out")
            );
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
