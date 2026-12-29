//! A multidimensional packed name, read whole, as the actual of an instance
//! array (IEEE 1364-2005 clause 7, §12.1; IEEE 1800 §7.4.1, §23.3.3,
//! §28.3.6): Icarus Verilog 13.0 and Verilator read it as they read a
//! select of it that names every element, by its bits, where each was
//! reported as not elaborated yet.

use super::*;

/// The program of the comparison: a name of two packed dimensions against
/// a port of three bits, so a share crosses an element, and one whose left
/// bound is below its right; a name of three packed dimensions against a
/// port as wide as one of its words; and each as the actual of an array of
/// modules and of a gate array, on an input and on an output.
const PROGRAM: &str = r#"module m(input [2:0] b, output [2:0] z); assign z = b; endmodule
module n(input [1:0] b, output [1:0] z); assign z = b; endmodule
module top;
  reg [2:0][1:0] p;
  wire [2:0][1:0] q;
  reg [0:2][1:0] s;
  wire [0:2][1:0] t;
  reg [1:0][1:0][1:0] v;
  wire [1:0][1:0][1:0] w;
  reg [1:0][1:0] c;
  wire [3:0] y;
  m xr[1:0] (.b(p), .z(q));
  m asc[1:0] (.b(s), .z(t));
  n cube[3:0] (.b(v), .z(w));
  buf g[3:0] (y, c);
  initial begin
    p = 6'b101100; s = 6'b011001; v = 8'b1001_0110; c = 4'b0011;
    #1 $display("xr1=%b xr0=%b q=%b", xr[1].b, xr[0].b, q);
    #1 $display("asc1=%b asc0=%b t=%b", asc[1].b, asc[0].b, t);
    #1 $display("cube3=%b cube2=%b cube1=%b cube0=%b w=%b", cube[3].b, cube[2].b, cube[1].b, cube[0].b, w);
    #1 $display("y=%b", y);
    p = 6'b011001; s = 6'b101100; v = 8'b0110_1001; c = 4'b1100;
    #1 $display("xr1=%b xr0=%b q=%b", xr[1].b, xr[0].b, q);
    #1 $display("asc1=%b asc0=%b t=%b", asc[1].b, asc[0].b, t);
    #1 $display("cube3=%b cube2=%b cube1=%b cube0=%b w=%b", cube[3].b, cube[2].b, cube[1].b, cube[0].b, w);
    #1 $display("y=%b", y);
  end
endmodule
"#;

/// What both references print for [`PROGRAM`], sorted as [`lines`] sorts
/// them.
const PRINTED: [&str; 8] = [
    "asc1=011 asc0=001 t=011001",
    "asc1=101 asc0=100 t=101100",
    "cube3=01 cube2=10 cube1=10 cube0=01 w=01101001",
    "cube3=10 cube2=01 cube1=01 cube0=10 w=10010110",
    "xr1=011 xr0=001 q=011001",
    "xr1=101 xr0=100 q=101100",
    "y=0011",
    "y=1100",
];

