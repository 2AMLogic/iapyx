//! A dimension written after the name of a typedef makes the type an unpacked
//! array (IEEE 1800-2017 §6.18, §7.4.2): the dimensions of the typedef are
//! those of each declaration that names it, a dimension the declaration
//! writes stands before them (§7.4.5), and a parameter of the type is an
//! array parameter.

use super::typedefs_of_a_module_and_a_generate_block::{
    all_three_print, all_three_refuse, Refused,
};
use super::*;

/// What Icarus Verilog does with a program that elaboration and Verilator
/// read alike.
enum Icarus<'a> {
    /// It prints other lines.
    Prints(&'a [&'a str]),
    /// It refuses the program with this phrase.
    Refuses(&'a str),
}

/// Elaboration and Verilator print `expected` for `program`, and Icarus
/// Verilog does what `icarus` says.
fn as_verilator_prints(name: &str, program: &str, expected: &[&str], icarus: Icarus) {
    assert_eq!(
        ours(program, Language::SystemVerilog).unwrap(),
        expected,
        "{name}"
    );
    let work = Scratch::new("iapyx-elab", name);
    let path = work.path().join("top.sv");
    fs::write(&path, program).unwrap();
    for (simulator, _, version) in references() {
        if simulator != "iverilog" {
            let output = run_verilator(&path, work.path(), 0)
                .unwrap_or_else(|error| panic!("{version}: {name}: {error}"));
            assert_eq!(lines(&output), expected, "{version}: {name}: {output}");
            continue;
        }
        match &icarus {
            Icarus::Prints(printed) => {
                let output = run_iverilog(&path, work.path(), 0)
                    .unwrap_or_else(|error| panic!("{version}: {name}: {error}"));
                assert_eq!(lines(&output), *printed, "{version}: {name}: {output}");
            }
            Icarus::Refuses(reason) => {
                let (accepted, stderr) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, Language::SystemVerilog),
                    &path,
                    &work.path().join("top.vvp"),
                );
                assert!(
                    !accepted && stderr.contains(reason),
                    "{version}: {name}: {stderr}"
                );
            }
        }
    }
}

/// A variable and a net of an unpacked array typedef hold its dimensions
/// after the packed dimensions of the type it writes. A bound that names a
/// parameter follows the override of each instance, one that calls a
/// constant function or a system function is read, a typedef of the typedef
/// names the same type, and a typedef of a generate block follows the
/// genvar.
#[test]
fn an_unpacked_array_typedef_is_the_type_of_what_a_scope_declares_with_it() {
    let program = r#"module leaf #(parameter int W = 4, parameter int D = 2) ();
  function automatic int twice(int v);
    return 2 * v;
  endfunction
  typedef logic [W-1:0] mem_t [0:D-1];
  typedef mem_t same_t;
  typedef logic [1:0] two_t;
  typedef two_t called_t [twice(D)];
  typedef two_t grid_t [$clog2(W):0][$bits(two_t)];
  typedef int pair_t [2];
  mem_t m;
  same_t s;
  wire mem_t w;
  called_t c;
  grid_t g;
  pair_t p;
  initial $display("%m bm=%0d bs=%0d bw=%0d bc=%0d bg=%0d bp=%0d bT=%0d",
                   $bits(m), $bits(s), $bits(w), $bits(c), $bits(g), $bits(p), $bits(mem_t));
  initial $display("%m dm=%0d um=%0d lm=%0d rm=%0d sm=%0d sc=%0d sg=%0d sg2=%0d ug=%0d lp=%0d rp=%0d",
                   $dimensions(m), $unpacked_dimensions(m), $left(m), $right(m), $size(m),
                   $size(c), $size(g), $size(g, 2), $unpacked_dimensions(g), $left(p), $right(p));
  for (genvar i = 1; i < 3; i++) begin : gen
    typedef logic [i:0] v_t [i:0];
    v_t v;
    initial $display("%m bv=%0d sv=%0d", $bits(v), $size(v));
  end
endmodule
module top;
  leaf u ();
  leaf #(8, 3) v ();
endmodule
"#;
    all_three_print(
        "typedefs-of-unpacked-array-types",
        program,
        &[
            "top.u bm=8 bs=8 bw=8 bc=8 bg=12 bp=64 bT=8",
            "top.u dm=2 um=1 lm=0 rm=1 sm=2 sc=4 sg=3 sg2=2 ug=2 lp=0 rp=1",
            "top.u.gen[1] bv=4 sv=2",
            "top.u.gen[2] bv=9 sv=3",
            "top.v bm=24 bs=24 bw=24 bc=12 bg=16 bp=64 bT=24",
            "top.v dm=2 um=1 lm=0 rm=2 sm=3 sc=6 sg=4 sg2=2 ug=2 lp=0 rp=1",
            "top.v.gen[1] bv=4 sv=2",
            "top.v.gen[2] bv=9 sv=3",
        ],
    );
}

