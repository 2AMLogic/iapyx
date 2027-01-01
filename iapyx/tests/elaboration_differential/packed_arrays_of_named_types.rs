//! A range written after the name of a type makes a packed array of the type
//! (IEEE 1800-2017 §7.4.1; Annex A.2.2.1 `type_identifier { packed_dimension
//! }`): the range stands before the dimensions of the type named, in a
//! typedef, a declaration, a parameter and the value of a type parameter.

use super::typedefs_of_a_module_and_a_generate_block::{
    all_three_print, all_three_refuse, Refused,
};
use super::*;

/// A typedef of a named type with a range, a variable, a net, an array and a
/// parameter of one: the range is the first dimension, and a bound of the
/// type named follows the override of each instance.
#[test]
fn a_range_after_a_type_name_makes_a_packed_array_of_the_type() {
    let program = r#"module leaf #(parameter int W = 4) ();
  typedef logic [W-1:0] word_t;
  typedef word_t [1:0] pair_t;
  typedef pair_t [2:0] cube_t;
  word_t [2:0] x;
  pair_t y;
  cube_t z;
  wire word_t [1:0] w;
  var word_t [0:1] v;
  word_t [1:0] mem [0:3];
  localparam word_t [1:0] P = -1;
  localparam pair_t Q = 9'h1a5;
  localparam int B = $bits(pair_t);
  localparam int C = $bits(cube_t);
  initial $display("%m bx=%0d by=%0d bz=%0d bw=%0d bv=%0d bmem=%0d P=%0d bP=%0d Q=%0d bQ=%0d B=%0d C=%0d",
                   $bits(x), $bits(y), $bits(z), $bits(w), $bits(v), $bits(mem),
                   P, $bits(P), Q, $bits(Q), B, C);
  initial $display("%m x1=%0d z2=%0d z21=%0d dims=%0d left=%0d right=%0d lv=%0d",
                   $bits(x[1]), $bits(z[2]), $bits(z[2][1]), $dimensions(z),
                   $left(z), $right(z, 3), $left(v));
endmodule
module top;
  leaf a ();
  leaf #(8) b ();
endmodule
"#;
    all_three_print(
        "packed-arrays-of-named-types",
        program,
        &[
            "top.a bx=12 by=8 bz=24 bw=8 bv=8 bmem=32 P=255 bP=8 Q=165 bQ=8 B=8 C=24",
            "top.a x1=4 z2=8 z21=4 dims=3 left=2 right=0 lv=0",
            "top.b bx=24 by=16 bz=48 bw=16 bv=16 bmem=64 P=65535 bP=16 Q=421 bQ=16 B=16 C=48",
            "top.b x1=8 z2=16 z21=8 dims=3 left=2 right=0 lv=0",
        ],
    );
}

