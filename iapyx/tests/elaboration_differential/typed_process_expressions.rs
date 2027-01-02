//! An expression of a process that a rule of the language reads as a value
//! is typed as the value of an assignment is (#1475): a `real` operand of a
//! concatenation (IEEE 1800-2017 §11.4.12) and the empty braces `{}`, which
//! only an unpacked array takes (§10.10), are refused at the operand in a
//! condition, a count, a delay, an event control, an argument, a return, a
//! default, a connection and a terminal alike, where each was read with no
//! diagnostic.

use super::*;

const REAL: &str = "an operand of a concatenation shall be integral, and this is a real";
const EMPTY_BRACES: &str = "`{}` is an empty unpacked array concatenation, which only an \
                             assignment to an unpacked array takes: a vector or a string \
                             concatenation has at least one operand";
const EMPTY_FIXED_ARRAY: &str =
    "the unpacked array concatenation gives 0 elements, and `int $ [0:1]` has 2 elements";
const ARRAY_TO_INT: &str = "`g()` is a value of type `int $ [0:1]`, and the target has type `int`";

/// A module around `item`: an `int`, an 8-bit vector, two 1-bit nets, a
/// `real`, and a child `leaf` with a 4-bit input.
fn module(item: &str) -> String {
    format!(
        "module leaf(input logic [3:0] a);\nendmodule\n\
         module top;\n  int x;\n  logic [7:0] v;\n  wire w, a;\n  logic c, d;\n  \
         real r;\n  {item}\nendmodule\n"
    )
}

/// A module around `item` with a child `leaf` whose port `a` is an unpacked
/// array of two `int`.
fn array_module(item: &str) -> String {
    format!(
        "module leaf(input int a[2]);\nendmodule\n\
         module top;\n  int x;\n  {item}\nendmodule\n"
    )
}

/// A module around `item` with a child `source` whose 4-bit port `y` is an
/// output.
fn output_module(item: &str) -> String {
    format!(
        "module source(output logic [3:0] y);\n  initial y = 0;\nendmodule\n\
         module top;\n  wire [1:0] p, q;\n  real r;\n  {item}\nendmodule\n"
    )
}

/// Where iapyx reports an error of `source`: the code, the byte it starts
/// at and the byte it ends at, in source order.
fn reported(source: &str) -> Vec<(Code, usize, usize)> {
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let mut found: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let loc = diagnostic.loc.expect("a location");
            (diagnostic.code, loc.start as usize, loc.end as usize)
        })
        .collect();
    found.sort_by_key(|&(_, start, _)| start);
    found
}

/// The messages iapyx reports of `source`, in source order.
fn messages(source: &str) -> Vec<String> {
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let mut found: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| (diagnostic.loc, diagnostic.message.clone()))
        .collect();
    found.sort_by_key(|(loc, _)| *loc);
    found.into_iter().map(|(_, message)| message).collect()
}

/// Where the last `operand` of `item` stands in `source`, as the one error
/// of it: the operand of the braces, past a name of the item that spells
/// the same.
fn at(source: &str, item: &str, operand: &str, code: Code) -> (Code, usize, usize) {
    let start = source.find(item).expect("the item") + item.rfind(operand).expect("the operand");
    (code, start, start + operand.len())
}

/// What each reference does with a program written to `tag`: its version,
/// whether it reads it, and whether it stopped with a fault of the tool
/// instead, which is no verdict on the program.
fn read_by_both(work: &Scratch, tag: &str, source: &str) -> Vec<(String, bool, bool)> {
    let path = work.path().join(tag);
    fs::write(&path, source).expect("the source");
    let references = references();
    references
        .iter()
        .map(|(simulator, _, version)| {
            let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
            let fault = !accepted && stderr.contains("internal fault");
            (version.clone(), accepted, fault)
        })
        .collect()
}

/// Whether a reference reads a program as `reads` says, a fault apart.
fn reads_as((version, accepted, fault): (String, bool, bool), reads: bool, what: &str) {
    assert!(fault || accepted == reads, "{version}: {what}");
}

