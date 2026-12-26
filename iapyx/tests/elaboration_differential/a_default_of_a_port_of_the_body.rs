//! A default value written after a port the body of a task or a function
//! declares, `task t; input a = 1;` and `output q = a;` alike (IEEE
//! 1364-2005 A.2.4, A.2.5; IEEE 1800-2017 A.2.6, A.2.7): what elaboration
//! reads of the forms it is written in, and what each reference does with
//! them. The grammar of a port declaration of a body gives each port a name
//! and no value. Icarus Verilog 13.0 refuses each declaration with a syntax
//! error; Verilator 5.050, the unpinned local release, reads it and takes
//! no default from it: a call that leaves the argument out is refused as it
//! is for an argument with no default. Where they disagree,
//! `docs/elaboration-coverage/disagreements/` records it.

use super::*;

/// One declaration with a default after a port of its body, and who
/// reads the program it stands in.
struct Row {
    /// The declaration of the subroutine, among the items of `top`.
    declaration: &'static str,
    /// The call of the subroutine, in a process of `top`.
    call: &'static str,
    icarus: bool,
    verilator: bool,
    /// Whether elaboration reads it without an error.
    ours: bool,
}

const fn row(
    declaration: &'static str,
    call: &'static str,
    icarus: bool,
    verilator: bool,
    ours: bool,
) -> Row {
    Row {
        declaration,
        call,
        icarus,
        verilator,
        ours,
    }
}

const INPUT: &str = "task t;\n    input a = 1;\n    r = a;\n  endtask";
const OUTPUT: &str = "task t;\n    input a;\n    output q = 2;\n    q = a;\n  endtask";
const INOUT: &str = "task t;\n    inout x = 3;\n    x = x + 1;\n  endtask";
const FUNCTION: &str = "function [7:0] f;\n    input [3:0] a = 1;\n    f = a;\n  endfunction";
const TWO: &str = "task t;\n    input a = 1, b = 2;\n    r = a + b;\n  endtask";

/// What each reference accepts of a program with a default after a port of
/// the body of a subroutine, read as Verilog-2005 and as SystemVerilog,
/// and what elaboration reads. Icarus Verilog refuses each with a syntax
/// error at the declaration, whatever the call. Verilator reads each
/// declaration, and refuses a call that leaves the argument out as it
/// refuses one that leaves out an argument with no default. Elaboration
/// follows the grammar: the default is a syntax error at the value.
#[test]
fn a_default_of_a_port_of_the_body_is_read_as_recorded() {
    let rows = [
        row(INPUT, "t(2)", false, true, false),
        row(INPUT, "t()", false, false, false),
        row(OUTPUT, "t(2, w)", false, true, false),
        row(INOUT, "t(w)", false, true, false),
        row(FUNCTION, "r = f(2)", false, true, false),
        row(TWO, "t(1, 2)", false, true, false),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "body-port-defaults");
    let mut failures = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let program = format!(
            "module top;\n  reg [7:0] r;\n  reg w;\n  {}\n  initial {};\nendmodule\n",
            row.declaration, row.call
        );
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
            let read = found.diagnostics.is_empty();
            if read != row.ours {
                failures.push(format!(
                    "case {index}, {language:?}: iapyx reads `{} {}` as {} and the record says \
                     {}: {}",
                    row.declaration,
                    row.call,
                    read,
                    row.ours,
                    found.render()
                ));
            }
            let source = work.path().join(format!("case{index}.sv"));
            fs::write(&source, &program).expect("the source");
            for (simulator, _, version) in &references {
                let expected = match *simulator {
                    "iverilog" => row.icarus,
                    _ => row.verilator,
                };
                let flags = reference_flags(simulator, language);
                let model = work.path().join(format!("case{index}.vvp"));
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                if accepted != expected {
                    failures.push(format!(
                        "case {index}, {language:?}: {simulator} {version} reads `{} {}` \
                         otherwise than recorded: {printed}",
                        row.declaration, row.call
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Verilator reads the declaration and takes no default from it: a call
/// that leaves the port out is refused as one that leaves out an argument
/// with no default, `Missing argument on non-defaulted argument`. Icarus
/// Verilog refuses the declaration itself with a syntax error. Elaboration
/// reports the default, and the call as well, as the argument has no
/// default.
#[test]
fn a_call_that_leaves_out_a_port_of_the_body_with_a_default_is_refused_by_every_reader() {
    let program = format!(
        "module top;\n  reg [7:0] r;\n  {}\n  initial t();\nendmodule\n",
        INPUT
    );
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let parsed = language.parse(&program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let rendered = found.render();
        assert!(
            rendered.contains("a port the body of a task declares takes no default value"),
            "{language:?}: {rendered}"
        );
        assert!(
            rendered.contains("the argument `a` of the task `t` is not given by the call"),
            "{language:?}: {rendered}"
        );
    }
    let references = references();
    let work = Scratch::new("iapyx-elab", "body-port-default-call");
    let source = work.path().join("call.sv");
    fs::write(&source, &program).expect("the source");
    for (simulator, _, version) in &references {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let flags = reference_flags(simulator, language);
            let model = work.path().join("call.vvp");
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            assert!(
                !accepted,
                "{simulator} {version} reads the program: {printed}"
            );
            let wanted = match *simulator {
                "iverilog" => "syntax error",
                _ => "Missing argument on non-defaulted argument",
            };
            assert!(
                printed.contains(wanted),
                "{simulator} {version}, {language:?} prints otherwise than recorded: {printed}"
            );
        }
    }
}
