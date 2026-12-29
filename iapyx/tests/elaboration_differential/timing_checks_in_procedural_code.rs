//! A system timing check called as a statement outside a specify block
//! (IEEE 1364-2005 clause 15; IEEE 1800 §31.2, A.7.5.1): Icarus Verilog
//! 13.0 and Verilator 5.054 refuse each with a syntax error at the check,
//! and elaboration refuses it at its name.

use super::*;

const REFUSED: &str = "`$setup` is a system timing check and is written in a specify block \
                       alone, not as a statement (IEEE 1364-2005 clause 15; IEEE 1800 §31.2, \
                       A.7.5.1)";

/// Where a statement stands, and the check it writes.
const PLACES: &[(&str, &str)] = &[
    ("an `initial` process", "initial $setup(a, b, 1);"),
    ("a call without its parentheses", "initial $setup;"),
    ("an `always` process", "always @* $setup(a, b, 1);"),
    (
        "the body of a task a call reaches",
        "task t; $setup(a, b, 1); endtask\n  initial t;",
    ),
    (
        "the body of a function a call reaches",
        concat!(
            "function f; input x; begin $setup(a, b, 1); f = x; end endfunction\n",
            "  initial b = f(1);"
        ),
    ),
    ("a named block", "initial begin : blk $setup(a, b, 1); end"),
    ("a branch of an `if`", "initial if (a) $setup(a, b, 1);"),
    (
        "a branch of a `fork` block",
        "initial fork $setup(a, b, 1); join",
    ),
];

/// The step of a `for` header, which takes a call in SystemVerilog alone
/// (IEEE 1800 A.6.8).
const STEP: &str = "initial for (int i = 0; i < 2; $setup(a, b, 1)) ;";

fn program(statement: &str) -> String {
    format!("module top;\n  reg a, b;\n  {statement}\nendmodule\n")
}

#[test]
fn a_timing_check_as_a_statement_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "timing-check-statement");
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        for (place, statement) in PLACES {
            check(&references, &work, language, place, statement);
        }
    }
    check(
        &references,
        &work,
        Language::SystemVerilog,
        "the step of a `for` header",
        STEP,
    );
}

/// Elaboration refuses the check at its name and neither reference reads
/// the program.
fn check(
    references: &[(&'static str, PathBuf, String)],
    work: &Scratch,
    language: Language,
    place: &str,
    statement: &str,
) {
    let text = program(statement);
    let (errors, found) =
        errors(&text, language).unwrap_or_else(|error| panic!("{place}, {language:?}: {error}"));
    let shown = without_notes(errors);
    let wanted = [(place_at(&text), REFUSED.to_owned())];
    assert_eq!(
        shown,
        wanted,
        "{place}, {language:?}: {:?} is not {:?}: {}",
        shown,
        wanted,
        found.render()
    );
    assert!(
        found.has_errors(),
        "{place}, {language:?}: {}",
        found.render()
    );
    let source = work.path().join("top.sv");
    fs::write(&source, &text).expect("the source");
    for (index, (simulator, _, _)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, language);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            !accepted,
            "{place}, {language:?}: {simulator} reads a timing check as a statement"
        );
        assert!(
            stderr.contains("syntax error"),
            "{place}, {language:?}, {simulator}: {stderr}"
        );
    }
}

/// `line:column` of the first `$` of `text`.
fn place_at(text: &str) -> String {
    line_column(text, text.find('$').expect("the check is written"))
}