/// A multidimensional packed name, read whole, as the actual of an
/// instance array is as wide as the port times the elements, and each takes
/// its share, a select of its elements by their declared indices, as a
/// select naming every element is split (IEEE 1800 §7.4.1, §11.5.1,
/// §23.3.3, §28.3.6): a share of whole elements is a select of them,
/// `v[1][1]` and `v[0][0]` of `reg [1:0][1:0][1:0] v` for a port of two
/// bits, and one that crosses an element is a concatenation of the parts,
/// `{p[2], p[1][1]}` and `{p[1][0], p[0]}` of `reg [2:0][1:0] p` for a port
/// of three bits, whichever bound is the larger and whichever way the name
/// is declared. Icarus Verilog 13.0 and Verilator read it so, in
/// SystemVerilog, where a name of several packed dimensions is declared,
/// and print the same lines as each other; what they print is pinned beside
/// the connections elaboration gives each element. Measured on 2026-12-27
/// with Icarus Verilog 13.0, the pinned reference, and the unpinned local
/// 5.050 build of Verilator in place of the pinned 5.054, whose run is the
/// `pinned-oracles` job's.
#[test]
fn a_multidimensional_packed_name_read_whole_as_an_actual_of_an_instance_array_binds_as_the_references_bind_it(
) {
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    // A share that crosses an element, the element of the left bound as
    // written taking the most significant bits.
    for (element, share) in [(1, ["p[2]", "p[1][1]"]), (0, ["p[1][0]", "p[0]"])] {
        let output = share.map(|part| part.replace('p', "q"));
        assert_eq!(
            connections_of(&found, &format!("top.xr[{element}]")),
            [
                format!("{{{}}}", share.join(", ")),
                format!("{{{}}}", output.join(", "))
            ]
        );
    }
    for (element, share) in [(1, ["s[0]", "s[1][1]"]), (0, ["s[1][0]", "s[2]"])] {
        let output = share.map(|part| part.replace('s', "t"));
        assert_eq!(
            connections_of(&found, &format!("top.asc[{element}]")),
            [
                format!("{{{}}}", share.join(", ")),
                format!("{{{}}}", output.join(", "))
            ]
        );
    }
    // A share of whole elements: a select of the element of each dimension.
    for (element, word) in [
        (3, "v[1][1]"),
        (2, "v[1][0]"),
        (1, "v[0][1]"),
        (0, "v[0][0]"),
    ] {
        assert_eq!(
            connections_of(&found, &format!("top.cube[{element}]")),
            [word.to_owned(), word.replace('v', "w")]
        );
    }
    for (element, bit) in (0..4).zip(["c[0][0]", "c[0][1]", "c[1][0]", "c[1][1]"]) {
        assert_eq!(
            connections_of(&found, &format!("top.g[{element}]")),
            [format!("y[{element}]"), bit.to_owned()]
        );
    }

    let work = Scratch::new("iapyx-elab", "instance-array-packed-names");
    let source = work.path().join("case0.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (simulator, _, version) in references() {
        let printed = match simulator {
            "iverilog" => run_iverilog(&source, work.path(), 0),
            _ => run_verilator(&source, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} reads the program: {error}"));
        assert_eq!(
            lines(&printed),
            PRINTED,
            "{simulator} {version}: binds a multidimensional packed name read whole otherwise; \
             make the record in docs/elaboration-coverage.md again: {printed}"
        );
    }
}

/// The program of the composition: a multidimensional packed name inside
/// a concatenation and inside a replication, each as wide as the port times
/// the four elements, and as the output of a gate array and the input of
/// another.
const COMPOSED: &str = r#"module n(input [1:0] b, output [1:0] z); assign z = b; endmodule
module top;
  reg [2:0][1:0] p;
  reg [1:0] a;
  wire [7:0] r, s;
  wire [1:0][1:0] c;
  wire [3:0] y;
  n cat[3:0] (.b({a, p}), .z(r));
  n rep[3:0] (.b({2{a, p[0]}}), .z(s));
  buf g[3:0] (c, 4'b1010);
  buf h[3:0] (y, c);
  initial begin
    p = 6'b101100; a = 2'b01;
    #1 $display("cat3=%b cat2=%b cat1=%b cat0=%b r=%b", cat[3].b, cat[2].b, cat[1].b, cat[0].b, r);
    #1 $display("rep3=%b rep2=%b rep1=%b rep0=%b s=%b", rep[3].b, rep[2].b, rep[1].b, rep[0].b, s);
    #1 $display("c=%b y=%b", c, y);
  end
endmodule
"#;

/// What both references print for [`COMPOSED`], sorted as [`lines`]
/// sorts them.
const COMPOSED_PRINTED: [&str; 3] = [
    "c=1010 y=1010",
    "cat3=01 cat2=10 cat1=11 cat0=00 r=01101100",
    "rep3=01 rep2=00 rep1=01 rep0=00 s=01000100",
];

/// A multidimensional packed name keeps its bits inside a concatenation
/// and inside a replication, and as the output of a gate array (IEEE 1800
/// §11.4.12, §23.3.3, §28.3.6): a share that reaches one part of either is
/// that part's own share, so `{a, p}` of `reg [2:0][1:0] p` and a two-bit
/// `a` gives `a` whole, `p[2]`, `p[1]` and `p[0]` to four elements of two
/// bits, and `{2{a, p[0]}}` gives `a`, `p[0]`, `a` and `p[0]`; the outputs
/// of `buf g[3:0] (c, ...)` for `wire [1:0][1:0] c` connect to `c[1][1]`,
/// `c[1][0]`, `c[0][1]` and `c[0][0]` in that order.
/// Icarus Verilog 13.0 and Verilator read it so and print the same lines as
/// each other. Measured on 2026-12-27 with Icarus Verilog 13.0, the pinned
/// reference, and the unpinned local 5.050 build of Verilator in place of
/// the pinned 5.054, whose run is the `pinned-oracles` job's.
#[test]
fn a_multidimensional_packed_name_keeps_its_bits_inside_a_concatenation_and_as_an_output() {
    let parsed = Language::SystemVerilog.parse(COMPOSED);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for (element, part, bits) in [
        (3, "a", "7:6"),
        (2, "p[2]", "5:4"),
        (1, "p[1]", "3:2"),
        (0, "p[0]", "1:0"),
    ] {
        assert_eq!(
            connections_of(&found, &format!("top.cat[{element}]")),
            [part.to_owned(), format!("r[{bits}]")]
        );
    }
    for (element, part, bits) in [
        (3, "a", "7:6"),
        (2, "p[0]", "5:4"),
        (1, "a", "3:2"),
        (0, "p[0]", "1:0"),
    ] {
        assert_eq!(
            connections_of(&found, &format!("top.rep[{element}]")),
            [part.to_owned(), format!("s[{bits}]")]
        );
    }
    for ((element, word), literal) in (0..4)
        .zip(["c[0][0]", "c[0][1]", "c[1][0]", "c[1][1]"])
        .zip(["1'd0", "1'd1", "1'd0", "1'd1"])
    {
        assert_eq!(
            connections_of(&found, &format!("top.g[{element}]")),
            [word.to_owned(), literal.to_owned()]
        );
        assert_eq!(
            connections_of(&found, &format!("top.h[{element}]")),
            [format!("y[{element}]"), word.to_owned()]
        );
    }

    let work = Scratch::new("iapyx-elab", "instance-array-packed-names-composed");
    let source = work.path().join("case0.sv");
    fs::write(&source, COMPOSED).expect("the source");
    for (simulator, _, version) in references() {
        let printed = match simulator {
            "iverilog" => run_iverilog(&source, work.path(), 0),
            _ => run_verilator(&source, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} reads the program: {error}"));
        assert_eq!(
            lines(&printed),
            COMPOSED_PRINTED,
            "{simulator} {version}: binds a multidimensional packed name inside a concatenation \
             or as an output otherwise; make the record in docs/elaboration-coverage.md again: \
             {printed}"
        );
    }
}