/// A port declared in the body and a variable of a block take an unpacked
/// array typedef, and the port binds an array of its dimensions.
#[test]
fn an_unpacked_array_typedef_is_the_type_of_a_port_and_of_a_block_variable() {
    let program = r#"module body (a, y);
  typedef logic [3:0] mem_t [0:1];
  input mem_t a;
  output mem_t y;
  assign y = a;
  initial $display("%m ba=%0d by=%0d la=%0d ra=%0d", $bits(a), $bits(y), $left(a), $right(a));
  initial begin : blk
    mem_t b;
    b[0] = 0;
    $display("%m bb=%0d sb=%0d", $bits(b), $size(b));
  end
endmodule
module top;
  logic [3:0] a [0:1];
  logic [3:0] y [0:1];
  body b (a, y);
endmodule
"#;
    all_three_print(
        "typedefs-of-unpacked-array-types-in-ports",
        program,
        &["top.b ba=8 by=8 la=0 ra=1", "top.b.blk bb=8 sb=2"],
    );
}

/// A dimension a declaration or another typedef writes stands before the
/// dimensions of the unpacked array type it names (IEEE 1800-2017 §7.4.5):
/// `mem_t ba [7:4];` is an array of four `mem_t`, and so with the type an
/// instance gives a type parameter. Verilator reads each so. Icarus Verilog
/// puts the dimensions of the type named first, and refuses a port whose
/// actual has the dimensions in the order of the standard;
/// `docs/elaboration-coverage/disagreements/178-a-dimension-written-with-an-unpacked-array-typedef.md`
/// records it.
#[test]
fn a_dimension_written_with_an_unpacked_array_typedef_stands_first_as_verilator_reads_it() {
    let declared = r#"module leaf #(parameter type T = logic [3:0], parameter int N = 2) ();
  typedef T row_t [N];
  localparam type U = row_t;
  T xs [1:0];
  U u;
  row_t r [0:2];
  initial $display("%m bxs=%0d bu=%0d br=%0d uxs=%0d uu=%0d ur=%0d lxs=%0d rxs=%0d lu=%0d ru=%0d lr=%0d rr=%0d",
                   $bits(xs), $bits(u), $bits(r), $unpacked_dimensions(xs), $unpacked_dimensions(u),
                   $unpacked_dimensions(r), $left(xs), $right(xs), $left(u), $right(u), $left(r), $right(r));
endmodule
module top;
  typedef logic [3:0] mem_t [0:1];
  typedef mem_t two_t [2:0];
  two_t t;
  mem_t ba [7:4];
  leaf t4 ();
  leaf #(.T(mem_t)) tm ();
  leaf #(two_t, 1) tt ();
  initial $display("%m bt=%0d lt=%0d rt=%0d lt2=%0d rt2=%0d bba=%0d lba=%0d rba=%0d lba2=%0d rba2=%0d",
                   $bits(t), $left(t), $right(t), $left(t, 2), $right(t, 2),
                   $bits(ba), $left(ba), $right(ba), $left(ba, 2), $right(ba, 2));
endmodule
"#;
    as_verilator_prints(
        "a-dimension-with-an-unpacked-array-typedef",
        declared,
        &[
            "top bt=24 lt=2 rt=0 lt2=0 rt2=1 bba=32 lba=7 rba=4 lba2=0 rba2=1",
            "top.t4 bxs=8 bu=8 br=24 uxs=1 uu=1 ur=2 lxs=1 rxs=0 lu=0 ru=1 lr=0 rr=2",
            "top.tm bxs=16 bu=16 br=48 uxs=2 uu=2 ur=3 lxs=1 rxs=0 lu=0 ru=1 lr=0 rr=2",
            "top.tt bxs=48 bu=24 br=72 uxs=3 uu=3 ur=4 lxs=1 rxs=0 lu=0 ru=0 lr=0 rr=2",
        ],
        Icarus::Prints(&[
            "top bt=24 lt=0 rt=1 lt2=2 rt2=0 bba=32 lba=0 rba=1 lba2=7 rba2=4",
            "top.t4 bxs=8 bu=8 br=24 uxs=1 uu=1 ur=2 lxs=1 rxs=0 lu=0 ru=1 lr=0 rr=1",
            "top.tm bxs=16 bu=16 br=48 uxs=2 uu=2 ur=3 lxs=0 rxs=1 lu=0 ru=1 lr=0 rr=1",
            "top.tt bxs=48 bu=24 br=72 uxs=3 uu=3 ur=4 lxs=0 rxs=1 lu=0 ru=1 lr=0 rr=1",
        ]),
    );
    let port = r#"module body (a);
  typedef logic [3:0] mem_t [0:1];
  input mem_t a [7:4];
  initial $display("%m ba=%0d la=%0d ra=%0d la2=%0d ra2=%0d",
                   $bits(a), $left(a), $right(a), $left(a, 2), $right(a, 2));
endmodule
module top;
  logic [3:0] a [7:4][0:1];
  body b (a);
endmodule
"#;
    as_verilator_prints(
        "a-dimension-of-a-port-with-an-unpacked-array-typedef",
        port,
        &["top.b ba=32 la=7 ra=4 la2=0 ra2=1"],
        Icarus::Refuses("Unpacked dimensions are not compatible in array assignment"),
    );
}

