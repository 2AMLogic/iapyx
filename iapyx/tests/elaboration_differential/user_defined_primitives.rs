//! User-defined primitives (IEEE 1364-2005 clause 8; IEEE 1800 clause
//! clause 29): what the design holds of a primitive beside what the pinned
//! references read of it, and the rules of the clause each refuses.

use super::*;

/// What a reference does with a program.
#[derive(Clone, Copy)]
enum Verdict {
    /// Accepts it.
    Read,
    /// Refuses it, with this text on its stderr.
    Refuses(&'static str),
    /// Stops on an assertion of its own or faults.
    Crashes,
}

/// A program of the comparison: its name, its text, its language, what
/// each reference does with it and what elaboration reports, `None` for a
/// program it reads whole.
type Case = (
    &'static str,
    String,
    Language,
    Verdict,
    Verdict,
    Option<&'static str>,
);

fn program(primitive: &str, instances: &str) -> String {
    format!("module top; wire o, o2, q, a, b, c, clk, d;\n{instances}endmodule\n{primitive}")
}

const COMBINATIONAL: &str = "  table 0 0 : 1 ; 0? : 1 ; ?0 : 1 ; 1 1 : 0 ; endtable\n";
const SEQUENTIAL: &str =
    "  table (01) 0 : ? : 0 ; (01) 1 : ? : 1 ; (0x) ? : ? : - ; r x : b : x ; endtable\n";

/// Both references read a primitive written as either header gives it,
/// with every symbol a table has, and elaboration reads each whole with no
/// diagnostic.
#[test]
fn user_defined_primitives_are_read_as_both_references_read_them() {
    let cases: Vec<Case> = vec![
        (
            "combinational, ANSI header",
            program(
                &format!("primitive p (output o, input a, input b);\n{COMBINATIONAL}endprimitive\n"),
                "p u1 (o, a, b);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "combinational, list of names",
            program(
                &format!("primitive p (o, a, b); output o; input a, b;\n{COMBINATIONAL}endprimitive\n"),
                "p u1 (o, a, b);\np #2 u2 (o, a, b);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "sequential, list of names",
            program(
                &format!(
                    "primitive p (q, clk, d); output q; reg q; input clk, d; initial q = 1'bx;\n{SEQUENTIAL}endprimitive\n"
                ),
                "p u1 (q, clk, d);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "sequential, read as IEEE 1800",
            program(
                &format!(
                    "primitive p (q, clk, d); output q; reg q; input clk, d; initial q = 1'b0;\n{SEQUENTIAL}endprimitive\n"
                ),
                "p u1 (q, clk, d);\n",
            ),
            Language::SystemVerilog,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "a closing label naming another primitive",
            program(
                &format!("primitive p (output o, input a, input b);\n{COMBINATIONAL}endprimitive : other\n"),
                "p u1 (o, a, b);\n",
            ),
            Language::SystemVerilog,
            Verdict::Refuses("primitive end label `other` doesn't match primitive name `p`"),
            Verdict::Refuses("End label 'other' does not match begin label 'p'"),
            Some("`other` does not name the primitive `p` it closes"),
        ),
        // An escaped identifier is one name, whatever it spells (A.5.1).
        (
            "a closing label that escapes a keyword",
            program(
                &format!("primitive \\new (output o, input a, input b);\n{COMBINATIONAL}endprimitive : \\new \n"),
                "\\new u1 (o, a, b);\n",
            ),
            Language::SystemVerilog,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "a closing label that escapes `::`",
            program(
                &format!("primitive \\p::other (output o, input a, input b);\n{COMBINATIONAL}endprimitive : \\p::other \n"),
                "\\p::other u1 (o, a, b);\n",
            ),
            Language::SystemVerilog,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "`reg` declared before `output`",
            program(
                &format!(
                    "primitive p (q, clk, d); reg q; output q; input clk, d;\n{SEQUENTIAL}endprimitive\n"
                ),
                "p u1 (q, clk, d);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "rows written as runs of digits",
            program(
                "primitive p (output o, input a, input b); table 00 : 0 ; 01 : 1 ; 10 : 1 ; 11 : 0 ; endtable endprimitive\n",
                "p u1 (o, a, b);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "sequential rows written as runs of digits",
            program(
                "primitive p (output reg q, input c, input d); table (01) 0 : ? : 0 ; 00 : ? : - ; 11 : 0 : 1 ; endtable endprimitive\n",
                "p u1 (q, c, d);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "named connections",
            program(
                "primitive p (output o, input a); table 0 : 1 ; 1 : 0 ; endtable endprimitive\n",
                "p u1 (.a(a), .o(o));\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
        (
            "the output is not the first port",
            program(
                "primitive p (input a, output o); table 0 : 0 ; endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("syntax error"),
            Verdict::Refuses("First UDP port must be the output port"),
            Some("the first port of a primitive is its output"),
        ),
        (
            "no port",
            program(
                "primitive p (); table 0 : 1 ; endtable endprimitive\n",
                "",
            ),
            Language::Verilog2005,
            Verdict::Refuses("syntax error"),
            Verdict::Read,
            Some("declares no port"),
        ),
        (
            "no input port",
            program(
                "primitive p (output o); table : 1 ; endtable endprimitive\n",
                "p u1 (o);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("syntax error"),
            Verdict::Refuses("syntax error"),
            Some("declares no input port"),
        ),
        (
            "a run of levels that starts with a letter",
            program(
                "primitive p (output o, input a, input b); table x0 : 1 ; endtable endprimitive\n",
                "p u1 (o, a, b);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("syntax error"),
            Verdict::Read,
            Some("`x0` is no symbol of the table of a primitive"),
        ),
        (
            "a second output",
            program(
                "primitive p (output o, output o2, input a); table 0 : 1 ; endtable endprimitive\n",
                "p u1 (o, o2, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("syntax error"),
            Verdict::Refuses("2 output ports for UDP table, there must be one output port"),
            Some("is a second output port"),
        ),
        (
            "a row with another number of symbols than inputs",
            program(
                "primitive p (output o, input a, input b); table 0 : 1 ; 1 1 0 : 0 ; endtable endprimitive\n",
                "p u1 (o, a, b);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("does not match the number of input table entries"),
            Verdict::Refuses("Incorrect number of input values, expected 2, got 1"),
            Some("the row gives 1 symbols for the 2 inputs"),
        ),
        (
            "an empty table",
            program(
                "primitive p (output o, input a); table endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("Empty UDP table"),
            Verdict::Refuses("syntax error"),
            Some("the table of the primitive `p` is empty"),
        ),
        (
            "a port a list of names does not declare",
            program(
                "primitive p (o, a, b); output o; input a; table 0 : 1 ; endtable endprimitive\n",
                "p u1 (o, a, b);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("missing input declaration"),
            Verdict::Refuses("Input/output/inout declaration not found for port"),
            Some("is declared neither `output` nor `input`"),
        ),
        (
            "a declaration of a name the header does not list",
            program(
                "primitive p (o, a); output o; input a, c; table 0 : 1 ; endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Refuses("Input/output/inout does not appear in port list"),
            Some("and is no port of the primitive"),
        ),
        (
            "a `?` the output of a row gives",
            program(
                "primitive p (output o, input a); table 0 : ? ; endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("errors in UDP table"),
            Verdict::Refuses("Illegal value for combinational UDP line output"),
            Some("the output of a row of a combinational primitive is"),
        ),
        (
            "a `?` the next state gives",
            program(
                "primitive p (q, a); output q; reg q; input a; table 0 : 0 : ? ; endtable endprimitive\n",
                "p u1 (q, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("errors in UDP table"),
            Verdict::Refuses("Illegal value for sequential UDP line output"),
            Some("the next state of a row is"),
        ),
        (
            "a `z` in a table, read as IEEE 1800 too",
            program(
                "primitive p (output o, input a); table z : 1 ; endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::SystemVerilog,
            Verdict::Refuses("errors in UDP table"),
            Verdict::Refuses("error"),
            Some("`z` is no symbol of the table of a primitive"),
        ),
        (
            "an instance with fewer terminals than the primitive has ports",
            program(
                "primitive p (output o, input a, input b); table 0 0 : 1 ; endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("Wrong number of ports. Expecting 3, got 2"),
            Verdict::Read,
            Some("the primitive `p` takes 3 terminals, and has 2"),
        ),
        (
            "an instance with more terminals than the primitive has ports",
            program(
                "primitive p (output o, input a, input b); table 0 0 : 1 ; endtable endprimitive\n",
                "p u2 (o, a, b, c);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("Wrong number of ports. Expecting 3, got 4"),
            Verdict::Refuses("Pin not found"),
            Some("the primitive `p` takes 3 terminals, and has 4"),
        ),
        (
            "a row of three groups under an output that is not `reg`",
            program(
                "primitive p (output o, input a); table 0 : 0 : 1 ; endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Crashes,
            Verdict::Refuses("For sequential UDP, the output must be of 'reg' data type"),
            Some("so a row of its table gives the inputs and the output alone"),
        ),
        (
            "a row of two groups under an output that is `reg`",
            program(
                "primitive p (output reg q, input a); table 0 : 1 ; endtable endprimitive\n",
                "p u1 (q, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Crashes,
            Verdict::Refuses("For combinational UDP, the output must not be a 'reg' data type"),
            Some("so a row of its table gives the inputs, the current state and the next state"),
        ),
        (
            "the `initial` of a primitive whose output is not `reg`",
            program(
                "primitive p (output o, input a); initial o = 1'b0; table 0 : 1 ; endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Refuses("syntax error"),
            Verdict::Read,
            Some("`initial` gives the output of a sequential primitive"),
        ),
        (
            "the `initial` of another port",
            program(
                "primitive p (q, a); output q; reg q; input a; initial a = 1'b0; table 0 : 0 : 1 ; endtable endprimitive\n",
                "p u1 (q, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Refuses("Assigning to input/const variable"),
            Some("`a` is not the output port"),
        ),
        (
            "an edge in the row of a combinational primitive",
            program(
                "primitive p (output o, input a); table (01) : 1 ; endtable endprimitive\n",
                "p u1 (o, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Refuses("There should not be a edge trigger for combinational UDP table line"),
            Some("a row of a combinational primitive gives a level for each input"),
        ),
        (
            "two edges in one row",
            program(
                "primitive p (q, a, b); output q; reg q; input a, b; table (01) r : ? : 0 ; endtable endprimitive\n",
                "p u1 (q, a, b);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Refuses("There can be only one edge trigger"),
            Some("one input of a row of a primitive's table gives an edge"),
        ),
        (
            "a port declared twice",
            program(
                "primitive p (output o, input a, input a); table 0 0 : 1 ; endtable endprimitive\n",
                "p u1 (o, a, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Refuses("Duplicate declaration of signal"),
            Some("is declared twice as a port"),
        ),
        (
            "a sequential primitive written with the ANSI header",
            program(
                "primitive p (output reg q, input a);\n  table (01) : ? : 1 ; (10) : ? : 0 ; (0x) : ? : - ; endtable\nendprimitive\n",
                "p u1 (q, a);\n",
            ),
            Language::Verilog2005,
            Verdict::Read,
            Verdict::Read,
            None,
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "user-defined-primitives");
    let mut failures = Vec::new();
    for (index, (name, text, language, icarus, verilator, reported)) in cases.iter().enumerate() {
        let parsed = language.parse(text);
        if !parsed.is_ok() {
            failures.push(format!(
                "`{name}`: the parser refuses it: {}",
                parsed.render("top.v")
            ));
        }
        let file = if language.is_systemverilog() {
            "top.sv"
        } else {
            "top.v"
        };
        let found = elaborate(vec![SourceFile::new(file, parsed)], None);
        let errors: Vec<&iapyx::design::Diagnostic> = found
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect();
        match reported {
            None => {
                if !found.diagnostics.is_empty() || !found.design.is_complete() {
                    failures.push(format!(
                        "`{name}`: elaboration reports:\n{}",
                        found.render()
                    ));
                }
                if found.design.udps().len() != 1 {
                    failures.push(format!("`{name}`: the design holds no primitive"));
                }
            }
            Some(message) => {
                if !errors.iter().any(|diagnostic| {
                    diagnostic.code == Code::Udp && diagnostic.message.contains(message)
                }) {
                    failures.push(format!(
                        "`{name}`: elaboration does not report `{message}`:\n{}",
                        found.render()
                    ));
                }
            }
        }
        let path = work.path().join(format!("case{index}.v"));
        fs::write(&path, text).expect("the source");
        for (simulator, _, version) in &references {
            let expected = if *simulator == "iverilog" {
                *icarus
            } else {
                *verilator
            };
            let (accepted, output) = read_by(simulator, *language, &path);
            let verdict = match (accepted, expected) {
                (true, Verdict::Read) => continue,
                (false, Verdict::Refuses(text)) if output.contains(text) => continue,
                (false, Verdict::Crashes) => continue,
                (true, _) => "reads".to_owned(),
                (false, Verdict::Read) => "refuses".to_owned(),
                (false, Verdict::Refuses(_)) => "refuses with other words".to_owned(),
            };
            failures.push(format!(
                "`{name}`: {simulator} {version} was recorded to {verdict} it: {output}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Both references run a combinational and a sequential primitive and
/// print what the tables give, each with a reading of its own that
/// `178-the-first-value-of-the-output-of-a-primitive.md` records: Icarus
/// Verilog 13.0 gives the output `x` until a row sets it, where the
/// `initial` statement gives `1'b0`, and Verilator 5.054 is two-state, so
/// an `x` input reads `0` and the row of a `0` gives the output. Elaboration
/// holds the tables and the first value; running them is the kernel's.
#[test]
fn user_defined_primitives_run_as_the_references_run_them() {
    let text = format!(
        concat!(
            "primitive nand2 (output y, input a, input b);\n",
            "{COMBINATIONAL}endprimitive\n",
            "primitive dff (q, clk, d);\n",
            "  output q; reg q;\n",
            "  input clk, d;\n",
            "  initial q = 1'b0;\n",
            "{SEQUENTIAL}endprimitive\n",
            "module top;\n",
            "  reg a, b, clk, d;\n",
            "  wire y, q;\n",
            "  nand2 g (y, a, b);\n",
            "  dff u (q, clk, d);\n",
            "  initial begin\n",
            "    a = 0; b = 0; clk = 0; d = 0;\n",
            "    #1 $display(\"t=%0t y=%b q=%b\", $time, y, q);\n",
            "    a = 1; b = 1; d = 1;\n",
            "    #1 $display(\"t=%0t y=%b q=%b\", $time, y, q);\n",
            "    clk = 1;\n",
            "    #1 $display(\"t=%0t y=%b q=%b\", $time, y, q);\n",
            "    a = 1'bx; d = 0; clk = 0;\n",
            "    #1 $display(\"t=%0t y=%b q=%b\", $time, y, q);\n",
            "    clk = 1;\n",
            "    #1 $display(\"t=%0t y=%b q=%b\", $time, y, q);\n",
            "  end\n",
            "endmodule\n",
        ),
        COMBINATIONAL = COMBINATIONAL,
        SEQUENTIAL = SEQUENTIAL,
    );
    let parsed = Language::Verilog2005.parse(&text);
    assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
    let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(found.design.udps().len(), 2);
    assert_eq!(found.design.udps()[0].entries.len(), 4);
    assert_eq!(found.design.udps()[1].entries.len(), 4);
    assert_eq!(
        found.design.udps()[1].initial,
        Some(Const::int(0, 1, false))
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "user-defined-primitives-run");
    let source = work.path().join("top.v");
    fs::write(&source, &text).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let ran = if *simulator == "iverilog" {
            run_iverilog_as("-g2005", &source, work.path(), index)
        } else {
            run_verilator_as(Some("1364-2005"), &source, work.path(), index)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        let expected: [&str; 5] = if *simulator == "iverilog" {
            [
                "t=1 y=1 q=x",
                "t=2 y=0 q=x",
                "t=3 y=0 q=1",
                "t=4 y=x q=x",
                "t=5 y=x q=0",
            ]
        } else {
            [
                "t=1 y=1 q=0",
                "t=2 y=0 q=0",
                "t=3 y=0 q=1",
                "t=4 y=1 q=1",
                "t=5 y=1 q=0",
            ]
        };
        assert_eq!(lines(&ran), expected, "{simulator} {version}: {ran}");
    }
}

/// Neither reference reports the rows IEEE 1800-2017 §29.3.4 rules out, and
/// each decides for itself which row of a disagreeing pair gives the output,
/// as `1197-rows-of-a-primitive-that-disagree.md` records. Icarus Verilog 13.0
/// takes the row that gives `0` in either order. Verilator 5.054 takes the
/// later row, and the `p` row over the `*` row in either order. Icarus
/// Verilog runs an all-`x` row that gives `1`; Verilator, two-state, reads
/// the input as `0`. Elaboration reports each table.
#[test]
fn rows_that_disagree_are_read_by_both_references_and_reported_here() {
    const LEVEL: &str = "0 ? : ? : 0 ; 1 0 : ? : - ; ";
    const HOLD: &str = "? * : ? : - ; ";
    // A name, the rows that agree, the two rows that do not, and whether
    // the primitive is sequential.
    let pairs: [(&str, &str, [&str; 2], bool); 5] = [
        ("twice", "0 ? : 0 ; ", ["1 ? : 0 ; ", "1 ? : 1 ; "], false),
        (
            "wild",
            "0 0 : 0 ; 1 0 : 0 ; ",
            ["? 1 : 0 ; ", "b 1 : 1 ; "],
            false,
        ),
        ("level", LEVEL, ["1 1 : ? : 0 ; ", "1 1 : ? : 1 ; "], true),
        (
            "rising",
            HOLD,
            ["r 1 : ? : 0 ; ", "(01) 1 : ? : 1 ; "],
            true,
        ),
        ("positive", HOLD, ["p 1 : ? : 0 ; ", "* 1 : ? : 1 ; "], true),
    ];
    let mut primitives = String::new();
    let mut instances = String::new();
    let mut shown = Vec::new();
    for (name, agreed, [first, second], sequential) in pairs {
        for (order, rows) in [[first, second], [second, first]].iter().enumerate() {
            let name = format!("{name}{order}");
            // Icarus Verilog reads no `initial` after an ANSI header.
            let declarations = if sequential {
                "output y; reg y; input a, b; initial y = 1'b0; "
            } else {
                "output y; input a, b; "
            };
            primitives.push_str(&format!(
                "primitive {name} (y, a, b); {declarations}table {agreed}{}{} endtable endprimitive\n",
                rows[0], rows[1]
            ));
            instances.push_str(&format!(
                "  wire {name}_y; {name} u_{name} ({name}_y, a, b);\n"
            ));
            shown.push(name);
        }
    }
    primitives.push_str(
        "primitive unknown (output y, input a); table 0 : 0 ; 1 : 0 ; x : 1 ; endtable endprimitive\n\
         primitive held (output reg y, input a); table 0 : ? : 0 ; 1 : ? : 0 ; x : ? : 1 ; endtable endprimitive\n",
    );
    let format: Vec<String> = shown.iter().map(|name| format!("{name}=%b")).collect();
    let values: Vec<String> = shown.iter().map(|name| format!("{name}_y")).collect();
    let text = format!(
        "module top;\n  reg a, b, c;\n{instances}  wire m, n; unknown u_m (m, c); held u_n (n, c);\n  initial begin\n    a = 0; b = 0; c = 0;\n    #1 b = 1;\n    #1 a = 1; c = 1'bx;\n    #1 $display(\"{}\", {});\n    $display(\"unknown=%b held=%b\", m, n);\n  end\nendmodule\n{primitives}",
        format.join(" "),
        values.join(", ")
    );

    let parsed = Language::Verilog2005.parse(&text);
    assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
    let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    assert!(
        found
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == Code::Udp),
        "{}",
        found.render()
    );
    // One for each of the ten tables with a disagreeing pair and the two
    // with an all-`x` row.
    assert_eq!(found.diagnostics.len(), 12, "{}", found.render());

    let references = references();
    let work = Scratch::new("iapyx-elab", "user-defined-primitives-disagreeing");
    let source = work.path().join("top.v");
    fs::write(&source, &text).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let (accepted, stderr) = read_by(simulator, Language::Verilog2005, &source);
        assert!(
            accepted && !stderr.contains("warning") && !stderr.contains("Warning"),
            "{simulator} {version}: {stderr}"
        );
        let ran = if *simulator == "iverilog" {
            run_iverilog_as("-g2005", &source, work.path(), index)
        } else {
            run_verilator_as(Some("1364-2005"), &source, work.path(), index)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        let expected: [&str; 2] = if *simulator == "iverilog" {
            [
                "twice0=0 twice1=0 wild0=0 wild1=0 level0=0 level1=0 rising0=0 rising1=0 positive0=0 positive1=0",
                "unknown=1 held=1",
            ]
        } else {
            [
                "twice0=1 twice1=0 wild0=1 wild1=0 level0=1 level1=0 rising0=1 rising1=0 positive0=0 positive1=0",
                "unknown=0 held=0",
            ]
        };
        assert_eq!(lines(&ran), expected, "{simulator} {version}: {ran}");
    }
}
