//! The parameters, the typedefs and the constant functions of a package
//! (IEEE 1800-2017 clause 26), read by `pkg::name` and through an import
//! where a constant expression, a declaration or a process reads them.

use super::typedefs_of_a_module_and_a_generate_block::{
    all_three_print, all_three_refuse, Refused,
};
use super::*;

/// A parameter of a package gives a parameter, an override, a range bound, a
/// generate condition, a loop bound and a value of a process its value, by
/// its qualified name and by an import of the header, of the body, of a
/// generate block and of the compilation unit. A parameter of a package can
/// read one of a package before it.
#[test]
fn a_parameter_of_a_package_is_read_by_its_name_and_by_an_import() {
    let program = r#"package base;
  localparam int STEP = 3;
endpackage
package cfg;
  import base::*;
  parameter W = 5;
  localparam int D = W * 2 + STEP;
  localparam logic [7:4] R = 4'b1010;
  localparam real X = 1.5;
  localparam signed [3:0] NEG = -2;
endpackage
package unit_wide;
  localparam int U = 77;
endpackage
import unit_wide::*;
module leaf #(parameter int P = cfg::W) ();
  import cfg::D;
  initial $display("%m P=%0d D=%0d U=%0d", P, D, U);
endmodule
module head import cfg::*; #(parameter N = W + 1) (input logic [W-1:0] a);
  localparam int B = $bits(a);
  initial $display("%m N=%0d B=%0d neg=%0d", N, B, NEG);
endmodule
module top;
  wire [cfg::D-1:0] bus;
  localparam int X4 = cfg::X * 4;
  logic [cfg::W-1:0] a;
  head h (a);
  leaf l ();
  leaf #(.P(cfg::D + base::STEP)) m ();
  if (cfg::W == 5) begin : five
    import base::STEP;
    localparam int T = STEP * 2;
    initial $display("%m T=%0d", T);
  end
  for (genvar i = 0; i < base::STEP - 1; i++) begin : g
    leaf #(cfg::W + i) u ();
  end
  initial $display("%m bus=%0d x4=%0d r=%0d r7=%0d r6=%0d part=%0d neg=%0d",
                   $bits(bus), X4, cfg::R, cfg::R[7], cfg::R[6], cfg::R[5:4],
                   cfg::NEG);
endmodule
"#;
    all_three_print(
        "parameters-of-packages",
        program,
        &[
            "top bus=13 x4=6 r=10 r7=1 r6=0 part=2 neg=-2",
            "top.five T=6",
            "top.g[0].u P=5 D=13 U=77",
            "top.g[1].u P=6 D=13 U=77",
            "top.h N=6 B=5 neg=-2",
            "top.l P=5 D=13 U=77",
            "top.m P=16 D=13 U=77",
        ],
    );
}

/// A typedef of a package is the type of a parameter, a port, a variable, a
/// net, an argument and a result of a function, and the value of a type
/// parameter; a range after its name makes a packed array of it.
#[test]
fn a_typedef_of_a_package_is_a_type_by_its_name_and_by_an_import() {
    let program = r#"package types;
  parameter W = 6;
  typedef logic [W-1:0] word_t;
  typedef logic signed [7:0] sbyte_t;
  typedef word_t pair_t [1:0];
endpackage
module leaf #(parameter type T = types::word_t) ();
  T x;
  localparam types::sbyte_t S = 200;
  initial $display("%m bx=%0d S=%0d", $bits(x), S);
endmodule
module body import types::*; (input word_t a, output types::word_t y);
  word_t v;
  types::word_t [2:0] cube;
  pair_t mem;
  function automatic word_t low(types::sbyte_t n);
    return n;
  endfunction
  localparam int L = low(-1);
  assign y = a;
  initial begin
    v = word_t'(8'hff);
    $display("%m ba=%0d by=%0d bv=%0d bc=%0d bm=%0d L=%0d bt=%0d", $bits(a), $bits(y),
             $bits(v), $bits(cube), $bits(mem), L, $bits(types::word_t));
  end
endmodule
module top;
  logic [5:0] a, y;
  body b (a, y);
  leaf d ();
  leaf #(.T(types::sbyte_t)) s ();
endmodule
"#;
    all_three_print(
        "typedefs-of-packages",
        program,
        &[
            "top.b ba=6 by=6 bv=6 bc=18 bm=12 L=63 bt=6",
            "top.d bx=6 S=-56",
            "top.s bx=8 S=-56",
        ],
    );
}

