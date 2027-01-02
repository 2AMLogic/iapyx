//! A declaration whose data type is the type operator, `var type(a) v` and
//! `wire type(a[0]) w` (IEEE 1800-2017 §6.23), takes the type of its
//! operand, as a typedef's data type does: once in each instance and in each
//! generate block, for a variable, a net, a port, the result and an
//! argument of a function, with a dimension after the name standing before
//! the unpacked dimensions of the type. Icarus Verilog 13.0 refuses the
//! operator with a syntax error wherever it is written, so Verilator 5.054
//! is the reference.

use super::typedefs_of_a_module_and_a_generate_block::all_three_refuse;
use super::*;

/// Elaboration and Verilator print `expected` for `program`, and Icarus
/// Verilog refuses it with a syntax error.
fn as_verilator_prints(name: &str, program: &str, expected: &[&str]) {
    assert_eq!(
        ours(program, Language::SystemVerilog).unwrap(),
        expected,
        "{name}"
    );
    reference_prints(name, program, expected);
}

fn reference_prints(name: &str, program: &str, expected: &[&str]) {
    let work = Scratch::new("iapyx-elab", name);
    let path = work.path().join("top.sv");
    fs::write(&path, program).unwrap();
    for (simulator, _, version) in references() {
        if simulator == "iverilog" {
            let (accepted, stderr) = reference_stderr(
                simulator,
                &reference_flags(simulator, Language::SystemVerilog),
                &path,
                &work.path().join("top.vvp"),
            );
            assert!(
                !accepted && stderr.contains("syntax error"),
                "{version}: {name}: {stderr}"
            );
            continue;
        }
        let output = run_verilator(&path, work.path(), 0)
            .unwrap_or_else(|error| panic!("{version}: {name}: {error}"));
        assert_eq!(lines(&output), expected, "{version}: {name}: {output}");
    }
}

/// Elaboration reports `message` at `at` for `program`, Verilator reads it
/// and prints `expected`, and Icarus Verilog refuses it with a syntax error.
fn verilator_reads_and_elaboration_refuses(
    name: &str,
    program: &str,
    at: &str,
    message: &str,
    expected: &[&str],
) {
    assert_eq!(
        errors_without_notes(program, Language::SystemVerilog).unwrap(),
        [(place(program, at), message.to_owned())],
        "{program}"
    );
    reference_prints(name, program, expected);
}

/// A variable and a net typed by the type operator hold the type of the
/// operand: a vector with its packed dimensions and its signing, a select
/// of a vector, an unpacked array whole and with a dimension after the
/// name, an integer atom type, a typedef, a parameter and an operator
/// expression, and a name declared below the declaration.
#[test]
fn a_declaration_typed_by_the_type_operator_takes_the_type_of_its_operand() {
    as_verilator_prints(
        "declarations-typed-by-the-type-operator",
        r#"module top;
  logic [3:0] x;
  logic signed [5:0] sg;
  logic [7:0] a [2];
  parameter [9:0] P = 1;
  int i;
  typedef logic [1:0] t2;
  var type(x) v;
  var type(x[1:0]) s2;
  wire type(sg) w;
  var type(a[0]) e;
  var type(a) whole;
  var type(a) more [3];
  var type(P) p;
  var type(i) iv;
  var type(t2) tv;
  var type(sg + sg) sum;
  var type(x + sg) mixed;
  var type(sg[2:0]) part;
  var type(later) lv;
  logic [9:0] later;
  initial $display("%m A v=%0d s2=%0d w=%0d e=%0d whole=%0d", $bits(v), $bits(s2), $bits(w), $bits(e), $bits(whole));
  initial $display("%m B more=%0d p=%0d iv=%0d tv=%0d", $bits(more), $bits(p), $bits(iv), $bits(tv));
  initial $display("%m C sum=%0d mixed=%0d part=%0d lv=%0d", $bits(sum), $bits(mixed), $bits(part), $bits(lv));
  initial $display("%m D size whole=%0d more=%0d more1=%0d more2=%0d", $size(whole), $size(more), $size(more, 1), $size(more, 2));
  initial $display("%m E left w=%0d right w=%0d dims more=%0d", $left(w), $right(w), $dimensions(more));
endmodule
"#,
        &[
            "top A v=4 s2=2 w=6 e=8 whole=16",
            "top B more=48 p=10 iv=32 tv=2",
            "top C sum=6 mixed=6 part=3 lv=10",
            "top D size whole=2 more=3 more1=3 more2=2",
            "top E left w=5 right w=0 dims more=3",
        ],
    );
}

/// The type follows the parameters of each instance and the index of a
/// generate block, and is the type of a port of the header, of the result
/// and of an argument of a function, and of a variable of a block.
#[test]
fn a_type_of_the_type_operator_follows_the_instance_and_the_generate_block() {
    as_verilator_prints(
        "type-operator-in-each-scope",
        r#"module leaf #(parameter int W = 4) (input type(x) y, output type(x) z);
  logic [W-1:0] x;
  var type(x) v;
  function type(x) f(input type(x) a);
    f = a;
  endfunction
  assign z = f(y) ^ v;
  initial $display("%m W=%0d bv=%0d by=%0d bz=%0d bf=%0d", W, $bits(v), $bits(y), $bits(z), $bits(f(x)));
endmodule
module top;
  logic [3:0] a, b;
  logic [7:0] c, d;
  leaf m4(.y(a), .z(b));
  leaf #(.W(8)) m8(.y(c), .z(d));
  logic [3:0] m [2];
  for (genvar i = 0; i < 2; i++) begin : g
    var type(m[i]) v;
    initial $display("%m bv=%0d bi=%0d", $bits(v), $bits(m[i]));
  end
  initial begin : blk
    var type(a) bv;
    $display("%m bbv=%0d", $bits(bv));
  end
endmodule
"#,
        &[
            "top.blk bbv=4",
            "top.g[0] bv=4 bi=4",
            "top.g[1] bv=4 bi=4",
            "top.m4 W=4 bv=4 by=4 bz=4 bf=4",
            "top.m8 W=8 bv=8 by=8 bz=8 bf=8",
        ],
    );
}