/// Verilator preserves both dimensions when the type operator names an
/// array type or a variable of that type. Icarus rejects the type operator.
#[test]
fn the_type_operator_preserves_an_unpacked_array_in_a_typedef() {
    let program = r#"module top;
  typedef logic [3:0] row_t [2];
  logic [3:0] a [2];
  typedef row_t direct_t [3];
  typedef type(row_t) by_name_t [3];
  typedef type(a) by_object_t [3];
  direct_t d;
  by_name_t n;
  by_object_t v;
  initial $display("%m direct=%0d,%0d,%0d name=%0d,%0d,%0d object=%0d,%0d,%0d",
                   $bits(d), $size(d), $size(d, 2),
                   $bits(n), $size(n), $size(n, 2),
                   $bits(v), $size(v), $size(v, 2));
endmodule
"#;
    as_verilator_prints(
        "type-operator-in-an-unpacked-array-typedef",
        program,
        &["top direct=24,3,2 name=24,3,2 object=24,3,2"],
        Icarus::Refuses("syntax error"),
    );
}

/// A parameter of an unpacked array typedef is an array parameter of its
/// dimensions (IEEE 1800-2017 §6.20.2): it takes an assignment pattern, a
/// dimension after its name stands before those of the type, and an instance
/// and a defparam override it. The argument, the result and a variable of a
/// constant function take the type too. Verilator reads each so; Icarus
/// Verilog reads no unpacked array parameter and no subroutine port with
/// unpacked dimensions.
#[test]
fn an_unpacked_array_typedef_is_the_type_of_a_parameter_and_of_a_subroutine() {
    let parameters = r#"module leaf #(parameter int W = 4, parameter int D = 2) ();
  typedef logic [W-1:0] mem_t [0:D-1];
  typedef int pair_t [2];
  localparam mem_t P = '{default: 3};
  localparam pair_t Q = '{7, 9};
  localparam pair_t R [1:0] = '{'{1, 2}, '{3, 4}};
  localparam int B = $bits(P) + $size(Q);
  initial $display("%m P=%0d %0d Q=%0d %0d R=%0d %0d %0d %0d B=%0d bP0=%0d lR=%0d lR2=%0d",
                   P[0], P[D-1], Q[0], Q[1], R[1][0], R[1][1], R[0][0], R[0][1], B,
                   $bits(P[0]), $left(R), $left(R, 2));
endmodule
module holder ();
  typedef int pair_t [2];
  parameter pair_t S = '{default: 5};
  initial $display("%m S=%0d %0d", S[0], S[1]);
endmodule
module top;
  leaf u ();
  leaf #(8, 3) v ();
  holder h0 ();
  holder #(.S('{1, 2})) h1 ();
  holder h2 ();
  defparam h2.S = '{3, 4};
endmodule
"#;
    as_verilator_prints(
        "parameters-of-an-unpacked-array-typedef",
        parameters,
        &[
            "top.h0 S=5 5",
            "top.h1 S=1 2",
            "top.h2 S=3 4",
            "top.u P=3 3 Q=7 9 R=1 2 3 4 B=10 bP0=4 lR=1 lR2=0",
            "top.v P=3 3 Q=7 9 R=1 2 3 4 B=26 bP0=8 lR=1 lR2=0",
        ],
        Icarus::Refuses("unpacked array parameters are not supported yet"),
    );
    let subroutines = r#"module top;
  typedef logic [3:0] mem_t [0:1];
  function automatic int sum(mem_t v);
    return v[0] + v[1];
  endfunction
  function automatic mem_t swap(mem_t v);
    swap[0] = v[1];
    swap[1] = v[0];
  endfunction
  function automatic int low(int v);
    mem_t t;
    t[0] = v;
    t[1] = v + 1;
    return $bits(t) + t[1];
  endfunction
  localparam mem_t M = '{4'd3, 4'd9};
  localparam int L = low(3);
  localparam int S = sum(M);
  localparam mem_t N = swap(M);
  initial $display("%m L=%0d S=%0d N=%0d %0d bN=%0d", L, S, N[0], N[1], $bits(N));
endmodule
"#;
    as_verilator_prints(
        "subroutines-of-an-unpacked-array-typedef",
        subroutines,
        &["top L=12 S=12 N=9 3 bN=8"],
        Icarus::Refuses("Subroutine ports with unpacked dimensions are not yet supported"),
    );
}