/// A port declared in the body, the result, an argument and a variable of a
/// function, and a variable of a block take a packed array of a named type;
/// a constant call reads each at the width of the array.
#[test]
fn a_packed_array_of_a_named_type_is_the_type_of_a_port_and_of_a_subroutine() {
    let program = r#"module body (a, y);
  typedef logic [3:0] word_t;
  typedef word_t [1:0] pair_t;
  input word_t [1:0] a;
  output word_t [1:0] y;
  function automatic word_t [1:0] swap(word_t [1:0] v);
    return {v[0], v[1]};
  endfunction
  function automatic pair_t twice(input word_t [0:0] v);
    twice = {v, v};
  endfunction
  function automatic int low(int v);
    word_t [1:0] t;
    t = v;
    return $bits(t) + t[0];
  endfunction
  localparam int S = swap(8'ha5);
  localparam int T = twice(4'h9);
  localparam int L = low(3);
  localparam pair_t C = pair_t'(12'hfa5);
  assign y = swap(a);
  initial $display("%m S=%0d T=%0d L=%0d C=%0d ba=%0d by=%0d", S, T, L, C, $bits(a), $bits(y));
  initial begin : blk
    word_t [2:0] b;
    b = 0;
    $display("%m bb=%0d", $bits(b));
  end
endmodule
module top;
  logic [7:0] a, y;
  body b (a, y);
endmodule
"#;
    all_three_print(
        "packed-arrays-of-named-types-in-ports-and-subroutines",
        program,
        &["top.b S=90 T=153 L=11 C=165 ba=8 by=8", "top.b.blk bb=12"],
    );
}

/// A range after the name of a type parameter follows the type each instance
/// gives it, in a port of the header too, and after a type parameter a block
/// declares. A packed array of a named type is the value of a
/// type parameter: in its declaration, and in the override of an instance,
/// by name and by position, where the parser reads a select of a name.
#[test]
fn a_type_parameter_takes_a_range_and_a_packed_array_of_a_named_type() {
    let program = r#"module tp #(parameter type T = logic [3:0], parameter int N = 2) ();
  typedef logic [1:0] two_t;
  T [1:0] x;
  T [N-1:0] y;
  localparam type U = two_t [2:0];
  localparam type V = T [N:1];
  U u;
  V v;
  localparam T [1:0] P = -1;
  initial $display("%m bx=%0d by=%0d bu=%0d bv=%0d P=%0d bU=%0d bV=%0d lv=%0d rv=%0d",
                   $bits(x), $bits(y), $bits(u), $bits(v), P, $bits(U), $bits(V),
                   $left(v), $right(v));
endmodule
module hdr #(parameter type T = logic [3:0], parameter int N = 2)
            (input T [N-1:0] a, output T [1:0] y);
  assign y = a;
  initial begin : blk
    localparam type L = logic [2:0];
    L [1:0] v;
    v = 0;
    $display("%m ba=%0d by=%0d bv=%0d", $bits(a), $bits(y), $bits(v));
  end
endmodule
module top;
  typedef logic [3:0] word_t;
  logic [7:0] a, y;
  logic [15:0] b, z;
  tp t4 ();
  tp #(.T(logic [7:0]), .N(3)) t8 ();
  tp #(.T(bit)) tb ();
  tp #(.T(word_t [1:0])) tw ();
  tp #(word_t [2:0][1:0], 1) tp ();
  hdr h4 (a, y);
  hdr #(.T(logic [7:0])) h8 (b, z);
endmodule
"#;
    all_three_print(
        "packed-arrays-of-type-parameters",
        program,
        &[
            "top.h4.blk ba=8 by=8 bv=6",
            "top.h8.blk ba=16 by=16 bv=6",
            "top.t4 bx=8 by=8 bu=6 bv=8 P=255 bU=6 bV=8 lv=2 rv=1",
            "top.t8 bx=16 by=24 bu=6 bv=24 P=65535 bU=6 bV=24 lv=3 rv=1",
            "top.tb bx=2 by=2 bu=6 bv=2 P=3 bU=6 bV=2 lv=2 rv=1",
            "top.tp bx=48 by=24 bu=6 bv=24 P=281474976710655 bU=6 bV=24 lv=1 rv=1",
            "top.tw bx=16 by=16 bu=6 bv=16 P=65535 bU=6 bV=16 lv=2 rv=1",
        ],
    );
}

/// A bound of the range that names a genvar follows the iteration, and a
/// typedef of a generate block takes a range as one of the module does.
#[test]
fn a_range_after_a_type_name_follows_the_generate_block() {
    let program = r#"module top;
  typedef logic [1:0] two_t;
  for (genvar i = 1; i < 3; i++) begin : g
    typedef two_t [i:0] row_t;
    row_t [0:i] m;
    two_t [i+1:i] s;
    initial $display("%m bm=%0d bs=%0d lm=%0d rm=%0d ls=%0d rs=%0d hm=%0d",
                     $bits(m), $bits(s), $left(m), $right(m), $left(s), $right(s),
                     $high(m, 2));
  end
endmodule
"#;
    all_three_print(
        "packed-arrays-of-named-types-in-generate-blocks",
        program,
        &[
            "top.g[1] bm=8 bs=4 lm=0 rm=1 ls=2 rs=1 hm=1",
            "top.g[2] bm=18 bs=4 lm=0 rm=2 ls=3 rs=2 hm=2",
        ],
    );
}

/// A scalar, a two-state scalar and an unsigned integer atom type named by a
/// typedef take a range, as both references read them, and the unpacked
/// dimensions of a name stand after the packed array.
#[test]
fn a_scalar_and_an_unsigned_atom_type_named_by_a_typedef_take_a_range() {
    let program = r#"module top;
  typedef logic bit_t;
  typedef bit two_state_t;
  typedef int unsigned u_t;
  typedef logic [3:0] nib_t;
  bit_t [3:0] v;
  two_state_t [7:0] b;
  u_t [1:0] w;
  nib_t [1:0] mem [0:3];
  wire nib_t [2:1] n;
  initial $display("%m bv=%0d bb=%0d bw=%0d bw1=%0d bmem=%0d bm0=%0d bn=%0d ln=%0d um=%0d",
                   $bits(v), $bits(b), $bits(w), $bits(w[1]), $bits(mem), $bits(mem[0]),
                   $bits(n), $left(n), $unpacked_dimensions(mem));
endmodule
"#;
    all_three_print(
        "packed-arrays-of-scalars-and-atoms",
        program,
        &["top bv=4 bb=8 bw=64 bw1=32 bmem=32 bm0=8 bn=8 ln=2 um=1"],
    );
}

/// The name before the range is a type declared before it, and the bounds
/// are constant: each is an error where it stands, and both references
/// refuse the program.
#[test]
fn a_range_after_a_type_name_is_refused_where_the_references_refuse_it() {
    let early = "the type `word_t` is used before the typedef that declares it";
    let before = "Reference to 'word_t' before declaration";
    let cases: &[Refused] = &[
        (
            "module top;\n  word_t [1:0] x;\n  typedef logic [3:0] word_t;\nendmodule\n",
            "word_t [1:0] x",
            early,
            "syntax error",
            before,
        ),
        (
            "module top;\n  typedef word_t [1:0] pair_t;\n  typedef logic [3:0] word_t;\nendmodule\n",
            "word_t [1:0] pair_t",
            early,
            "syntax error",
            before,
        ),
        (
            "module top;\n  localparam word_t [1:0] P = 0;\n  typedef logic [3:0] word_t;\nendmodule\n",
            "word_t [1:0] P",
            early,
            "syntax error",
            before,
        ),
        (
            "module top;\n  typedef logic [3:0] word_t;\n  int n;\n  word_t [n:0] x;\nendmodule\n",
            "n:0",
            "`n` is a variable: a constant expression may only read parameters, localparams, \
             specparams, genvars and the members of enums",
            "Dimensions must be constant",
            "isn't const",
        ),
        (
            "module leaf #(parameter type T = logic) ();\n  T x;\nendmodule\nmodule top;\n  \
             localparam int P = 12;\n  leaf #(.T(P[1:0])) u ();\nendmodule\n",
            "P[1:0]",
            "`P[1:0]` is not a type: the type parameter `T` of `leaf` takes a data type",
            "is not a type",
            "isn't a type",
        ),
        (
            "module leaf #(parameter type T = logic) ();\n  T x;\nendmodule\nmodule top;\n  \
             typedef logic [3:0] word_t;\n  leaf #(.T(word_t [1+:2])) u ();\nendmodule\n",
            "[1+:2]",
            "a range is `[msb:lsb]`",
            "syntax error",
            "Data type used where a non-data type is expected",
        ),
    ];
    all_three_refuse("packed-arrays-of-named-types-refused", cases);
}

/// A packed array is made of types that hold bits (IEEE 1800-2017 §7.4.1): a
/// range after the name of a `real` or of a `string` is an error where the
/// type is written, as Icarus Verilog refuses it. Verilator accepts each;
/// `docs/elaboration-coverage/disagreements/178-a-range-after-a-type-that-holds-no-bits.md`
/// records it.
#[test]
fn a_range_after_a_type_that_holds_no_bits_is_refused_as_icarus_refuses_it() {
    let cases = [
        (
            "module top;\n  typedef real r_t;\n  r_t [1:0] x;\nendmodule\n",
            "r_t [1:0] x",
            "`real` has no bits to sign or to repeat in a dimension",
        ),
        (
            // Icarus Verilog reads a typedef where a declaration names it.
            "module top;\n  typedef real r_t;\n  typedef r_t [1:0] rr_t;\n  rr_t x;\nendmodule\n",
            "r_t [1:0] rr_t",
            "`real` has no bits to sign or to repeat in a dimension",
        ),
        (
            "module top;\n  typedef string s_t;\n  s_t [1:0] x;\nendmodule\n",
            "s_t [1:0] x",
            "`string` has no bits to sign or to repeat in a dimension",
        ),
        (
            "module leaf #(parameter type T = logic) ();\n  T x;\nendmodule\nmodule top;\n  \
             typedef real r_t;\n  leaf #(.T(r_t [1:0])) u ();\nendmodule\n",
            "r_t [1:0])",
            "`real` has no bits to sign or to repeat in a dimension",
        ),
    ];
    let work = Scratch::new("iapyx-elab", "packed-arrays-of-types-that-hold-no-bits");
    let path = work.path().join("top.sv");
    let references = references();
    for (program, at, message) in cases {
        assert_eq!(
            errors_without_notes(program, Language::SystemVerilog).unwrap(),
            [(place(program, at), message.to_owned())],
            "{program}"
        );
        fs::write(&path, program).unwrap();
        for (simulator, _, version) in &references {
            let (accepted, stderr) = reference_stderr(
                simulator,
                &reference_flags(simulator, Language::SystemVerilog),
                &path,
                &work.path().join("top.vvp"),
            );
            if *simulator == "iverilog" {
                assert!(
                    !accepted && stderr.contains("is not packed"),
                    "{version}: {program}: {stderr}"
                );
            } else {
                assert!(accepted, "{version}: {program}: {stderr}");
            }
        }
    }
}

/// A packed dimension is a range (IEEE 1800-2017 Annex A.2.5
/// `packed_dimension`): a size in brackets after the name of a type,
/// `word_t [2] x;`, is an error at the brackets, in a declaration and in the
/// value an instance gives a type parameter, as Verilator refuses each.
/// Icarus Verilog reads the size as the range `[0:size-1]`;
/// `docs/elaboration-coverage/disagreements/178-a-size-in-brackets-after-a-type-name.md`
/// records it.
#[test]
fn a_size_in_brackets_after_a_type_name_is_refused_as_verilator_refuses_it() {
    let declared = r#"module top;
  typedef logic [3:0] word_t;
  word_t [2] x;
  initial $display("%m b=%0d l=%0d r=%0d", $bits(x), $left(x), $right(x));
endmodule
"#;
    let overridden = r#"module leaf #(parameter type T = logic) ();
  T x;
  initial $display("%m b=%0d", $bits(x));
endmodule
module top;
  typedef logic [3:0] word_t;
  leaf #(.T(word_t [3])) u ();
endmodule
"#;
    let cases = [
        (
            declared,
            "[2]",
            "top b=8 l=0 r=1",
            "syntax error, unexpected ']'",
        ),
        (
            overridden,
            "[3]",
            "top.u b=12",
            "Data type used where a non-data type is expected",
        ),
    ];
    let work = Scratch::new("iapyx-elab", "a-size-after-a-type-name");
    let path = work.path().join("top.sv");
    for (index, (program, at, icarus, verilator)) in cases.into_iter().enumerate() {
        assert_eq!(
            errors_without_notes(program, Language::SystemVerilog).unwrap(),
            [(place(program, at), "a range is `[msb:lsb]`".to_owned())],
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

/// A range after the name of a signed type makes an unsigned array of signed
/// elements (IEEE 1800-2017 §7.4.1), which both references read. The design
/// holds one signing for a value, so elaboration reports the array as not
/// elaborated yet, where it is written.
#[test]
fn a_packed_array_of_a_signed_named_type_is_read_by_the_references_and_reported() {
    let program = r#"module top;
  typedef logic signed [3:0] snib_t;
  snib_t [1:0] x;
  initial begin
    x = 8'hf8;
    $display("%m x=%0d x1=%0d x0=%0d b=%0d", x, x[1], x[0], $bits(x));
  end
endmodule
"#;
    let found = errors_without_notes(program, Language::SystemVerilog).unwrap();
    assert_eq!(
        found,
        [(
            place(program, "snib_t [1:0] x"),
            "a packed array of a signed type named by an identifier (IEEE 1800 clause 6) is not \
             elaborated yet"
                .to_owned()
        )]
    );
    let work = Scratch::new("iapyx-elab", "packed-arrays-of-signed-named-types");
    let path = work.path().join("top.sv");
    fs::write(&path, program).unwrap();
    for (simulator, _, version) in references() {
        let output = match simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!(
            lines(&output),
            ["top x=248 x1=-1 x0=-8 b=8"],
            "{version}: {output}"
        );
    }
}
