//! A part select whose bounds run against the direction of the declaration,
//! `a[1:2]` of `input [3:0] a`, where the statement can run, in the
//! positions no typing query covered (#1077): a continuous assignment, a
//! net declaration assignment, a target, a port connection, an event
//! control, a task argument, a condition and a system task argument. The
//! row is `docs/elaboration-coverage/disagreements/1077-reversed-select-each-position.md`.

use super::*;

/// `line:column` of the byte `at` of `source`.
fn line_column(source: &str, at: usize) -> String {
    let line = source[..at].matches('\n').count() + 1;
    let column = at - source[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
    format!("{line}:{column}")
}

/// Where the `[` of the select `written` stands in `source`, as
/// `line:column`. A select is written after what it selects, `a[1:2]` or
/// `mem[1][1:2]`, and the error stands at its last `[`.
fn place(source: &str, written: &str) -> String {
    let at = source
        .find(written)
        .expect("`written` is written in the source")
        + written.rfind('[').expect("a select has a `[`");
    line_column(source, at)
}

/// The errors elaboration reports for `source` read as `language`, each as
/// `line:column` and message, and what it elaborated.
fn errors(source: &str, language: Language) -> Result<(Vec<(String, String)>, Elaborated), String> {
    let parsed = language.parse(source);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let errors = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let position = diagnostic
                .loc
                .and_then(|loc| found.design.position(loc))
                .expect("an error stands somewhere")
                .to_string();
            let place = position.strip_prefix("top.sv:").unwrap_or(&position);
            (place.to_owned(), diagnostic.message.clone())
        })
        .collect();
    Ok((errors, found))
}

/// The module of a position inside one module: `z` is a net a continuous
/// assignment drives, `y` a variable a process assigns, and `a` the vector
/// the select reads.
fn program(body: &str) -> String {
    format!(
        "module top(input [3:0] a, output [3:0] z, output reg [3:0] y);\n  parameter P = 2;\n  \
         {body}\nendmodule\n"
    )
}

