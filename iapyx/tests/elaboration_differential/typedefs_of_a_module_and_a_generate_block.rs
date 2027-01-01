//! A typedef of the body of a module or of a generate block (IEEE 1800-2017
//! §6.18) names its type from its declaration on, once in each instance and
//! once in each generate block, and is a name of its scope that is no
//! parameter of the module.

use super::*;

/// `program` prints `expected` in elaboration and in both references.
pub(super) fn all_three_print(name: &str, program: &str, expected: &[&str]) {
    assert_eq!(
        ours(program, Language::SystemVerilog).unwrap(),
        expected,
        "{name}"
    );
    let work = Scratch::new("iapyx-elab", name);
    let path = work.path().join("top.sv");
    fs::write(&path, program).unwrap();
    for (simulator, _, version) in references() {
        let output = match simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{version}: {name}: {error}"));
        assert_eq!(lines(&output), expected, "{version}: {name}: {output}");
    }
}

/// A program elaboration refuses: its text, what is written where the error
/// stands, the error, and a phrase of what Icarus Verilog and Verilator each
/// refuse it with.
pub(super) type Refused<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str);

/// Elaboration reports the one error of each program where it stands, and
/// both references refuse the program.
pub(super) fn all_three_refuse(name: &str, cases: &[Refused]) {
    let work = Scratch::new("iapyx-elab", name);
    let path = work.path().join("top.sv");
    let references = references();
    for (program, at, message, icarus, verilator) in cases {
        assert_eq!(
            errors_without_notes(program, Language::SystemVerilog).unwrap(),
            [(place(program, at), (*message).to_owned())],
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
            let reason = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            assert!(
                !accepted && stderr.contains(reason),
                "{version}: {program}: {stderr}"
            );
        }
    }
}

/// A typedef is the type of a parameter, a variable, a net, a port declared
/// in the body, the result and an argument of a function, the target of a
/// cast and the operand of `$bits`. A range that names a parameter follows
/// the override of each instance, and a typedef of a typedef is the type the
/// first names.
#[test]
fn a_typedef_of_a_module_is_the_type_of_what_the_module_declares_with_it() {
    let program = r#"module params #(parameter int W = 4) ();
  typedef logic [W-1:0] word_t;
  typedef logic signed [7:0] sbyte_t;
  typedef int count_t;
  typedef word_t alias_t;
  localparam word_t L = -1;
  localparam sbyte_t S = 200;
  localparam count_t C = 3.7;
  localparam alias_t A = 5;
  initial $display("%m L=%0d S=%0d C=%0d A=%0d bL=%0d bS=%0d bC=%0d",
                   L, S, C, A, $bits(L), $bits(S), $bits(C));
  if (L == 15) begin : fifteen initial $display("%m"); end
endmodule
module ports (a, y);
  typedef logic [3:0] T;
  input T a; output T y;
  T x;
  localparam T P = -1;
  localparam int B = $bits(T);
  localparam int D = $bits(T[2:0]);
  localparam int C = T'(35);
  function automatic T f(T v); return v + 1; endfunction
  localparam int F = f(14);
  assign y = T'(a);
  initial $display("%m P=%0d B=%0d C=%0d F=%0d bx=%0d ba=%0d by=%0d",
                   P, B, C, F, $bits(x), $bits(a), $bits(y));
  initial $display("%m D=%0d bd=%0d", D, $bits(T[2:0]));
endmodule
module casts (input logic [7:0] d, output logic [3:0] q);
  typedef logic [3:0] nib_t;
  typedef logic signed [3:0] snib_t;
  nib_t lo;
  snib_t s;
  wire nib_t w = d[3:0];
  localparam int C = snib_t'(12);
  localparam int D = $bits(nib_t) + $bits(snib_t);
  function automatic snib_t neg(nib_t v); return -v; endfunction
  localparam int F = neg(3);
  assign q = nib_t'(d);
  always_comb lo = nib_t'(d >> 4);
  initial begin
    s = snib_t'(d);
    $display("%m C=%0d D=%0d F=%0d blo=%0d bs=%0d bw=%0d", C, D, F, $bits(lo), $bits(s), $bits(w));
  end
endmodule
module top;
  logic [3:0] a, y, q;
  logic [7:0] d;
  params p4 ();
  params #(8) p8 ();
  ports u (a, y);
  casts c (d, q);
endmodule
"#;
    all_three_print(
        "typedefs-of-a-module",
        program,
        &[
            "top.c C=-4 D=8 F=-3 blo=4 bs=4 bw=4",
            "top.p4 L=15 S=-56 C=4 A=5 bL=4 bS=8 bC=32",
            "top.p4.fifteen",
            "top.p8 L=255 S=-56 C=4 A=5 bL=8 bS=8 bC=32",
            "top.u D=12 bd=12",
            "top.u P=15 B=4 C=3 F=15 bx=4 ba=4 by=4",
        ],
    );
}