/// The positions that read an expression as a value, with the code iapyx
/// reports under and whether Icarus Verilog 13.0 and Verilator 5.054 read
/// each invalid concatenation in it. The indexed target declares its vector
/// of its own, as `v` is declared for it here.
const POSITIONS: &[(&str, &str, Code, [bool; 4])] = &[
    // (name, item, code, [Icarus reads the `real` operand, Verilator reads
    //  it, Icarus reads the empty braces, Verilator reads them])
    ("if", "initial if (E) x = 1;", Code::Assignment, [false; 4]),
    (
        "while",
        "initial while (E) x = 1;",
        Code::Assignment,
        [false; 4],
    ),
    (
        "for",
        "initial for (x = 0; E; x++) x = 1;",
        Code::Assignment,
        [false; 4],
    ),
    (
        "wait",
        "initial wait (E) x = 1;",
        Code::Assignment,
        [false; 4],
    ),
    (
        "assert",
        "initial assert (E) x = 1;",
        Code::Assignment,
        [false; 4],
    ),
    (
        "repeat",
        "initial repeat (E) x = 1;",
        Code::Assignment,
        [false; 4],
    ),
    (
        "case selector",
        "initial case (E) 1: x = 1; endcase",
        Code::Assignment,
        [false; 4],
    ),
    (
        "case item",
        "initial case (x) E: x = 1; endcase",
        Code::Assignment,
        [false; 4],
    ),
    ("delay", "initial #(E) x = 1;", Code::Assignment, [false; 4]),
    (
        "event control",
        "initial @(E) x = 1;",
        Code::EventControl,
        [false, true, false, false],
    ),
    (
        "net delay",
        "assign #(E) w = 1;",
        Code::Assignment,
        [false; 4],
    ),
    (
        "operator assignment",
        "initial x += E;",
        Code::Assignment,
        [false; 4],
    ),
    ("target index", "initial v[E] = 1;", Code::Range, [false; 4]),
    (
        "display",
        "initial $display(E);",
        Code::Assignment,
        [false; 4],
    ),
    (
        "format argument",
        "initial $display(\"%p\", E);",
        Code::Assignment,
        [false; 4],
    ),
    (
        "task argument",
        "task automatic t(input int a); endtask initial t(E);",
        Code::Assignment,
        [true, false, true, false],
    ),
    (
        "void function argument",
        "function automatic void f(input int a); endfunction initial f(E);",
        Code::Assignment,
        [true, false, true, false],
    ),
    (
        "return",
        "function automatic int g(); return E; endfunction initial x = g();",
        Code::Assignment,
        [false; 4],
    ),
    (
        "default",
        "function automatic int h(input int a = E); return a; endfunction initial x = h();",
        Code::Assignment,
        [false, false, false, true],
    ),
    (
        "gate input",
        "and g(w, E, a);",
        Code::Assignment,
        [false; 4],
    ),
    (
        "named input",
        "leaf u(.a(E));",
        Code::Assignment,
        [false; 4],
    ),
    (
        "positional input",
        "leaf u(E);",
        Code::Assignment,
        [false; 4],
    ),
];

const SUBSTITUTIONS: [(&str, &str, &str); 2] =
    [("{1.5, 2'b10}", "1.5", REAL), ("{}", "{}", EMPTY_BRACES)];

/// The assignment control: the value of a blocking assignment reports each
/// invalid concatenation once, at its operand.
#[test]
fn the_assignment_control_refuses_each_invalid_concatenation_at_its_operand() {
    for (value, operand, message) in SUBSTITUTIONS {
        let item = format!("initial x = {value};");
        let source = module(&item);
        assert_eq!(
            reported(&source),
            [at(&source, &item, operand, Code::Assignment)],
            "{item}"
        );
        assert_eq!(messages(&source), [message.to_owned()], "{item}");
    }
}

/// A `real` name beside an integral operand is refused at the name, as a
/// `real` literal is, and both references refuse it.
#[test]
fn a_real_name_in_a_condition_is_refused_at_the_name() {
    let work = Scratch::new("iapyx-elab", "real-name-in-a-condition");
    let item = "initial if ({r, 1'b0}) x = 1;";
    let source = module(item);
    assert_eq!(
        reported(&source),
        [at(&source, item, "r", Code::Assignment)]
    );
    assert_eq!(messages(&source), [REAL.to_owned()]);
    for result in read_by_both(&work, "real-name.sv", &source) {
        reads_as(result, false, item);
    }
}