/// The type operator in a non-ANSI formal reads a local that hides a
/// module variable. A named event supplies a type and an event array
/// supplies its dimensions.
#[test]
fn the_type_operator_reads_a_local_and_a_named_event() {
    as_verilator_prints(
        "type-operator-local-and-event",
        r#"module top;
  logic [7:0] a;
  function automatic int f;
    logic [3:0] a;
    input type(a) b;
    return $bits(b);
  endfunction
  localparam int P = f(0);
  event e, many [2];
  var type(e) v;
  var type(many) whole;
  localparam bit IS_EVENT = type(v) == type(event);
  initial $display("%m P=%0d f=%0d size=%0d event=%0d", P, f(0), $size(whole), IS_EVENT);
endmodule
"#,
        &["top P=4 f=4 size=2 event=1"],
    );
}

/// A task body is outside the process probes. Compare its formal and the
/// variable typed by the runtime call directly with what Verilator prints.
#[test]
fn the_type_operator_reads_a_task_event_and_a_runtime_function_result() {
    let program = r#"module top;
  int index;
  function automatic byte f(input int n);
    return $random;
  endfunction
  var type(f(index)) result;
  logic [7:0] a;
  event x [2];
  task automatic t;
    event a [2];
    input type(a) c;
    $display("size=%0d bits=%0d", $size(c), $bits(result));
  endtask
  initial t(x);
endmodule
"#;
    let (errors, found) = errors(program, Language::SystemVerilog).unwrap();
    assert!(errors.is_empty(), "{}", found.render());
    let ty = |path| {
        let Some(Found::Object(id)) = found.design.find(path) else {
            panic!("missing {path}");
        };
        found.design.r#type(found.design.object(id).ty)
    };
    let size = ty("top.t.c").unpacked[0].size();
    let bits = ty("top.result").width().unwrap();
    let line = format!("size={size} bits={bits}");
    assert_eq!(line, "size=2 bits=8");
    reference_prints("type-operator-task-event-and-call", program, &[&line]);
}

/// The operator takes no packed dimension, and neither an unknown
/// name nor a call that returns void supplies a declaration's type.
#[test]
fn a_range_after_the_type_operator_and_an_operand_of_no_type_are_refused() {
    all_three_refuse(
        "type-operator-refused",
        &[
            (
                "module top;\n  logic [3:0] x;\n  var type(x) [1:0] pv;\nendmodule\n",
                "[1:0]",
                "the type operator takes no range",
                "syntax error",
                "syntax error",
            ),
            (
                "module top;\n  byte seed;\n  function automatic int f();\n    var type(seed) [1:0] z;\n    return $bits(z);\n  endfunction\n  localparam int P = f();\nendmodule\n",
                "[1:0]",
                "the type operator takes no range",
                "syntax error",
                "syntax error",
            ),
            (
                "module top;\n  byte seed;\n  function automatic int f();\n    for (var type(seed) [1:0] k = 2; k > 0; k--) begin end\n    return 1;\n  endfunction\n  localparam int P = f();\nendmodule\n",
                "[1:0]",
                "the type operator takes no range",
                "syntax error",
                "syntax error",
            ),
            (
                "module top;\n  byte seed;\n  function automatic int f();\n    if (0) for (var type(seed) [1:0] k = 2; k > 0; k--) begin end\n    return 1;\n  endfunction\n  localparam int P = f();\nendmodule\n",
                "[1:0]",
                "the type operator takes no range",
                "syntax error",
                "syntax error",
            ),
            (
                "module top;\n  byte seed;\n  function automatic int f();\n    if (0) begin var type(seed) [1:0] z; z = 1; end\n    return 1;\n  endfunction\n  localparam int P = f();\nendmodule\n",
                "[1:0]",
                "the type operator takes no range",
                "syntax error",
                "syntax error",
            ),
            (
                "module top;\n  logic [3:0] x;\n  var type(nope) v;\nendmodule\n",
                "nope",
                "`nope` is not a name this scope knows",
                "syntax error",
                "Can't find definition of variable: 'nope'",
            ),
            (
                "module top;\n  function void f(); endfunction\n  var type(f()) v;\nendmodule\n",
                "f())",
                "a `void` result cannot supply a declaration's type",
                "syntax error",
                "Cannot call a task/void-function as a function",
            ),
        ],
    );
}

/// A variable declared by the operator without `var` is refused, as §6.23
/// asks for it, where Verilator reads it.
#[test]
fn a_variable_declared_by_the_type_operator_without_var_is_refused_where_verilator_reads_it() {
    verilator_reads_and_elaboration_refuses(
        "type-operator-without-var",
        "module top;\n  logic [3:0] x;\n  type(x) v;\n  initial $display(\"%m v=%0d\", $bits(v));\nendmodule\n",
        "type(x) v",
        "a variable declared with a type reference requires `var`",
        &["top v=4"],
    );
}