/// A typedef of a generate block is a type of the block: each iteration of a
/// loop reads its own, with the value of the genvar, and it hides a typedef
/// of the same name the module declares, which the module keeps.
#[test]
fn a_typedef_of_a_generate_block_is_a_type_of_each_block() {
    let program = r#"module leaf #(parameter int N = 2) ();
  typedef logic [3:0] t;
  for (genvar i = 0; i < N; i++) begin : g
    typedef logic [i:0] t;
    typedef t alias_t;
    localparam t P = -1;
    alias_t x;
    initial $display("%m P=%0d bx=%0d bt=%0d", P, $bits(x), $bits(t));
  end
  if (N > 2) begin : wide
    typedef logic signed [N*2-1:0] s_t;
    localparam s_t Q = -3;
    initial $display("%m Q=%0d b=%0d", Q, $bits(s_t));
  end
  t y;
  initial $display("%m by=%0d", $bits(y));
endmodule
module top; leaf a (); leaf #(3) b (); endmodule
"#;
    all_three_print(
        "typedefs-of-a-generate-block",
        program,
        &[
            "top.a by=4",
            "top.a.g[0] P=1 bx=1 bt=1",
            "top.a.g[1] P=3 bx=2 bt=2",
            "top.b by=4",
            "top.b.g[0] P=1 bx=1 bt=1",
            "top.b.g[1] P=3 bx=2 bt=2",
            "top.b.g[2] P=7 bx=3 bt=3",
            "top.b.wide Q=-3 b=6",
        ],
    );
}

/// A typedef of a type parameter is the type each instance gives the
/// parameter, a type parameter takes a typedef as its value, in its
/// declaration and in the override of an instance, and a typedef names a
/// real, a string and an integer atom type as it names a vector.
#[test]
fn a_typedef_and_a_type_parameter_name_each_other() {
    let program = r#"module leaf #(parameter type T = logic [2:0], parameter int W = 2) ();
  typedef T own_t;
  typedef own_t again_t;
  localparam type U = again_t;
  typedef real r_t;
  typedef string s_t;
  typedef logic [W*4-1:0] m_t;
  typedef integer i_t;
  typedef byte unsigned ub_t;
  localparam U A = -1;
  localparam r_t R = 3;
  localparam s_t S = "ab";
  localparam m_t M = -1;
  localparam i_t I = 2.5;
  localparam ub_t B = -1;
  m_t mem [0:1];
  own_t v;
  initial $display("%m A=%0d bA=%0d R=%0d M=%0d bM=%0d I=%0d B=%0d bmem=%0d bv=%0d",
                   A, $bits(A), $rtoi(R * 2), M, $bits(M), I, B, $bits(mem), $bits(v));
  if ($bits(again_t) == 8) begin : eight initial $display("%m"); end
endmodule
module top;
  typedef logic signed [7:0] sb_t;
  leaf a ();
  leaf #(.T(sb_t), .W(3)) b ();
endmodule
"#;
    all_three_print(
        "typedefs-and-type-parameters",
        program,
        &[
            "top.a A=7 bA=3 R=6 M=255 bM=8 I=3 B=255 bmem=16 bv=3",
            "top.b A=-1 bA=8 R=6 M=4095 bM=12 I=3 B=255 bmem=24 bv=8",
            "top.b.eight",
        ],
    );
}

