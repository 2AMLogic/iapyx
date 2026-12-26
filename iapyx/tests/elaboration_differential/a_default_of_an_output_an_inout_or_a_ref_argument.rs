//! A default value of an `output`, an `inout` or a `ref` argument (IEEE
//! 1800-2017 §13.5.3): what elaboration reads of the forms it is written
//! in, and what each reference accepts of them. The standard gives the
//! direction of a defaulted argument as `input`, `inout`, `output` or
//! `ref`, and its example binds an `output` default to a variable of the
//! module. Icarus Verilog 13.0 reports each such default unsupported;
//! Verilator 5.050, the unpinned local release, reads a declaration whose
//! defaulted argument no call leaves out, and refuses a call that leaves
//! out an `output` default. Where they disagree,
//! `docs/elaboration-coverage/disagreements/` records it.

use super::*;

/// One declaration of a task with a default, and who reads it.
struct Row {
    /// The declaration of the task, among the items of `top`.
    declaration: &'static str,
    /// The call of the task, in a process of `top`.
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

const OUTPUT: &str = "task automatic t (output int q = m, input int n = 7); q = n; endtask";
const OUTPUT_CONSTANT: &str =
    "task automatic t (output int q = 5, input int n = 7); q = n; endtask";
const INOUT: &str = "task automatic t (inout int q = m); q = q + 1; endtask";
const INOUT_CONSTANT: &str = "task automatic t (inout int q = 5); q = q + 1; endtask";
const REF: &str = "task automatic t (ref int q = m); q = q + 1; endtask";
const REF_CONSTANT: &str = "task automatic t (ref int q = 5); q = q + 1; endtask";

/// The program of the lowering, beside the calls that give every argument.
const LOWERED: &str = concat!(
    "module top;\n",
    "  int m, q2;\n",
    "  task automatic o (output int q = m, input int n = 7);\n",
    "    q = n;\n",
    "  endtask\n",
    "  task automatic i (inout int q = m);\n",
    "    q = q + 1;\n",
    "  endtask\n",
    "  task automatic r (ref int q = m);\n",
    "    q = q + 1;\n",
    "  endtask\n",
    "  task automatic s (output int q = m, input int n = 7);\n",
    "    #1 q = n;\n",
    "  endtask\n",
    "  initial begin\n",
    "    o();\n",
    "    o(, 1);\n",
    "    o(.n(2));\n",
    "    i();\n",
    "    r();\n",
    "    o(q2, 1);\n",
    "    s();\n",
    "  end\n",
    "endmodule\n",
);
const WANTED: &str = "begin o(m, 7); o(m, 1); o(m, 2); i(m); r(m); o(q2, 1); s(m, 7); end";

/// What each reference accepts of a declaration with a default of one of
/// these directions, read as SystemVerilog, and what elaboration reads.
/// Icarus Verilog refuses each declaration where it stands, whatever the
/// call. Verilator accepts a declaration whose defaulted argument no call
/// leaves out, refuses a call that leaves out an `output` default or a
/// constant `inout` or `ref` default, and accepts one that leaves out an
/// `inout` or a `ref` default naming a variable. Elaboration follows the
/// standard: the default is the actual of a call that leaves the argument
/// out, and is checked as an actual of its direction is.
#[test]
fn a_default_of_an_output_an_inout_or_a_ref_argument_is_read_as_recorded() {
    let rows = [
        row(OUTPUT, "t()", false, false, true),
        row(OUTPUT, "t(q2, 1)", false, true, true),
        row(OUTPUT_CONSTANT, "t(, 1)", false, false, false),
        row(OUTPUT_CONSTANT, "t(q2, 1)", false, true, true),
        row(INOUT, "t()", false, true, true),
        row(INOUT_CONSTANT, "t()", false, false, false),
        row(INOUT_CONSTANT, "t(q2)", false, true, true),
        row(REF, "t()", false, true, true),
        row(REF_CONSTANT, "t()", false, false, false),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "output-inout-ref-defaults");
    let mut failures = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let program = format!(
            "module top;\n  int m, q2;\n  {}\n  initial {};\nendmodule\n",
            row.declaration, row.call
        );
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let read = found.diagnostics.is_empty();
        if read != row.ours {
            failures.push(format!(
                "case {index}: iapyx reads `{} {}` as {} and the record says {}: {}",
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
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted != expected {
                failures.push(format!(
                    "case {index}: {simulator} {version} reads `{} {}` otherwise than recorded: \
                     {printed}",
                    row.declaration, row.call
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The design holds the default of an `output`, of an `inout` and of a
/// `ref` argument as it holds the default of an input, and a call that
/// leaves the argument out passes it as its actual (IEEE 1800-2017 §13.5.3):
/// by position, with an empty argument, and when the call names its other
/// arguments. A call that gives the argument passes what it writes.
#[test]
fn a_call_that_leaves_out_a_defaulted_argument_passes_the_default_as_its_actual() {
    let parsed = Language::SystemVerilog.parse(LOWERED);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let design = &found.design;
    let bodies = design
        .roots()
        .iter()
        .flat_map(|root| design.processes_of(*root))
        .filter_map(|process| match &design.process(process).kind {
            ProcessKind::Procedural { body, .. } => Some(design.stmt_text(*body)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(bodies, [WANTED], "{}", found.render());
    // Each declaration holds its default with the direction of its argument.
    let mut held = Vec::new();
    for declared in design.subroutines() {
        held.push(format!(
            "{}:{}",
            declared.name,
            declared
                .arguments
                .iter()
                .map(|argument| format!(
                    "{:?}={}",
                    argument.direction,
                    argument
                        .default
                        .map_or("<none>".to_owned(), |default| { design.expr_text(default) })
                ))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    held.sort();
    assert_eq!(
        held,
        [
            "i:Inout=m",
            "o:Output=m,Input=7",
            "r:Ref=m",
            "s:Output=m,Input=7",
        ],
        "{}",
        found.render()
    );
}