/// A constant function of a package reads the names of its package, and not
/// those of the module that calls it; it can call a function of its own
/// package and of one before it.
#[test]
fn a_constant_function_of_a_package_reads_the_names_of_its_package() {
    let program = r#"package math;
  localparam int BIAS = 1;
  function automatic int fact(int n);
    return n <= 1 ? BIAS : n * fact(n - 1);
  endfunction
endpackage
package more;
  import math::*;
  localparam int BIAS2 = 10;
  function automatic int both(int n);
    return fact(n) + math::fact(2) + BIAS2;
  endfunction
  localparam int OWN = both(3);
endpackage
module top;
  import more::*;
  localparam int BIAS = 500;
  localparam int BIAS2 = 900;
  localparam int A = both(4);
  localparam int B = math::fact(5);
  function automatic int local_one(int n);
    return more::both(n) + BIAS;
  endfunction
  localparam int C = local_one(1);
  wire [math::fact(3)-1:0] w;
  initial $display("%m A=%0d B=%0d C=%0d OWN=%0d w=%0d", A, B, C, OWN, $bits(w));
endmodule
"#;
    all_three_print(
        "functions-of-packages",
        program,
        &["top A=36 B=120 C=513 OWN=18 w=6"],
    );
}

/// A declaration of the scope hides a wildcard import, and an import of an inner scope hides a declaration around it (§26.3). A
/// name reached through two packages that export one declaration is no
/// conflict (§26.6).
#[test]
fn an_import_is_searched_after_the_scope_and_before_what_is_around_it() {
    let program = r#"package one;
  localparam int X = 1;
  localparam int Y = 10;
  localparam int Z = 100;
endpackage
package two;
  localparam int X = 2;
  localparam int Y = 20;
endpackage
package again;
  import one::*;
  export one::Z;
endpackage
module top;
  import one::*;
  import again::*;
  localparam int Y = 30;
  localparam int A = X + Y + Z;
  if (1) begin : g
    import two::*;
    localparam int B = X + Y;
    initial $display("%m B=%0d Y=%0d", B, Y);
  end
  initial begin : blk
    localparam int X = 7;
    $display("%m X=%0d one=%0d", X, one::X);
  end
  initial $display("%m A=%0d X=%0d Z=%0d", A, X, Z);
endmodule
"#;
    all_three_print(
        "the-order-of-imports",
        program,
        &[
            "top A=131 X=1 Z=100",
            "top.blk X=7 one=1",
            "top.g B=22 Y=20",
        ],
    );
}

/// A name no package declares, a package no one declares, and an assignment
/// to a parameter of a package are errors where they stand.
#[test]
fn what_a_package_does_not_supply_is_refused_where_it_is_named() {
    let cases: &[Refused] = &[
        (
            "package a; localparam int X = 1; endpackage\nmodule top; import a::nope; endmodule\n",
            "a::nope",
            "the package `a` declares no `nope` a name can refer to (IEEE 1800 §26.3)",
            "'nope' is not exported by 'a'",
            "nope",
        ),
        (
            "package a; localparam int X = 1; endpackage\nmodule top; localparam int P = a::nope; endmodule\n",
            "a::nope",
            "the package `a` declares no `nope` a name can refer to (IEEE 1800 §26.3)",
            "a::nope",
            "nope",
        ),
        (
            "module top; import a::*; endmodule\n",
            "a::*",
            "the design declares no package `a`",
            "syntax error",
            "'a'",
        ),
        (
            "package a; localparam int X = 1; endpackage\nmodule top; import a::*; initial X = 2; endmodule\n",
            "X = 2",
            "`X` is a parameter of a package and cannot be written",
            "X",
            "X",
        ),
    ];
    all_three_refuse("names-packages-do-not-supply", cases);
}

