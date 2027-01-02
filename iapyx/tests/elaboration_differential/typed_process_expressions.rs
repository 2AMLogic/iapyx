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

/// What a reference does with a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Reads,
    Refuses,
    /// It stops with a fault of the tool, which is no verdict on the
    /// program.
    Faults,
}

use Verdict::{Faults, Reads, Refuses};

/// What each reference is recorded to do with a program.
#[derive(Clone, Copy, Debug)]
struct Verdicts {
    icarus: Verdict,
    verilator: Verdict,
}

const fn verdicts(icarus: Verdict, verilator: Verdict) -> Verdicts {
    Verdicts { icarus, verilator }
}

const BOTH_READ: Verdicts = verdicts(Reads, Reads);
const BOTH_REFUSE: Verdicts = verdicts(Refuses, Refuses);

/// Writes a program to `tag` and compares what each installed reference
/// does with it to what is recorded of that reference, by its name: either
/// may be missing.
fn assert_verdicts(work: &Scratch, tag: &str, source: &str, recorded: Verdicts, what: &str) {
    let path = work.path().join(tag);
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in references() {
        let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
        let found = if accepted {
            Reads
        } else if stderr.contains("internal fault") || stderr.contains("Segmentation fault") {
            Faults
        } else {
            Refuses
        };
        let expected = match simulator {
            "iverilog" => recorded.icarus,
            "verilator" => recorded.verilator,
            other => panic!("no verdict is recorded of {other}"),
        };
        assert_eq!(found, expected, "{version}: {what}: {stderr}");
    }
}