/// Each position reads its expression as a value, and refuses an invalid
/// concatenation in it once, at the operand, with the control's message
/// (IEEE 1800-2017 §11.4.12, §10.10). Icarus Verilog 13.0 reads a task
/// argument and a void function argument whatever the operand, and Verilator
/// 5.054 reads a `real` operand in an event control and the empty braces as
/// a default; the records under `docs/elaboration-coverage/disagreements/`
/// hold the rows. Verilator 5.054 stops with a fault of the tool on the
/// empty braces in an index of a destination, which is no verdict.
#[test]
fn every_position_that_reads_a_value_refuses_an_invalid_concatenation_at_the_operand() {
    let work = Scratch::new("iapyx-elab", "typed-process-expressions");
    let mut tag = 0;
    for (name, item, code, verdicts) in POSITIONS {
        for ((value, operand, message), reads) in SUBSTITUTIONS.into_iter().zip(verdicts.chunks(2))
        {
            let item = item.replace("E", value);
            let source = module(&item);
            assert_eq!(
                reported(&source),
                [at(&source, &item, operand, *code)],
                "{name}: {item}"
            );
            assert_eq!(messages(&source), [message.to_owned()], "{name}: {item}");
            tag += 1;
            let path = format!("position{tag}.sv");
            for (result, reads) in read_by_both(&work, &path, &source).into_iter().zip(reads) {
                reads_as(result, *reads, &format!("{name}: {item}"));
            }
        }
    }
}

/// A destination takes no empty braces (IEEE 1800-2017 Annex A.8.5): a
/// procedural and a continuous target and a nested one report them once, at
/// the braces. Both references refuse the standalone targets; Icarus Verilog
/// 13.0 reads the nested one.
#[test]
fn empty_braces_are_no_destination() {
    let work = Scratch::new("iapyx-elab", "empty-destinations");
    for (index, (item, icarus, verilator)) in [
        ("initial {} = 1;", false, false),
        ("wire y; assign {} = y;", false, false),
        ("logic b; initial {b, {}} = 2'b11;", true, false),
    ]
    .into_iter()
    .enumerate()
    {
        let source = module(item);
        assert_eq!(
            reported(&source),
            [at(&source, item, "{}", Code::Assignment)],
            "{item}"
        );
        assert_eq!(messages(&source), [EMPTY_BRACES.to_owned()], "{item}");
        for (result, reads) in read_by_both(&work, &format!("target{index}.sv"), &source)
            .into_iter()
            .zip([icarus, verilator])
        {
            reads_as(result, reads, item);
        }
    }
}

/// An output connection whose concatenation holds a `real` literal reports
/// the operand once and no port error, as an output of writable names
/// reports the `real` name; both references refuse each. The empty braces
/// are no destination here either: Icarus Verilog 13.0 stops with a fault of
/// the tool on them, which is no verdict.
#[test]
fn an_output_connection_reports_a_real_operand_once_and_takes_no_empty_braces() {
    let work = Scratch::new("iapyx-elab", "output-destinations");
    for (index, (item, operand, message)) in [
        ("source u(.y({}));", "{}", EMPTY_BRACES),
        ("source u(.y({1.5, 2'b10}));", "1.5", REAL),
        ("source u(.y({r, q}));", "r", REAL),
    ]
    .into_iter()
    .enumerate()
    {
        let source = output_module(item);
        assert_eq!(
            reported(&source),
            [at(&source, item, operand, Code::Assignment)],
            "{item}"
        );
        assert_eq!(messages(&source), [message.to_owned()], "{item}");
        let reads = false;
        for result in read_by_both(&work, &format!("output{index}.sv"), &source) {
            reads_as(result, reads, item);
        }
    }
}