/// A typedef is no parameter of its module: an override of an instance and
/// a defparam that name it name no parameter (IEEE 1800-2017 §23.10).
#[test]
fn a_typedef_is_no_parameter_an_instance_or_a_defparam_overrides() {
    let leaf = "module leaf; typedef logic [3:0] t; localparam t P = 1; endmodule\n";
    let message = "no parameter named `t` in `leaf`";
    let cases = [
        format!("{leaf}module top; leaf #(.t(int)) u (); endmodule\n"),
        format!("{leaf}module top; leaf u (); defparam u.t = 3; endmodule\n"),
    ];
    all_three_refuse(
        "a-typedef-is-no-parameter",
        &[
            (
                &cases[0],
                ".t(int)",
                message,
                "parameter `t` not found",
                "TYPEDEF",
            ),
            (
                &cases[1],
                "u.t",
                message,
                "parameter `t` not found",
                "TYPEDEF",
            ),
        ],
    );
}

/// A typedef names its type from its declaration on (IEEE 1800-2017 §6.18):
/// a declaration, a cast, a type parameter, an override and another typedef
/// written before it name no type yet. Icarus Verilog reads the name as no
/// type either, each time in the words of what it takes the name for.
#[test]
fn a_typedef_is_declared_before_the_type_is_named() {
    let message = "the type `t` is used before the typedef that declares it";
    let before = "before declaration";
    all_three_refuse(
        "a-typedef-before-its-use",
        &[
            (
                "module top; localparam t P = 1; typedef logic [3:0] t; endmodule\n",
                "t P",
                message,
                "syntax error",
                before,
            ),
            (
                "module top; t x; typedef logic [3:0] t; endmodule\n",
                "t x",
                message,
                "syntax error",
                before,
            ),
            (
                "module top; int x; initial x = t'(3); typedef logic [3:0] t; endmodule\n",
                "t'(3)",
                message,
                "Unable to bind parameter `t'",
                before,
            ),
            (
                "module top; localparam int C = t'(3); typedef logic [3:0] t; endmodule\n",
                "t'(3)",
                message,
                "Unable to bind parameter `t'",
                before,
            ),
            (
                "module top; function automatic int f(); t x; return 1; endfunction \
                 typedef logic [3:0] t; localparam int P = f(); endmodule\n",
                "t x",
                message,
                "syntax error",
                before,
            ),
            (
                "module top; function automatic int f(); localparam t C = 255; return C; \
                 endfunction typedef logic [3:0] t; endmodule\n",
                "t C",
                message,
                "syntax error",
                before,
            ),
            (
                "module top; logic [3:0] a, y; assign y = t'(a); typedef logic [3:0] t; endmodule\n",
                "t'(a)",
                message,
                "Unable to bind parameter `t'",
                before,
            ),
            (
                "module leaf (input t a); typedef logic [3:0] t; endmodule\n\
                 module top; logic [3:0] a; leaf u (a); endmodule\n",
                "t a",
                message,
                "syntax error",
                before,
            ),
            (
                "module top; typedef u t; typedef logic [3:0] u; t x; endmodule\n",
                "u t",
                "the type `u` is used before the typedef that declares it",
                "syntax error",
                before,
            ),
            (
                "module top; localparam type U = t; typedef logic [3:0] t; endmodule\n",
                "t; typedef",
                message,
                "is not a type",
                before,
            ),
            (
                "module top; for (genvar i = 0; i < 2; i++) begin : g t x; end \
                 typedef logic [3:0] t; endmodule\n",
                "t x",
                message,
                "syntax error",
                before,
            ),
            (
                "module leaf #(parameter type T = int) (); endmodule\n\
                 module top; leaf #(.T(t)) u (); typedef logic [3:0] t; endmodule\n",
                "t)) u",
                message,
                "is not a type",
                before,
            ),
        ],
    );
}