/// A range after the name of an unpacked array type makes no packed array
/// (IEEE 1800-2017 §7.4.1), in a declaration, a typedef, a parameter and the
/// value an instance gives a type parameter; a size after the name of a
/// typedef is a positive constant (§7.4.2) that does not read the type being
/// defined; and the typedef is declared before the type is named (§6.18).
/// Verilator also rejects a whole array with narrower destination elements
/// (§7.6). Icarus Verilog stops at the array parameter supplying the value.
#[test]
fn an_unpacked_array_typedef_is_refused_where_the_references_refuse_it() {
    let no_bits = "`logic [3:0] $ [0:1]` has no bits to sign or to repeat in a dimension";
    let size = "the size of an array shall be a positive constant";
    let cases: [Refused; 10] = [
        (
            "module top;\n  typedef logic [3:0] mem_t [0:1];\n  mem_t [1:0] x;\nendmodule\n",
            "mem_t [1:0] x",
            no_bits,
            "is not packed",
            "in packed array",
        ),
        (
            "module top;\n  typedef logic [3:0] mem_t [0:1];\n  typedef mem_t [1:0] bad_t;\n  \
             bad_t b;\nendmodule\n",
            "mem_t [1:0] bad_t",
            no_bits,
            "is not packed",
            "in packed array",
        ),
        (
            "module top;\n  typedef int pair_t [2];\n  localparam pair_t [1:0] P = 0;\nendmodule\n",
            "pair_t [1:0]",
            "`int $ [0:1]` has no bits to sign or to repeat in a dimension",
            "is not packed",
            "in packed array",
        ),
        (
            "module leaf #(parameter type T = int) ();\n  T x;\nendmodule\nmodule top;\n  \
             typedef logic [3:0] mem_t [0:1];\n  leaf #(.T(mem_t [1:0])) u ();\nendmodule\n",
            "mem_t [1:0]",
            no_bits,
            "is not packed",
            "in packed array",
        ),
        (
            "module top;\n  typedef logic [3:0] zero_t [0];\n  zero_t z;\nendmodule\n",
            "[0]",
            size,
            "Dimension size must be greater than zero",
            "must be positive integer",
        ),
        (
            "module top;\n  typedef logic [3:0] neg_t [-1];\n  neg_t z;\nendmodule\n",
            "[-1]",
            size,
            "Dimension size must be greater than zero",
            "must be positive integer",
        ),
        (
            "module top;\n  int v;\n  typedef logic [3:0] var_t [v];\n  var_t z;\nendmodule\n",
            "v];",
            "`v` is a variable: a constant expression may only read parameters, localparams, \
             specparams, genvars and the members of enums",
            "is not allowed in a constant expression",
            "isn't const",
        ),
        (
            "module top;\n  mem_t m;\n  typedef logic [3:0] mem_t [0:1];\nendmodule\n",
            "mem_t m",
            "the type `mem_t` is used before the typedef that declares it",
            "syntax error",
            "before declaration",
        ),
        (
            "module top;\n  typedef logic [3:0] self_t [$bits(self_t)];\n  self_t x;\nendmodule\n",
            "self_t)]",
            "`self_t` is used in its own definition",
            "Dimension size must be greater than zero",
            "Typedef has self-reference",
        ),
        (
            "module top;\n  typedef logic [7:0] wide_t [2];\n  typedef logic [3:0] narrow_t [2];\n  \
             localparam wide_t P = '{8'h4f, 8'h3a};\n  localparam narrow_t Q = P;\n  \
             initial $display(\"%m Q=%0d %0d\", Q[0], Q[1]);\nendmodule\n",
            "P;",
            "an array of type `logic [7:0] $ [0:1]` cannot be assigned to an array parameter of type `logic [3:0] $ [0:1]`",
            "Unable to evaluate parameter P value",
            "logic[7:0]$[0:1]",
        ),
    ];
    all_three_refuse("typedefs-of-unpacked-array-types-refused", &cases);
}