/// An unpacked array target takes the braces as an unpacked array
/// concatenation (IEEE 1800-2017 §10.8, §10.10): two `int` elements are
/// read, as an argument and as a connection, with no error of a packed
/// concatenation, and the empty braces give no elements, a count error and
/// not a packed one. Verilator 5.054 reads the two elements and refuses the
/// empty braces; Icarus Verilog 13.0 lacks support for each. A function that
/// returns an unpacked array takes the braces as that concatenation, and
/// gives no elements of a fixed array; Icarus Verilog stops with a fault of
/// the tool on them, which is not asked.
#[test]
fn an_unpacked_array_target_takes_the_braces_as_an_unpacked_concatenation() {
    let work = Scratch::new("iapyx-elab", "array-targets");
    let two = "{32'd1, 32'd2}";
    for (index, (item, empty)) in [
        (
            format!("task automatic t(input int a[2]); endtask initial t({two});"),
            false,
        ),
        (format!("leaf u(.a({two}));"), false),
        (format!("leaf u({two});"), false),
        (
            "task automatic t(input int a[2]); endtask initial t({});".to_owned(),
            true,
        ),
        ("leaf u(.a({}));".to_owned(), true),
        ("leaf u({});".to_owned(), true),
    ]
    .into_iter()
    .enumerate()
    {
        let source = array_module(&item);
        if empty {
            assert_eq!(
                reported(&source),
                [at(&source, &item, "{}", Code::Assignment)],
                "{item}"
            );
            assert_eq!(messages(&source), [EMPTY_FIXED_ARRAY.to_owned()], "{item}");
        } else {
            assert!(reported(&source).is_empty(), "{item}");
        }
        for (version, accepted, fault) in read_by_both(&work, &format!("array{index}.sv"), &source)
        {
            let reads = version.starts_with("Verilator") && !empty;
            assert!(fault || accepted == reads, "{version}: {item}");
        }
    }
    let returns = module(
        "typedef int pair_t[2];\n\
         function automatic pair_t g(); return {}; endfunction initial x = g();",
    );
    assert_eq!(
        messages(&returns),
        [EMPTY_FIXED_ARRAY.to_owned(), ARRAY_TO_INT.to_owned()],
        "{returns}"
    );
    let declared = module(
        "typedef int pair_t[2];\n\
         function automatic pair_t g(); return {}; endfunction",
    );
    assert!(reported(&declared).is_empty(), "{declared}");
    let path = work.path().join("array-return.sv");
    fs::write(&path, &returns).expect("the source");
    let references = references();
    for (simulator, _, version) in &references {
        if *simulator == "verilator" {
            let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
            assert!(!accepted, "{version}: {stderr}");
        }
    }
}

/// Valid packed expressions and destinations are diagnostic-free in the
/// same positions, and both references read them.
#[test]
fn valid_braces_in_the_same_positions_are_diagnostic_free() {
    let work = Scratch::new("iapyx-elab", "valid-typed-expressions");
    let items = [
        "initial @({c, d}) x = 1;",
        "initial {c, d} = 2'b11;",
        "initial if ({1'b1, 2'b10}) x = 1;",
        "initial while ({1'b1, 2'b10}) x = 1;",
        "initial for (x = 0; {1'b1, 2'b10}; x++) x = 1;",
        "initial wait ({1'b1, 2'b10}) x = 1;",
        "initial assert ({1'b1, 2'b10}) x = 1;",
        "initial repeat ({1'b1, 2'b10}) x = 1;",
        "initial case ({1'b1, 2'b10}) 1: x = 1; endcase",
        "initial case (x) {1'b1, 2'b10}: x = 1; endcase",
        "initial #({1'b1, 2'b10}) x = 1;",
        "initial @({1'b1, 2'b10}) x = 1;",
        "assign #({1'b1, 2'b10}) w = 1;",
        "initial x += {1'b1, 2'b10};",
        "initial v[{1'b1, 2'b10}] = 1;",
        "initial $display({1'b1, 2'b10});",
        "initial $display(\"%p\", {1'b1, 2'b10});",
        "task automatic t(input int a); endtask initial t({1'b1, 2'b10});",
        "function automatic void f(input int a); endfunction initial f({1'b1, 2'b10});",
        "function automatic int g(); return {1'b1, 2'b10}; endfunction initial x = g();",
        "function automatic int h(input int a = {1'b1, 2'b10}); return a; endfunction initial x = h();",
        "and g(w, {1'b1, 2'b10}, a);",
        "leaf u(.a({1'b1, 2'b10}));",
        "leaf u({1'b1, 2'b10});",
        "initial x = {2'b10, {0{1'b1}}};",
        "initial $display({\"ab\", 8'h41});",
        "source u(.y({p, q}));",
        "source u(.y());",
    ];
    for (index, item) in items.into_iter().enumerate() {
        let source = if item.starts_with("source") {
            output_module(item)
        } else {
            module(item)
        };
        assert!(reported(&source).is_empty(), "{item}");
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{item}: {}", found.render());
        assert!(found.design.is_complete(), "{item}");
        for result in read_by_both(&work, &format!("valid{index}.sv"), &source) {
            reads_as(result, true, item);
        }
    }
}