/// A typedef shares the names of its scope with the variables, the
/// parameters, the genvars, the instances, the generate blocks, the blocks
/// and the subroutines of it (IEEE 1800-2017 §3.13): the later of two
/// declarations of one name is reported. Icarus Verilog reads a type name
/// where it expects a new name as a syntax error.
#[test]
fn a_typedef_name_is_declared_once_in_its_scope() {
    let twice = "`t` is declared twice in one scope";
    let named = "the name `t` is declared twice in `top`";
    let declared = "has already been declared in this scope";
    all_three_refuse(
        "a-typedef-name-declared-twice",
        &[
            (
                "module top; typedef logic [3:0] t; typedef logic [7:0] t; t x; endmodule\n",
                "t; t x",
                named,
                declared,
                "Duplicate declaration",
            ),
            (
                "module top; typedef logic [3:0] t; localparam t = 1; endmodule\n",
                "t = 1",
                named,
                "syntax error",
                "TYPEDEF",
            ),
            (
                "module top; typedef logic [3:0] t; logic t; endmodule\n",
                "t; endmodule",
                twice,
                "syntax error",
                "TYPEDEF",
            ),
            (
                "module top; logic t; typedef logic [3:0] t; endmodule\n",
                "t; endmodule",
                twice,
                declared,
                "TYPEDEF",
            ),
            (
                "module top; genvar t; typedef logic [3:0] t; endmodule\n",
                "t; endmodule",
                twice,
                declared,
                "TYPEDEF",
            ),
            (
                "module leaf; endmodule\n\
                 module top; typedef logic [3:0] t; leaf t (); endmodule\n",
                "t ()",
                twice,
                "syntax error",
                "TYPEDEF",
            ),
            (
                "module top; typedef logic [3:0] t; if (1) begin : t end endmodule\n",
                "t end",
                twice,
                "syntax error",
                "TYPEDEF",
            ),
            (
                "module top; typedef logic [3:0] t; initial begin : t end endmodule\n",
                "t end",
                twice,
                "syntax error",
                "TYPEDEF",
            ),
            (
                "module top; typedef logic [3:0] t; \
                 function int t(); return 1; endfunction endmodule\n",
                "t()",
                twice,
                "syntax error",
                "TYPEDEF",
            ),
            (
                "module top; function int t(); return 1; endfunction \
                 typedef logic [3:0] t; endmodule\n",
                "t; endmodule",
                twice,
                declared,
                "TYPEDEF",
            ),
            (
                "module top; for (genvar i = 0; i < 2; i++) begin : g \
                 typedef logic [3:0] t; typedef logic [1:0] t; end endmodule\n",
                "t; end",
                "`t` is declared twice in this scope",
                declared,
                "Duplicate declaration",
            ),
            (
                "module top; for (genvar i = 0; i < 2; i++) begin : g \
                 typedef logic [3:0] t; localparam t = 2; end endmodule\n",
                "t = 2",
                "the parameter `t` is declared twice in this scope",
                "syntax error",
                "TYPEDEF",
            ),
        ],
    );
}

/// In both forms of a generate loop, the index is an implicit localparam
/// of the block (§27.4). Icarus accepts the typedef and uses its width.
/// Verilator rejects both programs.
#[test]
fn a_typedef_and_the_implicit_generate_index_share_one_scope() {
    let work = Scratch::new("iapyx-elab", "typedef-and-generate-index");
    let path = work.path().join("top.sv");
    let references = references();
    for header in ["for (genvar i", "genvar i; for (i"] {
        let program = format!(
            "module top; {header} = 0; i < 1; ++i) begin : g\n\
             typedef logic [3:0] i; localparam int B = $bits(i);\n\
             initial $display(\"%m B=%0d\", B); end endmodule\n"
        );
        assert_eq!(
            errors_without_notes(&program, Language::SystemVerilog).unwrap(),
            [(
                place(&program, "i; localparam"),
                "`i` is declared twice in this scope".to_owned()
            )],
            "{program}"
        );
        fs::write(&path, &program).unwrap();
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let output = run_iverilog(&path, work.path(), 0).unwrap();
                assert_eq!(lines(&output), ["top.g[0] B=4"], "{version}: {program}");
            } else {
                let (accepted, stderr) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, Language::SystemVerilog),
                    &path,
                    &work.path().join("top.vvp"),
                );
                assert!(
                    !accepted && stderr.contains("Reference to 'i' before declaration"),
                    "{version}: {program}: {stderr}"
                );
            }
        }
    }
}

/// The name of a typedef is the name of a type, which an expression reads
/// as no value, beside an operand of `$bits` that reads it as the type.
#[test]
fn a_typedef_name_is_no_value_of_an_expression() {
    let message = "`t` names a type and cannot be used as a value";
    let icarus = "Type names are not valid expressions here";
    let verilator = "non-data type";
    all_three_refuse(
        "a-typedef-name-as-a-value",
        &[
            (
                "module top; typedef logic [3:0] t; int x; initial x = t; endmodule\n",
                "t; endmodule",
                message,
                icarus,
                verilator,
            ),
            (
                "module top; typedef logic [3:0] t; int x; initial x = $bits(t) + t; endmodule\n",
                "t; endmodule",
                message,
                icarus,
                verilator,
            ),
            (
                "module leaf #(parameter P = 0) (); endmodule\n\
                 module top; typedef int t; leaf #(.P(t)) u(); endmodule\n",
                "t)) u",
                message,
                icarus,
                "Can't convert defparam value to constant",
            ),
        ],
    );
}