/// What the references disagree on: a package used above its declaration, a
/// name two wildcard imports supply, an explicit import beside a wildcard one, a name an import and the scope both
/// declare, and a name of a package the package only imports, which Verilator
/// reads and Icarus Verilog refuses, and an exported name read as
/// `pkg::name`, which Icarus Verilog refuses too. Elaboration follows
/// IEEE 1800-2017 §26.3 and §26.6.
#[test]
fn what_the_references_disagree_on_in_a_package_follows_the_standard() {
    const A: &str = "package a; localparam int X = 1; endpackage\n";
    const B: &str = "package b; localparam int X = 2; endpackage\n";
    const SHOW: &str = "initial $display(\"%m P=%0d\", P); endmodule\n";
    // Each program, what elaboration makes of it, what Icarus Verilog prints
    // or a phrase of its error, and what Verilator prints.
    let late = format!("module top; localparam int P = a::X; {SHOW}{A}");
    let ambiguous =
        format!("{A}{B}module top; import a::*; import b::*; localparam int P = X; {SHOW}");
    let explicit =
        format!("{A}{B}module top; import a::*; import b::X; localparam int P = X; {SHOW}");
    let declared = format!("{A}module top; import a::X; localparam int X = 5, P = X; {SHOW}");
    let used =
        format!("{A}module top; import a::*; localparam int P = X; localparam int X = 5; {SHOW}");
    let twice = format!("{A}{B}module top; import a::X; import b::X; localparam int P = X; {SHOW}");
    let unexported = format!(
        "{A}package b; import a::*; localparam int Y = X; endpackage\n\
         module top; localparam int P = b::X; {SHOW}"
    );
    let exported = format!(
        "{A}package b; import a::*; export a::X; endpackage\n\
         module top; localparam int P = b::X; {SHOW}"
    );
    type Row<'a> = (
        &'a str,
        Result<&'a str, (&'a str, &'a str)>,
        Result<&'a str, &'a str>,
        &'a str,
    );
    let rows: &[Row] = &[
        (
            &late,
            Err((
                "a::X",
                "the package `a` is declared after this use (IEEE 1800 §26.3)",
            )),
            Err("syntax error"),
            "top P=1",
        ),
        (
            &ambiguous,
            Err((
                "X; initial",
                "`X` is ambiguous: wildcard imports of the packages `a` and `b` supply it \
                 (IEEE 1800 §26.3)",
            )),
            Err("Ambiguous use of 'X'"),
            "top P=1",
        ),
        (&explicit, Ok("top P=2"), Ok("top P=2"), "top P=1"),
        (
            &declared,
            Err((
                "a::X",
                "`a::X` is imported into a scope that declares the name as well (IEEE 1800 §26.3)",
            )),
            Err("'X' has already been imported into this scope"),
            "top P=5",
        ),
        (
            &used,
            Err((
                "X = 5",
                "`X` is declared after a use of it imported the name from the package `a` \
                 (IEEE 1800 §26.3)",
            )),
            Err("'X' has already been imported into this scope"),
            "top P=5",
        ),
        (
            &twice,
            Err((
                "b::X",
                "`b::X` is imported into a scope that imports the name from another package as \
                 well (IEEE 1800 §26.3)",
            )),
            Err("'X' has already been imported into this scope"),
            "top P=1",
        ),
        (
            &unexported,
            Err((
                "b::X",
                "the package `b` declares no `X` a name can refer to (IEEE 1800 §26.3)",
            )),
            Err("Unable to bind parameter `b::X'"),
            "top P=1",
        ),
        (
            &exported,
            Ok("top P=1"),
            Err("Unable to bind parameter `b::X'"),
            "top P=1",
        ),
    ];
    let work = Scratch::new("iapyx-elab", "packages-the-references-disagree-on");
    let path = work.path().join("top.sv");
    let references = references();
    for (program, expected, icarus, verilator) in rows {
        match expected {
            Ok(line) => assert_eq!(
                ours(program, Language::SystemVerilog).unwrap(),
                [*line],
                "{program}"
            ),
            Err((at, message)) => assert_eq!(
                errors_without_notes(program, Language::SystemVerilog).unwrap(),
                [(place(program, at), (*message).to_owned())],
                "{program}"
            ),
        }
        fs::write(&path, program).unwrap();
        for (simulator, _, version) in &references {
            let printed = match (*simulator, icarus) {
                ("iverilog", Err(phrase)) => {
                    let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
                    assert!(
                        !accepted && stderr.contains(phrase),
                        "{version}: {program}: {stderr}"
                    );
                    continue;
                }
                ("iverilog", Ok(line)) => {
                    run_iverilog(&path, work.path(), 0).map(|out| (out, line))
                }
                _ => run_verilator(&path, work.path(), 0).map(|out| (out, verilator)),
            };
            let (output, line) =
                printed.unwrap_or_else(|error| panic!("{version}: {program}: {error}"));
            assert_eq!(lines(&output), [*line], "{version}: {program}");
        }
    }
}