/// The first bound of a part select shall address the more significant bit
/// (IEEE 1800-2017 §11.5.1). Icarus Verilog 13.0 refuses the select in
/// every position below, Verilator reads each with a warning `SELRANGE`,
/// and elaboration refuses each at the select with one error, read as
/// Verilog-2005 and as SystemVerilog. Before #1077 only the value of a
/// procedural assignment and the argument of a function called there were
/// refused: the typing layer found those, and no typing query stood over
/// the other positions.
#[test]
fn a_reversed_part_select_is_refused_in_each_position_where_the_statement_can_run() {
    const WRONG_SIDE: &str = "the left bound of a part-select is on the wrong side of its right \
                              bound for the declared direction";
    // (where the select stands, the body of the module, the select as written)
    const INSIDE: [(&str, &str, &str); 17] = [
        (
            "as the value of a continuous assignment",
            "assign z[1:0] = a[1:2];",
            "a[1:2]",
        ),
        (
            "as the value of a continuous assignment, under an operator",
            "assign z[1:0] = ~a[1:2];",
            "a[1:2]",
        ),
        (
            "as the value of a continuous assignment, of a vector declared ascending",
            "wire [0:3] v = a;\n  assign z[1:0] = v[2:1];",
            "v[2:1]",
        ),
        (
            "as the assignment of a net declaration",
            "wire [1:0] w = a[1:2];",
            "a[1:2]",
        ),
        (
            "as the target of a continuous assignment",
            "assign z[1:2] = a[1:0];",
            "z[1:2]",
        ),
        (
            "as the target of a blocking assignment",
            "always @* y[1:2] = a[1:0];",
            "y[1:2]",
        ),
        (
            "as the target of a nonblocking assignment",
            "always @* y[1:2] <= a[1:0];",
            "y[1:2]",
        ),
        (
            "as the target of an assignment, of a vector declared ascending",
            "reg [0:3] r;\n  always @* r[2:1] = a[1:0];",
            "r[2:1]",
        ),
        (
            "as the target of an assignment, with bounds a parameter gives",
            "always @* y[P-1:2] = a[1:0];",
            "y[P-1:2]",
        ),
        (
            "as the target of an assignment, inside a concatenation",
            "always @* {y[3:2], y[1:2]} = a;",
            "y[1:2]",
        ),
        (
            "as the index of a target",
            "always @* y[a[1:2]] = 1'b1;",
            "a[1:2]",
        ),
        (
            "as the target of an assignment to an element of an unpacked array",
            "reg [3:0] mem [0:1];\n  always @* mem[1][1:2] = a[1:0];",
            "mem[1][1:2]",
        ),
        ("in an event control", "always @(a[1:2]) y = a;", "a[1:2]"),
        (
            "as a task output argument",
            "task k;\n    output [1:0] o;\n    begin\n      o = 2'b01;\n    end\n  endtask\n  \
             always @* k(y[1:2]);",
            "y[1:2]",
        ),
        (
            "as the condition of an `if`",
            "always @* if (a[1:2]) y = 4'b1111;",
            "a[1:2]",
        ),
        (
            "as the expression of a `case`",
            "always @* case (a[1:2])\n    2'b00: y = 4'b0000;\n    default: y = 4'b1111;\n  \
             endcase",
            "a[1:2]",
        ),
        (
            "as a system task argument",
            "initial $display(\"%b\", a[1:2]);",
            "a[1:2]",
        ),
    ];
    // The positions that need another module than `top`: the select is an
    // actual of a port of `leaf`, on the side it gives a value and on the
    // side it takes one.
    const CONNECTIONS: [(&str, &str, &str); 2] = [
        (
            "as an input port connection",
            "module leaf(input [1:0] p);\nendmodule\nmodule top(input [3:0] a);\n  leaf \
             u(.p(a[1:2]));\nendmodule\n",
            "a[1:2]",
        ),
        (
            "as an output port connection",
            "module leaf(output [1:0] p);\n  assign p = 2'b01;\nendmodule\nmodule top;\n  \
             wire [3:0] a;\n  wire [1:0] z;\n  leaf u(.p(a[1:2]));\n  assign z = a[3:2];\n\
             endmodule\n",
            "a[1:2]",
        ),
    ];
    // Each is read by elaboration and by both references with no diagnostic
    // of the select: a statement that cannot run (#1071), as a target, an
    // index and a target inside a concatenation alike.
    const READ: [(&str, &str); 4] = [
        (
            "as the target of an assignment in the branch `if (1'b0)` leaves",
            "always @* if (1'b0) y[1:2] = a;",
        ),
        (
            "as the target of a nonblocking assignment in that branch",
            "always @* if (1'b0) y[1:2] <= a[1:0];",
        ),
        (
            "as the index of a target in that branch",
            "always @* if (1'b0) y[a[1:2]] = 1'b1;",
        ),
        (
            "as the target of an assignment in the untaken `else` of `if (P == 2)`",
            "always @* begin\n    if (P == 2) y = a;\n    else y[P-1:2] = a[1:0];\n  end",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "reversed-select-positions");
    let inside = INSIDE
        .iter()
        .map(|&(where_, body, select)| (where_, program(body), select));
    let connections = CONNECTIONS
        .iter()
        .map(|&(where_, source, select)| (where_, source.to_owned(), select));
    let mut index = 0;
    for (read, where_, source, select) in inside
        .chain(connections)
        .map(|(where_, source, select)| (false, where_, source, select))
        .chain(
            READ.iter()
                .map(|&(where_, body)| (true, where_, program(body), "")),
        )
    {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let at = format!("a reversed select {where_}, read as {language:?}");
            let (found, elaborated) =
                errors(&source, language).unwrap_or_else(|error| panic!("{at}: {error}"));
            if read {
                assert!(found.is_empty(), "{at}: iapyx: {found:?}");
            } else {
                assert_eq!(
                    found,
                    [(place(&source, select), WRONG_SIDE.to_owned())],
                    "{at}: iapyx"
                );
            }
            assert!(
                elaborated.design.is_complete(),
                "{at}: iapyx does not read the whole design"
            );
            let path = work.path().join(format!("case{index}.sv"));
            index += 1;
            fs::write(&path, &source).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("case{index}.vvp")),
                );
                if *simulator == "iverilog" {
                    if read {
                        assert!(
                            accepted,
                            "{at}: {simulator} {version} refuses it: {printed}"
                        );
                    } else {
                        // `part select a[1:2] is out of order.` for most, and
                        // `Part select z[1:2] indices reversed.` for a
                        // continuous assignment's target.
                        assert!(
                            !accepted
                                && (printed.contains("out of order")
                                    || printed.contains("reversed")),
                            "{at}: {simulator} {version} reads it otherwise: {printed}"
                        );
                    }
                } else {
                    assert!(
                        accepted && printed.contains("SELRANGE"),
                        "{at}: {simulator} {version} reads it otherwise: {printed}"
                    );
                }
            }
        }
    }
}

/// A part select that runs as its declaration does is read by all three in
/// each direction, with no warning: the refusal above is of the order of
/// the bounds alone.
#[test]
fn a_part_select_in_the_direction_of_the_declaration_is_read_in_each_position() {
    // (where the select stands, the body of the module)
    const LEGAL: [(&str, &str); 5] = [
        (
            "as the value of a continuous assignment",
            "assign z[1:0] = a[2:1];",
        ),
        (
            "as the target of a continuous assignment",
            "assign z[2:1] = a[1:0];",
        ),
        (
            "as the target of a blocking assignment",
            "always @* y[2:1] = a[1:0];",
        ),
        (
            "as the target of an assignment, of one bit",
            "always @* y[2:2] = a[1];",
        ),
        (
            "as the value of a continuous assignment, of a vector declared ascending",
            "wire [0:3] v = a;\n  assign z[1:0] = v[1:2];",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "ordered-select-positions");
    let mut index = 0;
    for (where_, body) in LEGAL {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let source = program(body);
            let at = format!("a part select {where_}, read as {language:?}");
            let (found, _) =
                errors(&source, language).unwrap_or_else(|error| panic!("{at}: {error}"));
            assert!(found.is_empty(), "{at}: iapyx: {found:?}");
            let path = work.path().join(format!("case{index}.sv"));
            index += 1;
            fs::write(&path, &source).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("case{index}.vvp")),
                );
                assert!(
                    accepted,
                    "{at}: {simulator} {version} refuses it: {printed}"
                );
                if *simulator == "verilator" {
                    assert!(
                        !printed.contains("SELRANGE"),
                        "{at}: {simulator} {version} warns of the range: {printed}"
                    );
                }
            }
        }
    }
}