/// The references disagree on a typedef named before its declaration as the
/// operand of `$bits`: Icarus Verilog reads the type, in a process and in
/// the value of a parameter, and Verilator refuses the name, citing IEEE
/// 1800-2023 §6.18, as it refuses it in a declaration. Elaboration refuses
/// it: the operand names a type, and the type is declared before it is
/// named.
#[test]
fn a_typedef_named_by_a_data_query_before_its_declaration_is_refused_as_verilator_refuses_it() {
    let message = "the type `t` is used before the typedef that declares it";
    let work = Scratch::new("iapyx-elab", "a-typedef-after-a-data-query");
    let path = work.path().join("top.sv");
    let references = references();
    for program in [
        "module top; int x; initial x = $bits(t); typedef logic [3:0] t; endmodule\n",
        "module top; localparam int B = $bits(t); typedef logic [3:0] t; endmodule\n",
        "module top; logic [$bits(t)-1:0] x; typedef logic [3:0] t; endmodule\n",
    ] {
        assert_eq!(
            errors_without_notes(program, Language::SystemVerilog).unwrap(),
            [(place(program, "t)"), message.to_owned())],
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
                assert!(accepted, "{version}: {program}: {stderr}");
            } else {
                assert!(
                    !accepted && stderr.contains("before declaration"),
                    "{version}: {program}: {stderr}"
                );
            }
        }
    }
}

/// In a generate block Icarus reads the outer type up to the inner
/// declaration. Verilator and elaboration diagnose the early reference
/// (IEEE 1800-2017 §6.18), even in the type of the typedef itself.
#[test]
fn a_later_typedef_in_a_generate_block_hides_the_outer_type() {
    let work = Scratch::new("iapyx-elab", "a-later-typedef");
    let path = work.path().join("top.sv");
    let references = references();
    let inner = "typedef logic [7:0] t;";
    let block = "if (1)";
    let cases = [
        (block, "@t x;", "$bits(x)", inner, "4 8"),
        (block, "wire @t w;", "$bits(w)", inner, "4 8"),
        (block, "@t m [0:1];", "$bits(m)", inner, "8 8"),
        (block, "localparam @t P = -1;", "P", inner, "15 8"),
        (block, "localparam int C = @t'(255);", "C", inner, "15 8"),
        (block, "logic [$bits(@t)-1:0] x;", "$bits(x)", inner, "4 8"),
        (block, "typedef @t t;", "$bits(t)", "", "4 4"),
        (
            block,
            "typedef logic [$bits(@t)*2-1:0] t;",
            "$bits(t)",
            "",
            "8 8",
        ),
        (
            "for (genvar i = 0; i < 2; i++)",
            "@t x;",
            "$bits(x)",
            "typedef logic signed [i+8:0] t;",
            "4 10\n4 9",
        ),
    ];
    for (index, (generate, before, query, after, expected)) in cases.iter().enumerate() {
        let marked = format!(
            "module top; typedef logic [3:0] t; {generate} begin : g\n\
             {before} {after} t y; initial $display(\"%0d %0d\", {query}, $bits(y));\n\
             end endmodule\n"
        );
        let program = marked.replace('@', "");
        let at = line_column(&program, marked.find('@').unwrap());
        let early = "the type `t` is used before the typedef that declares it";
        assert_eq!(
            errors_without_notes(&program, Language::SystemVerilog).unwrap(),
            [(at, early.to_owned())],
            "{program}"
        );
        fs::write(&path, &program).unwrap();
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let output = run_iverilog(&path, work.path(), index).unwrap();
                assert_eq!(lines(&output).join("\n"), *expected, "{version}: {program}");
            } else {
                let (accepted, stderr) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, Language::SystemVerilog),
                    &path,
                    &work.path().join("top.vvp"),
                );
                assert!(
                    !accepted && stderr.contains("Reference to 't' before declaration"),
                    "{version}: {program}: {stderr}"
                );
            }
        }
    }
}