/// The positions that read an expression as a value, with the code iapyx
/// reports under and what Icarus Verilog 13.0 and Verilator 5.054 do with
/// the `real` operand and with the empty braces in it. The indexed target declares its vector
/// of its own, as `v` is declared for it here.
const POSITIONS: &[(&str, &str, Code, [Verdicts; 2])] = &[
    // (name, item, code, [the `real` operand, the empty braces])
    (
        "if",
        "initial if (E) x = 1;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "while",
        "initial while (E) x = 1;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "for",
        "initial for (x = 0; E; x++) x = 1;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "wait",
        "initial wait (E) x = 1;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "assert",
        "initial assert (E) x = 1;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "repeat",
        "initial repeat (E) x = 1;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "case selector",
        "initial case (E) 1: x = 1; endcase",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "case item",
        "initial case (x) E: x = 1; endcase",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "delay",
        "initial #(E) x = 1;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "event control",
        "initial @(E) x = 1;",
        Code::EventControl,
        [verdicts(Refuses, Reads), BOTH_REFUSE],
    ),
    (
        "net delay",
        "assign #(E) w = 1;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "operator assignment",
        "initial x += E;",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "target index",
        "initial v[E] = 1;",
        Code::Range,
        [BOTH_REFUSE, verdicts(Refuses, Faults)],
    ),
    (
        "display",
        "initial $display(E);",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "format argument",
        "initial $display(\"%p\", E);",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "task argument",
        "task automatic t(input int a); endtask initial t(E);",
        Code::Assignment,
        [verdicts(Reads, Refuses); 2],
    ),
    (
        "void function argument",
        "function automatic void f(input int a); endfunction initial f(E);",
        Code::Assignment,
        [verdicts(Reads, Refuses); 2],
    ),
    (
        "argument of a task with a body",
        "task automatic t(input int a); x = a; endtask initial t(E);",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "argument of a void function with a body",
        "function automatic void f(input int a); x = a; endfunction initial f(E);",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "return",
        "function automatic int g(); return E; endfunction initial x = g();",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "default",
        "function automatic int h(input int a = E); return a; endfunction initial x = h();",
        Code::Assignment,
        [BOTH_REFUSE, verdicts(Refuses, Reads)],
    ),
    (
        "gate input",
        "and g(w, E, a);",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "named input",
        "leaf u(.a(E));",
        Code::Assignment,
        [BOTH_REFUSE; 2],
    ),
    (
        "positional input",
        "leaf u(E);",
        Code::Assignment,
        [BOTH_REFUSE; 2],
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
    assert_verdicts(&work, "real-name.sv", &source, BOTH_REFUSE, item);
}

/// Each position reads its expression as a value, and refuses an invalid
/// concatenation in it once, at the operand, with the control's message
/// (IEEE 1800-2017 §11.4.12, §10.10). Icarus Verilog 13.0 reads an argument
/// of a task and of a void function whose body is empty, and Verilator
/// 5.054 reads a `real` operand in an event control and the empty braces as
/// a default; the records under `docs/elaboration-coverage/disagreements/`
/// hold the rows. Verilator 5.054 stops with a fault of the tool on the
/// empty braces in an index of a destination, which is no verdict.
#[test]
fn every_position_that_reads_a_value_refuses_an_invalid_concatenation_at_the_operand() {
    let work = Scratch::new("iapyx-elab", "typed-process-expressions");
    let mut tag = 0;
    for (name, item, code, recorded) in POSITIONS {
        for ((value, operand, message), recorded) in SUBSTITUTIONS.into_iter().zip(recorded) {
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
            let what = format!("{name}: {item}");
            assert_verdicts(&work, &path, &source, *recorded, &what);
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
    for (index, (item, recorded)) in [
        ("initial {} = 1;", BOTH_REFUSE),
        ("wire y; assign {} = y;", BOTH_REFUSE),
        (
            "logic b; initial {b, {}} = 2'b11;",
            verdicts(Reads, Refuses),
        ),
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
        assert_verdicts(&work, &format!("target{index}.sv"), &source, recorded, item);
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
    for (index, (item, operand, message, recorded)) in [
        (
            "source u(.y({}));",
            "{}",
            EMPTY_BRACES,
            verdicts(Faults, Refuses),
        ),
        ("source u(.y({1.5, 2'b10}));", "1.5", REAL, BOTH_REFUSE),
        ("source u(.y({r, q}));", "r", REAL, BOTH_REFUSE),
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
        assert_verdicts(&work, &format!("output{index}.sv"), &source, recorded, item);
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
/// the tool on them, which is no verdict.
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
        let recorded = if empty {
            BOTH_REFUSE
        } else {
            verdicts(Refuses, Reads)
        };
        assert_verdicts(&work, &format!("array{index}.sv"), &source, recorded, &item);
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
    assert_verdicts(
        &work,
        "array-return.sv",
        &returns,
        verdicts(Faults, Refuses),
        "a return of no elements",
    );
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
        assert_verdicts(&work, &format!("valid{index}.sv"), &source, BOTH_READ, item);
    }
}

/// The dimension of an array query is any expression (IEEE 1800-2017 §20.7,
/// Syntax 20-8): one only a run-time value gives is read wherever the design
/// runs the query, the loop over the dimensions of an array among them, and
/// both references read each. Icarus Verilog 13.0 is compared as it compiles
/// them; its run-time refuses the second argument of `$size`. Where a
/// constant is required, all three refuse it.
#[test]
fn a_run_time_dimension_of_an_array_query_is_read_where_the_design_runs_it() {
    let work = Scratch::new("iapyx-elab", "run-time-dimension");
    let declared = "int q[3][4]; int n = 1; leaf u(.a(4'd1));";
    for (index, item) in [
        "initial for (int i = 1; i <= $dimensions(q); i++) $display(\"%0d\", $size(q, i));",
        "initial if ($size(q, n) == 3) x = 1;",
        "initial begin int i; i = 1; if ($left(q, i) == 0) x = 1; end",
        "leaf y(.a($size(q, n)));",
        "initial $display(\"%0d\", $size(q, u.a));",
        "initial if ($size(q, u.a) == 3) x = 1;",
        "initial x = $size(q, n);",
    ]
    .into_iter()
    .enumerate()
    {
        let source = module(&format!("{declared} {item}"));
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{item}: {}", found.render());
        assert_verdicts(&work, &format!("read{index}.sv"), &source, BOTH_READ, item);
    }
    let item = "localparam int P = $size(q, n);";
    let source = module(&format!("{declared} {item}"));
    assert_eq!(
        reported(&source),
        [at(&source, item, "n", Code::Parameter)],
        "{item}"
    );
    assert_verdicts(&work, "constant.sv", &source, BOTH_REFUSE, item);
}

/// The index of the actual of an `output` or an `inout` argument is a value,
/// as the index of any destination is (IEEE 1800-2017 §13.5.1, §11.4.12):
/// both references refuse a `real` operand in it.
#[test]
fn the_index_of_a_written_actual_refuses_a_real_operand() {
    let work = Scratch::new("iapyx-elab", "index-of-a-written-actual");
    for direction in ["output", "inout"] {
        let call = |index: &str| {
            format!(
                "task automatic t({direction} logic o); o = 1; endtask initial t(v[{{{index}}}]);"
            )
        };
        let item = call("1.5, 2'b10");
        let source = module(&item);
        assert_eq!(
            reported(&source),
            [at(&source, &item, "1.5", Code::Range)],
            "{item}"
        );
        assert_eq!(messages(&source), [REAL.to_owned()], "{item}");
        let tag = format!("{direction}.sv");
        assert_verdicts(&work, &tag, &source, BOTH_REFUSE, &item);
        let item = call("1'b1, 2'b10");
        let source = module(&item);
        assert!(reported(&source).is_empty(), "{item}");
        let tag = format!("{direction}-valid.sv");
        assert_verdicts(&work, &tag, &source, BOTH_READ, &item);
    }
}