/// A bound of a dimension of a typedef that is no known integer, a real or
/// an unknown, is an error at the bound (IEEE 1800-2017 §7.4.2), as the
/// bound of a dimension of a declaration is. Verilator refuses each, the
/// unknown with an internal fault of the tool. Icarus Verilog reads the real
/// rounded and the unknown as zero;
/// `docs/elaboration-coverage/disagreements/178-a-bound-of-an-unpacked-array-typedef-that-is-no-known-integer.md`
/// records it.
#[test]
fn a_bound_of_an_unpacked_array_typedef_that_is_no_known_integer_is_refused_as_verilator_refuses_it(
) {
    let real = r#"module top;
  typedef logic [3:0] real_t [0:1.5];
  real_t z;
  initial $display("%m s=%0d l=%0d r=%0d", $size(z), $left(z), $right(z));
endmodule
"#;
    let unknown = r#"module top;
  typedef logic [3:0] x_t [1'bx:0];
  x_t z;
  initial $display("%m s=%0d l=%0d r=%0d", $size(z), $left(z), $right(z));
endmodule
"#;
    let cases = [
        (
            real,
            "1.5",
            "`real` is not an integer",
            "top s=3 l=0 r=2",
            "Value too wide for 32-bits expected in this context 1.5",
        ),
        (
            unknown,
            "[1'bx:0]",
            "the bounds of a range shall be constant",
            "top s=1 l=0 r=0",
            "toUQuad with 4-state 1'bx",
        ),
    ];
    let work = Scratch::new("iapyx-elab", "a-bound-of-an-unpacked-array-typedef");
    let path = work.path().join("top.sv");
    for (index, (program, at, message, icarus, verilator)) in cases.into_iter().enumerate() {
        assert_eq!(
            errors_without_notes(program, Language::SystemVerilog).unwrap(),
            [(place(program, at), message.to_owned())],
            "{program}"
        );
        fs::write(&path, program).unwrap();
        for (simulator, _, version) in references() {
            if simulator == "iverilog" {
                let output = run_iverilog(&path, work.path(), index)
                    .unwrap_or_else(|error| panic!("{version}: {program}: {error}"));
                assert_eq!(lines(&output), [icarus], "{version}: {program}");
            } else {
                let (accepted, stderr) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, Language::SystemVerilog),
                    &path,
                    &work.path().join("top.vvp"),
                );
                assert!(
                    !accepted && stderr.contains(verilator),
                    "{version}: {program}: {stderr}"
                );
            }
        }
    }
}
