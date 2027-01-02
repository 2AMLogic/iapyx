//! Elaboration through its public API: parameters with their overrides,
//! the names of generate blocks and instance arrays, `defparam`, and the
//! diagnostics for what cannot be elaborated. The paths asserted here are the
//! ones the pinned references print for the same designs (Icarus Verilog 13.0
//! with `-g2012` and `-g2005`, Verilator 5.054 with `--binary --timing`);
//! `tests/elaboration_differential.rs` runs the references themselves.

use super::{build as elaborate, Origin, Plan, ScopeKind, SourceFile, Value};
use crate::design::{Code, Found};
use crate::typing::data_type::Range;
use iapyx_syntax::{parse_systemverilog, Language};

fn design(source: &str) -> Plan {
    let files = vec![SourceFile::new("top.sv", parse_systemverilog(source))];
    elaborate(files, None)
}

fn paths(design: &Plan) -> Vec<String> {
    design.scopes().map(|scope| design.path(scope)).collect()
}

fn decimal(design: &Plan, path: &str, name: &str) -> String {
    let scope = design
        .find(path)
        .unwrap_or_else(|| panic!("no scope `{path}` in {:?}", paths(design)));
    design
        .parameter(scope, name)
        .unwrap_or_else(|| panic!("no parameter `{name}` in `{path}`"))
        .value
        .format_decimal()
}

fn specparam_decimal(design: &Plan, path: &str, name: &str) -> String {
    let scope = design
        .find(path)
        .unwrap_or_else(|| panic!("no scope `{path}` in {:?}", paths(design)));
    design
        .specparam(scope, name)
        .unwrap_or_else(|| panic!("no specparam `{name}` in `{path}`"))
        .value
        .format_decimal()
}

/// The packed range a specparam's type declares, when it declares one.
fn specparam_range(design: &Plan, path: &str, name: &str) -> Option<Range> {
    let scope = design
        .find(path)
        .unwrap_or_else(|| panic!("no scope `{path}` in {:?}", paths(design)));
    match &design
        .specparam(scope, name)
        .unwrap_or_else(|| panic!("no specparam `{name}` in `{path}`"))
        .ty
    {
        super::param::ResolvedType::Integral { vector, .. } => vector.dims.first().copied(),
        _ => None,
    }
}

/// The bits of an integral parameter, its most significant bit first, as
/// `%b` prints them.
fn binary(design: &Plan, path: &str, name: &str) -> String {
    let scope = design
        .find(path)
        .unwrap_or_else(|| panic!("no scope `{path}` in {:?}", paths(design)));
    match &design
        .parameter(scope, name)
        .unwrap_or_else(|| panic!("no parameter `{name}` in `{path}`"))
        .value
    {
        Value::Int(bits, _) => bits.to_string(),
        value => panic!("`{name}` in `{path}` is {value:?}"),
    }
}

/// A specparam takes its value from its expression, in the range its
/// declaration writes or in the type of the value, in each instance of its
/// module. It reads the parameters of its scope, its other specparams and a
/// constant function (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5).
#[test]
fn a_specparam_takes_its_value_from_its_declaration_in_each_instance() {
    let design = design(concat!(
        "module leaf #(parameter n = 1);\n",
        "  specparam t = n * 7, u = t + 1;\n",
        "endmodule\n",
        "module top;\n",
        "  parameter W = 8;\n",
        "  function integer twice(input integer v); twice = 2 * v; endfunction\n",
        "  specparam d = W / 2, e = twice(d) + 1;\n",
        "  specparam early = 3;\n",
        "  specparam later = early * 2;\n",
        "  specparam [3:0] f = 257;\n",
        "  specparam r = 1.5, t = 1:2:3;\n",
        "  leaf a(); leaf #(2) b();\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (path, name, value) in [
        ("top", "d", "4"),
        ("top", "e", "9"),
        ("top", "later", "6"),
        ("top", "early", "3"),
        ("top", "f", "1"),
        ("top", "t", "2"),
        ("top.a", "t", "7"),
        ("top.a", "u", "8"),
        ("top.b", "t", "14"),
        ("top.b", "u", "15"),
    ] {
        assert_eq!(
            specparam_decimal(&design, path, name),
            value,
            "{path}.{name}"
        );
    }
    let real = design
        .specparam(design.find("top").expect("the top scope"), "r")
        .expect("`r`");
    assert_eq!(real.value, Value::Real(1.5));
    assert_eq!(specparam_range(&design, "top", "f"), Some(Range::new(3, 0)));
}

#[test]
fn a_specparam_of_a_specify_block_is_read_in_each_instance() {
    let design = design(concat!(
        "module leaf #(parameter W = 4)(input a, output b);\n",
        "  specparam body = W + 1;\n",
        "  localparam L = 3;\n",
        "  specify\n",
        "    specparam t = body * 2;\n",
        "    specparam [W - 1:0] k = L;\n",
        "    (a => b) = t;\n",
        "  endspecify\n",
        "  assign b = ~a;\n",
        "endmodule\n",
        "module top;\n",
        "  leaf a(); leaf #(6) b();\n",
        "  generate specify specparam d = 5; endspecify endgenerate\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (path, name, value) in [
        ("top.a", "t", "10"),
        ("top.b", "t", "14"),
        ("top.a", "k", "3"),
        ("top.b", "k", "3"),
        ("top", "d", "5"),
    ] {
        assert_eq!(
            specparam_decimal(&design, path, name),
            value,
            "{path}.{name}"
        );
    }
    // The range is the instance's too.
    for (path, range) in [("top.a", Range::new(3, 0)), ("top.b", Range::new(5, 0))] {
        assert_eq!(specparam_range(&design, path, "k"), Some(range), "{path}");
    }
}

#[test]
fn specparam_initializers_use_earlier_values_in_size_queries_and_escaped_names() {
    let design = design(concat!(
        "module top;\n",
        "  function integer f(input integer D); return \\D +1; endfunction\n",
        "  specparam FromLocal=f(3);\n",
        "  parameter P = 1;\n",
        "  specparam [7:0] \\D = \\P +1;\n",
        "  specparam X = D+1, Y = \\X +1, Z = \\D +1;\n",
        "  specparam R=$bits({D{1'b1}}), L=$bits(D[D:0]), H=$bits(D[7:D]);\n",
        "  specparam U=$bits(D[0+:D]), V=$bits(D[7-:D]);\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, value) in [
        ("FromLocal", "4"),
        ("X", "3"),
        ("Y", "4"),
        ("Z", "3"),
        ("R", "2"),
        ("L", "3"),
        ("H", "6"),
        ("U", "2"),
        ("V", "2"),
    ] {
        assert_eq!(specparam_decimal(&design, "top", name), value, "{name}");
    }
}

/// A specparam is not read where a constant expression gives a parameter, a
/// range bound or a generate condition its value: each read is reported
/// where it stands, as Verilator 5.054 reports it (IEEE 1800 §6.20.2).
#[test]
fn a_specparam_is_reported_where_a_constant_expression_reads_it() {
    let read = "`d` is a specparam: its value is unavailable in this constant expression";
    for (program, line, column) in [
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  localparam l = d;\n",
                "endmodule\n",
            ),
            3,
            18,
        ),
        (
            concat!(
                "module leaf #(parameter n = 1); endmodule\n",
                "module top;\n",
                "  specparam d = 5;\n",
                "  leaf #(d + 1) u();\n",
                "endmodule\n",
            ),
            4,
            10,
        ),
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  if (d) begin : g end\n",
                "endmodule\n",
            ),
            3,
            7,
        ),
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  function integer f(input integer v); f = v + d; endfunction\n",
                "  localparam l = f(1);\n",
                "endmodule\n",
            ),
            3,
            48,
        ),
    ] {
        let design = design(program);
        let rendered = design.render_diagnostics();
        let position = format!(":{line}:{column}: error: ");
        assert!(
            rendered.lines().any(|found| found.contains(&position)),
            "nothing at {line}:{column} in:\n{rendered}"
        );
        let expected = format!("{position}{read}");
        assert_eq!(rendered.lines().count(), 1, "{rendered}");
        assert!(rendered.contains(&expected), "{rendered}");
    }
}

#[test]
fn a_parameter_takes_its_default_its_override_or_a_defparam() {
    let design = design(concat!(
        "module inner #(parameter A = 1, localparam C = A * 2, parameter integer D = 5);\n",
        "  localparam L = C + A;\n",
        "endmodule\n",
        "module top;\n",
        "  parameter K = 3;\n",
        "  inner u0();\n",
        "  inner #(K) u1();\n",
        "  inner #(.A(2), .D(300)) u2();\n",
        "  defparam u0.A = 7;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(decimal(&design, "top.u0", "A"), "7");
    assert_eq!(decimal(&design, "top.u0", "C"), "14");
    assert_eq!(decimal(&design, "top.u0", "L"), "21");
    assert_eq!(decimal(&design, "top.u1", "A"), "3");
    assert_eq!(decimal(&design, "top.u1", "D"), "5");
    assert_eq!(decimal(&design, "top.u2", "A"), "2");
    assert_eq!(decimal(&design, "top.u2", "C"), "4");
    assert_eq!(decimal(&design, "top.u2", "D"), "300");
    assert_eq!(decimal(&design, "top", "K"), "3");
    let origins: Vec<Origin> = design
        .scopes()
        .flat_map(|scope| design.scopes[scope].params.iter().map(|param| param.origin))
        .collect();
    assert_eq!(
        origins
            .iter()
            .filter(|origin| **origin == Origin::Defparam)
            .count(),
        1
    );
    assert_eq!(
        origins
            .iter()
            .filter(|origin| **origin == Origin::Positional)
            .count(),
        1
    );
    assert_eq!(
        origins
            .iter()
            .filter(|origin| **origin == Origin::Named)
            .count(),
        2
    );
}

#[test]
fn a_defparam_uses_the_range_set_by_another_defparam() {
    let design = design(concat!(
        "module inner #(parameter W = 8, parameter [W-1:0] P = 0); endmodule\n",
        "module top;\n",
        "  inner narrow();\n",
        "  inner wide();\n",
        "  defparam narrow.W = 4;\n",
        "  defparam narrow.P = 8'hFF;\n",
        "  defparam wide.W = 12;\n",
        "  defparam wide.P = 12'hFFF;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(decimal(&design, "top.narrow", "P"), "15");
    assert_eq!(decimal(&design, "top.wide", "P"), "4095");
}

#[test]
fn a_parameter_is_evaluated_with_the_width_and_sign_of_its_declaration() {
    let design = design(concat!(
        "module top;\n",
        "  parameter [7:0] T = 300;\n",
        "  parameter signed [3:0] S = -2;\n",
        "  parameter U = S >>> 1;\n",
        "  parameter [15:0] X = 8'shFF;\n",
        "  parameter integer I = 2.5 * 2;\n",
        "  parameter real R = 7 / 2;\n",
        "  parameter Q = 7.0 / 2;\n",
        "  parameter M = -7 / 2;\n",
        "  parameter N = -7 % 2;\n",
        "  parameter O = 8'd255 + 1;\n",
        "  parameter P = 8'sd255 > 0;\n",
        "  parameter W = 8'd255 > 0;\n",
        "  parameter Y = {4'hA, 4'b1010};\n",
        "  parameter Z = {2{4'hA}};\n",
        "  parameter AA = $clog2(8) + $clog2(7) + $clog2(1);\n",
        "  parameter AB = $bits(8'd3);\n",
        "  parameter AC = ~|8'h00;\n",
        "  parameter AD = ^4'b1010;\n",
        "  parameter AE = 1 << 40;\n",
        "  parameter AF = 64'd1 << 40;\n",
        "  parameter AG = 4'sd15;\n",
        "  parameter AH = T[3:1];\n",
        "  parameter AI = 2 ** 10;\n",
        "  parameter AJ = 2 ** -1;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, value) in [
        ("T", "44"),
        ("S", "-2"),
        ("U", "-1"),
        ("X", "65535"),
        ("I", "5"),
        ("M", "-3"),
        ("N", "-1"),
        ("O", "256"),
        ("P", "0"),
        ("W", "1"),
        ("Y", "170"),
        ("Z", "170"),
        ("AA", "6"),
        ("AB", "8"),
        ("AC", "1"),
        ("AD", "0"),
        ("AE", "0"),
        ("AF", "1099511627776"),
        ("AG", "-1"),
        ("AH", "6"),
        ("AI", "1024"),
        ("AJ", "0"),
    ] {
        assert_eq!(decimal(&design, "top", name), value, "{name}");
    }
    let scope = design.find("top").unwrap();
    assert_eq!(
        design.parameter(scope, "R").unwrap().value,
        Value::Real(3.0)
    );
    assert_eq!(
        design.parameter(scope, "Q").unwrap().value,
        Value::Real(3.5)
    );
    let width = |name: &str| match &design.parameter(scope, name).unwrap().value {
        Value::Int(bits, _) => bits.width(),
        other => panic!("{name}: {other:?}"),
    };
    assert_eq!(width("T"), 8);
    assert_eq!(width("Y"), 8);
    assert_eq!(width("AA"), 32);
    let sign = |name: &str| match &design.parameter(scope, name).unwrap().value {
        Value::Int(bits, iapyx_value::Sign::Signed) => (bits.width(), true),
        Value::Int(bits, _) => (bits.width(), false),
        other => panic!("{name}: {other:?}"),
    };
    assert_eq!(sign("S"), (4, true));
    assert_eq!(sign("AG"), (4, true));
    assert_eq!(sign("M"), (32, true));
    assert_eq!(sign("X"), (16, false));
}

/// `Value::to_i128` reads a signed value with its sign at every width, as
/// the typing layer reads it, and an unsigned value only while it fits an
/// `i128`: a width past 128, an unknown bit and an unsigned value with its
/// top bit set give no number.
#[test]
fn a_constant_is_read_with_its_sign_at_every_width() {
    use iapyx_value::{Sign, Vec4};

    let signed =
        |width: u32, value: i128| Value::Int(Vec4::from_u128(width, value as u128), Sign::Signed);
    for width in [1, 31, 32, 63, 64, 65, 126, 127, 128] {
        assert_eq!(
            signed(width, -1).to_i128(),
            Some(-1),
            "signed, {width} bits"
        );
    }
    for width in [0, 1, 126, 127, 128] {
        assert_eq!(signed(width, 0).to_i128(), Some(0), "signed, {width} bits");
    }
    assert_eq!(signed(127, -(1 << 126)).to_i128(), Some(-(1 << 126)));
    assert_eq!(signed(128, i128::MIN).to_i128(), Some(i128::MIN));
    assert_eq!(signed(128, i128::MAX).to_i128(), Some(i128::MAX));
    assert_eq!(Value::uint(8, 0xFF).to_i128(), Some(0xFF));
    assert_eq!(
        Value::uint(127, i128::MAX as u128).to_i128(),
        Some(i128::MAX)
    );
    assert_eq!(Value::uint(128, 1 << 127).to_i128(), None);
    assert_eq!(Value::uint(0, 0).to_i128(), Some(0));
    for width in [1, 127, 128, 129] {
        assert_eq!(
            Value::Int(Vec4::unknown(width), Sign::Signed).to_i128(),
            None,
            "unknown, {width} bits"
        );
    }
    assert_eq!(signed(129, -1).to_i128(), None);
    assert_eq!(Value::uint(129, 1).to_i128(), None);
}

/// A signed constant that is a packed range bound is read with its sign at
/// every width (IEEE 1364-2005 §5.5.1): -1 as eight bits or as 127 makes
/// the range `[-1:0]`.
#[test]
fn a_signed_packed_range_bound_is_read_with_its_sign() {
    use super::param::ResolvedType;

    let design = design(concat!(
        "module top;\n",
        "  localparam [8'shFF:0] Q = 2'b10;\n",
        "  localparam [127'sh7FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF:0] P = 2'b10;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    let scope = design.find("top").unwrap();
    for name in ["Q", "P"] {
        match &design.parameter(scope, name).unwrap().ty {
            ResolvedType::Integral { vector, width: 2 } => {
                assert_eq!(vector.dims, [Range::new(-1, 0)], "{name}");
            }
            other => panic!("{name}: {other:?}"),
        }
    }
}

/// A value that is not two-state prints with `%0d` as Icarus Verilog 13.0
/// and Verilator 5.054 print it: `x` when every bit is `x`, `X` when some
/// are, `z` when every bit is `z` and `Z` when some are and none is `x`, so
/// that one with `x` and `z` prints `X`.
#[test]
fn format_decimal_prints_the_letter_case_of_a_value_with_unknown_bits() {
    let design = design(concat!(
        "module top;\n",
        "  localparam A1 = 4'bx, A2 = 4'bx1, A3 = 4'bx000, A4 = 4'bxz;\n",
        "  localparam A5 = 4'bz, A6 = 4'bz1, A7 = 8'b0000_z0x1;\n",
        "  localparam B1 = 4'bxxzz, B2 = 4'bzx01, B3 = 4'bz000, B4 = 1'bx, B5 = 1'bz;\n",
        "  initial $display(\"%m A1=%0d A2=%0d A3=%0d A4=%0d A5=%0d A6=%0d A7=%0d\",\n",
        "                   A1, A2, A3, A4, A5, A6, A7);\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, expected) in [
        ("A1", "x"),
        ("A2", "X"),
        ("A3", "X"),
        ("A4", "X"),
        ("A5", "z"),
        ("A6", "Z"),
        ("A7", "X"),
        ("B1", "X"),
        ("B2", "X"),
        ("B3", "Z"),
        ("B4", "x"),
        ("B5", "z"),
    ] {
        assert_eq!(decimal(&design, "top", name), expected, "{name}");
    }
    assert_eq!(
        design.probe_lines().unwrap(),
        ["top A1=x A2=X A3=X A4=X A5=z A6=Z A7=X"]
    );
}

#[test]
fn a_based_literal_keeps_its_size_its_sign_and_the_bits_of_its_digits() {
    use iapyx_value::Sign;

    let design = design(concat!(
        "module top;\n",
        "  localparam SIZED = 12'hA5C;\n",
        "  localparam SIGNED = 8'shFF;\n",
        "  localparam UNSIGNED = 8'hFF;\n",
        "  localparam UNSIZED = 'hA5;\n",
        "  localparam OCTAL = 8'o17;\n",
        "  localparam BINARY = 8'b10_10;\n",
        "  localparam TRUNCATED = 8'h1FF;\n",
        "  localparam UNKNOWN_DIGIT = 8'hx1;\n",
        "  localparam XLED = 12'hx1;\n",
        "  localparam ZLED = 12'hz1;\n",
        "  localparam QUESTION = 12'b?1?0;\n",
        "  localparam ZEROED = 8'b1;\n",
        "  localparam DECIMAL = 16'd300;\n",
        "  localparam DECIMAL_TRUNCATED = 4'd300;\n",
        "  localparam DECIMAL_X = 8'dx;\n",
        "  localparam DECIMAL_Z = 6'd?;\n",
        "  localparam UNSIZED_X = 'dx;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    let scope = design.find("top").unwrap();
    // The width, the bits as `%b` writes them, and whether they are signed.
    let literal = |name: &str| match &design.parameter(scope, name).unwrap().value {
        Value::Int(bits, sign) => (bits.width(), bits.to_string(), *sign),
        other => panic!("{name}: {other:?}"),
    };
    for (name, width, bits, sign) in [
        ("SIZED", 12, "101001011100", Sign::Unsigned),
        ("SIGNED", 8, "11111111", Sign::Signed),
        ("UNSIGNED", 8, "11111111", Sign::Unsigned),
        (
            "UNSIZED",
            32,
            "00000000000000000000000010100101",
            Sign::Unsigned,
        ),
        ("OCTAL", 8, "00001111", Sign::Unsigned),
        ("BINARY", 8, "00001010", Sign::Unsigned),
        ("TRUNCATED", 8, "11111111", Sign::Unsigned),
        ("UNKNOWN_DIGIT", 8, "xxxx0001", Sign::Unsigned),
        ("XLED", 12, "xxxxxxxx0001", Sign::Unsigned),
        ("ZLED", 12, "zzzzzzzz0001", Sign::Unsigned),
        ("QUESTION", 12, "zzzzzzzzz1z0", Sign::Unsigned),
        ("ZEROED", 8, "00000001", Sign::Unsigned),
        ("DECIMAL", 16, "0000000100101100", Sign::Unsigned),
        ("DECIMAL_TRUNCATED", 4, "1100", Sign::Unsigned),
        ("DECIMAL_X", 8, "xxxxxxxx", Sign::Unsigned),
        ("DECIMAL_Z", 6, "zzzzzz", Sign::Unsigned),
        (
            "UNSIZED_X",
            32,
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            Sign::Unsigned,
        ),
    ] {
        assert_eq!(literal(name), (width, bits.to_owned(), sign), "{name}");
    }
}

#[test]
fn a_based_number_with_a_digit_not_of_its_base_is_reported() {
    // The lexer ends the digits of `8'hg` before the `g`, so the typing
    // layer's evaluator, the one reader of a literal, reads a based number
    // without digits (IEEE 1364-2005 §2.5.1) and reports it.
    let design = design(concat!(
        "module top;\n",
        "  localparam P = 8'hg;\n",
        "endmodule\n",
    ));
    let rendered = design.render_diagnostics();
    assert!(
        rendered
            .lines()
            .any(|line| line
                .starts_with("top.sv:2:18: error: a digit is not one of the number's base")),
        "{rendered}"
    );
    assert_eq!(
        design
            .parameter(design.find("top").unwrap(), "P")
            .unwrap()
            .value,
        Value::Error
    );
}

/// An unsized decimal literal is 32 bits and signed, whatever its value,
/// so one past 32 bits keeps its low 32 bits: IEEE 1364-2005 §5.4.1,
/// Table 5-22, gives an unsized constant number the bit length of an
/// integer, and §4.8.1 reads a simple decimal number as signed. Elaboration
/// reads the literal as the typing layer does. The references disagree,
/// measured on 2026-12-19 for `parameter PROBE = <literal>` printed with
/// `%0d` and `$bits`: Icarus Verilog 13.0 keeps a clear sign bit (33, 34, 34
/// and 85 bits, printing the value); Verilator 5.054 widens only past
/// 2^32 - 1 (32 bits and -2147483648; 33 bits and -4294967296). Both print
/// 32 for `$clog2(4294967296)`. The disagreement is recorded in
/// `docs/elaboration-coverage.md`.
#[test]
fn an_unsized_decimal_literal_is_32_signed_bits_whatever_its_value() {
    let design = design(concat!(
        "module top;\n",
        "  localparam A = 2147483648;\n",
        "  localparam B = 4294967296;\n",
        "  localparam C = 4294967296 + 1;\n",
        "  localparam D = 9999999999999999999999999;\n",
        "  localparam E = $clog2(4294967296);\n",
        "  localparam [63:0] F = 4294967296;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, value) in [
        ("A", "-2147483648"),
        ("B", "0"),
        ("C", "1"),
        ("D", "1241513983"),
        ("E", "0"),
        ("F", "0"),
    ] {
        assert_eq!(decimal(&design, "top", name), value, "{name}");
    }
    let scope = design.find("top").unwrap();
    for name in ["A", "B", "C", "D"] {
        match &design.parameter(scope, name).unwrap().value {
            Value::Int(bits, iapyx_value::Sign::Signed) => assert_eq!(bits.width(), 32, "{name}"),
            value => panic!("`{name}` is {value:?}"),
        }
    }
}

/// No clause limits the width of a based number, so `4097'd1` is read with
/// its 4097 bits (IEEE 1800-2017 §5.7.1), up to the widest value the typing
/// layer reads. Icarus Verilog 13.0 and Verilator 5.054 both print 4097 for
/// `$bits(4097'd1)`, measured on 2026-12-19.
#[test]
fn a_based_number_wider_than_4096_bits_is_read_with_its_bits() {
    let design = design(concat!(
        "module top;\n",
        "  localparam [4096:0] P = 4097'd1;\n",
        "  localparam W = $bits(4097'd1);\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(decimal(&design, "top", "W"), "4097");
    assert_eq!(
        binary(&design, "top", "P"),
        format!("{}1", "0".repeat(4096))
    );
}

/// A time literal is read where a constant expression stands, as the typing
/// layer reads it (IEEE 1800-2017 §5.8): a real in the unit of the scale of
/// time of its module, rounded to the precision; a parameter of an integer
/// type takes it rounded again. With a declared scale, Icarus Verilog 13.0
/// and Verilator 5.054 print the same integers for `parameter P = 1ns`,
/// `1.5ns`, `2.5ps` and `10ns` at `1ns / 1ps` (1, 2, 0 and 10), measured on
/// 2026-12-19. A scope that declares no scale takes iapyx's default,
/// `1ns / 1ps`; the references take their own, which the standard leaves to
/// the tool, and the disagreement is recorded in `docs/elaboration-coverage.md`.
#[test]
fn a_time_literal_is_read_in_the_scale_of_time_of_its_module() {
    let design = design(concat!(
        "`timescale 1ns / 1ps\n",
        "module top;\n",
        "  localparam A = 1ns;\n",
        "  localparam B = 1.5ns;\n",
        "  localparam C = 2.5ps;\n",
        "  localparam D = 10ns;\n",
        "  localparam time T = 1.5ns;\n",
        "  localparam real R = 10ns;\n",
        "  if (1ns) begin : yes initial $display(\"%m\"); end else begin : no initial $display(\"%m\"); end\n",
        "  if (0.004ps) begin : never initial $display(\"%m\"); end\n",
        "endmodule\n",
        "`timescale 10ns / 1ns\n",
        "module ten; localparam U = 10ns; localparam time H = 15ns; endmodule\n",
        "`resetall\n",
        "module plain; localparam N = 1ns; endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    let real = |path: &str, name: &str| {
        design
            .parameter(design.find(path).unwrap(), name)
            .unwrap()
            .value
            .clone()
    };
    // `2.5ps` is three precision units, rounded half away from zero.
    for (name, value) in [("A", 1.0), ("B", 1.5), ("C", 0.003), ("D", 10.0)] {
        assert_eq!(real("top", name), Value::Real(value), "{name}");
    }
    assert_eq!(decimal(&design, "top", "T"), "2");
    assert_eq!(decimal(&design, "top", "R"), "10");
    assert_eq!(real("ten", "U"), Value::Real(1.0));
    assert_eq!(decimal(&design, "ten", "H"), "2");
    assert_eq!(real("plain", "N"), Value::Real(1.0));
    assert_eq!(design.probe_lines().unwrap(), ["top.yes"]);
}

#[test]
fn generate_blocks_are_named_as_the_references_name_them() {
    let design = design(concat!(
        "module top;\n",
        "  parameter A = 0;\n",
        "  if (A) begin : nm_a initial $display(\"a %m\"); end else begin initial $display(\"b %m\"); end\n",
        "  if (!A) begin : nm_c initial $display(\"c %m\"); end else begin initial $display(\"d %m\"); end\n",
        "  if (!A) begin if (!A) begin initial $display(\"e %m\"); end end\n",
        "  if (!A) begin if (A) begin : inner_n initial $display(\"f %m\"); end else begin initial $display(\"g %m\"); end end\n",
        "  case (A) 0: begin : cz initial $display(\"h %m\"); end 1: begin initial $display(\"i %m\"); end default: begin initial $display(\"j %m\"); end endcase\n",
        "  if (!A) begin initial $display(\"k %m\"); if (A) begin : deep initial $display(\"l %m\"); end else begin initial $display(\"m %m\"); end end\n",
        "  if (!A) initial $display(\"n %m\");\n",
        "  initial $display(\"top %m\");\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(
        design.probe_lines().unwrap(),
        [
            "top top",
            "b top.genblk1",
            "c top.nm_c",
            "e top.genblk3.genblk1",
            "g top.genblk4.genblk1",
            "h top.cz",
            "k top.genblk6",
            "m top.genblk6.genblk1",
            "n top.genblk7",
        ]
    );
}

#[test]
fn an_unknown_condition_takes_the_else_branch_and_an_unknown_arm_matches_by_case_equality() {
    let design = design(concat!(
        "module top;\n",
        "  parameter [1:0] A = 2'b1x;\n",
        "  if (A == 2'b10) begin initial $display(\"then %m\"); end else begin initial $display(\"else %m\"); end\n",
        "  if (A) begin initial $display(\"truth %m\"); end\n",
        "  case (A) 2'b1x: begin : arm initial $display(\"case_x %m\"); end default: begin initial $display(\"default %m\"); end endcase\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    // A vector with a one bit is true whatever its other bits are (IEEE 1364-2005 §5.1.1).
    assert_eq!(
        design.probe_lines().unwrap(),
        ["else top.genblk1", "truth top.genblk2", "case_x top.arm"]
    );
}

#[test]
fn a_string_literal_condition_is_true_when_a_byte_is_not_zero() {
    let design = design(concat!(
        "module top;\n",
        "  localparam PICK = (\"abc\") ? 3 : 4;\n",
        "  localparam SKIP = (\"\") ? 3 : 4;\n",
        "  if (\"abc\") begin : then initial $display(\"then %m\"); end else begin initial $display(\"else %m\"); end\n",
        "  if (\"\") begin initial $display(\"then %m\"); end else begin : otherwise initial $display(\"else %m\"); end\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    // A string literal is an unsigned vector of eight bits a character in an
    // expression, and a condition is true when it is nonzero (IEEE 1364-2005
    // §2.6.1, §5.1.9). The references print the same three lines.
    assert_eq!(decimal(&design, "top", "PICK"), "3");
    assert_eq!(decimal(&design, "top", "SKIP"), "4");
    assert_eq!(
        design.probe_lines().unwrap(),
        ["then top.then", "else top.otherwise"]
    );
}

#[test]
fn hexadecimal_string_escapes_are_decoded_before_testing_truth() {
    let design = design(
        r#"module top;
  localparam ZERO = ("\x00") ? 1 : 0;
  localparam MIXED = ("\x00A") ? 1 : 0;
  if ("\x00") begin : wrong_zero initial $display("%m"); end
  else begin : zero initial $display("%m"); end
  if ("\x00A") begin : mixed initial $display("%m"); end
  else begin : wrong_mixed initial $display("%m"); end
endmodule"#,
    );
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(decimal(&design, "top", "ZERO"), "0");
    assert_eq!(decimal(&design, "top", "MIXED"), "1");
    assert_eq!(design.probe_lines().unwrap(), ["top.zero", "top.mixed"]);
}

/// The bytes of the string parameter `name` in the scope at `path`: a
/// `string` parameter holds them, and an untyped one is the packed vector of
/// eight bits a character that the literal is (IEEE 1364-2005 §2.6.1).
fn string(design: &Plan, path: &str, name: &str) -> Vec<u8> {
    let scope = design
        .find(path)
        .unwrap_or_else(|| panic!("no scope `{path}` in {:?}", paths(design)));
    match &design
        .parameter(scope, name)
        .unwrap_or_else(|| panic!("no parameter `{name}` in `{path}`"))
        .value
    {
        Value::Str(bytes) => bytes.clone(),
        Value::Int(bits, _) if bits.width() % 8 == 0 && bits.width() <= 128 => {
            let value = bits
                .to_u128()
                .unwrap_or_else(|| panic!("`{name}` holds an unknown bit"));
            let bytes = (bits.width() / 8) as usize;
            value.to_be_bytes()[16 - bytes..].to_vec()
        }
        value => panic!("`{name}` is {value:?}, not a string"),
    }
}

#[test]
fn an_octal_escape_over_255_and_a_high_byte_are_each_one_byte() {
    // A string literal is a vector of eight bits a character (IEEE 1364-2005
    // §2.6.1; IEEE 1800-2017 §5.9), so an octal escape keeps its low eight
    // bits and `\xff` is the byte 0xFF. Icarus Verilog 13.0 and Verilator
    // 5.054 both read `"\400"` as 0 and take the false arm of `if ("\400")`.
    let design = design(concat!(
        "module top;\n",
        "  localparam OCTAL = \"\\400\";\n",
        "  localparam WIDE = \"\\777\";\n",
        "  localparam HIGH = \"\\377\";\n",
        "  localparam HEX = \"\\xff\";\n",
        "  localparam PAIR = \"\\xff\\377\";\n",
        "  localparam LETTER = \"\\x41\";\n",
        "  if (\"\\400\") begin : wrong initial $display(\"%m\"); end\n",
        "  else begin : zero initial $display(\"%m\"); end\n",
        "  if (\"\\xff\") begin : high initial $display(\"%m\"); end\n",
        "  else begin : low initial $display(\"%m\"); end\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(string(&design, "top", "OCTAL"), [0x00]);
    assert_eq!(string(&design, "top", "WIDE"), [0xff]);
    assert_eq!(string(&design, "top", "HIGH"), [0xff]);
    assert_eq!(string(&design, "top", "HEX"), [0xff]);
    assert_eq!(string(&design, "top", "PAIR"), [0xff, 0xff]);
    assert_eq!(string(&design, "top", "LETTER"), [0x41]);
    assert_eq!(design.probe_lines().unwrap(), ["top.zero", "top.high"]);
}

#[test]
fn an_escape_the_standard_does_not_define_is_reported_once_in_a_constant_expression() {
    // `\d`, `\x` with no digit and `\q` are in neither table (IEEE 1364-2005
    // §2.6.1; IEEE 1800-2017 §5.9.2). Verilator 5.054 rejects the program;
    // Icarus Verilog 13.0 holds the character after the backslash, which is
    // what the plan holds after one report per occurrence, at its backslash.
    let design = design(concat!(
        "module top;\n",
        "  localparam D = \"\\d\";\n",
        "  localparam X = \"\\x\";\n",
        "  localparam Q = \"a\\q\\qb\";\n",
        "  localparam OK = \"\\n\\x41\\101\";\n",
        "endmodule\n",
    ));
    let rendered = design.render_diagnostics();
    let reported: Vec<&str> = rendered.lines().collect();
    assert_eq!(
        reported,
        [
            "top.sv:2:19: error: unknown escape sequence `\\d`",
            "top.sv:3:19: error: unknown escape sequence `\\x`",
            "top.sv:4:20: error: unknown escape sequence `\\q`",
            "top.sv:4:22: error: unknown escape sequence `\\q`",
        ]
    );
    assert_eq!(string(&design, "top", "D"), b"d");
    assert_eq!(string(&design, "top", "X"), b"x");
    assert_eq!(string(&design, "top", "Q"), b"aqqb");
    assert_eq!(string(&design, "top", "OK"), b"\nAA");
}

#[test]
fn instance_arrays_and_loop_iterations_are_scopes_named_with_their_index() {
    let design = design(concat!(
        "module leaf; initial $display(\"%m\"); endmodule\n",
        "module top;\n",
        "  parameter N = 2;\n",
        "  localparam M = N * 2;\n",
        "  leaf arr[2:0]();\n",
        "  leaf up[0:1]();\n",
        "  genvar i;\n",
        "  for (i = 0; i < N; i = i + 1) begin\n",
        "    leaf u_a();\n",
        "    for (genvar j = 0; j < i; j = j + 1) begin : inner_loop\n",
        "      localparam K = i * 10 + j;\n",
        "      leaf u_b();\n",
        "    end\n",
        "  end\n",
        "  for (genvar k = 0; k < M; k = k + 1) begin : arrayed\n",
        "    leaf u_c();\n",
        "  end\n",
        "  and g(out, a, b);\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(
        paths(&design),
        [
            "top",
            "top.arr[0]",
            "top.arr[1]",
            "top.arr[2]",
            "top.up[0]",
            "top.up[1]",
            "top.genblk1[0]",
            "top.genblk1[0].u_a",
            "top.genblk1[1]",
            "top.genblk1[1].u_a",
            "top.genblk1[1].inner_loop[0]",
            "top.genblk1[1].inner_loop[0].u_b",
            "top.arrayed[0]",
            "top.arrayed[0].u_c",
            "top.arrayed[1]",
            "top.arrayed[1].u_c",
            "top.arrayed[2]",
            "top.arrayed[2].u_c",
            "top.arrayed[3]",
            "top.arrayed[3].u_c",
            "top.g",
        ]
    );
    assert_eq!(
        design
            .find("top.genblk1[1].inner_loop[0]")
            .map(|scope| design.path(scope))
            .as_deref(),
        Some("top.genblk1[1].inner_loop[0]")
    );
    assert_eq!(design.find("top.genblk1[0].inner_loop[0]"), None);
    let block = design.find("top.genblk1[1].inner_loop[0]").unwrap();
    assert_eq!(decimal(&design, "top.genblk1[1].inner_loop[0]", "K"), "10");
    assert!(matches!(
        design.scopes[block].kind,
        ScopeKind::Generate { named: true, .. }
    ));
    assert!(matches!(
        design.scopes[design.find("top.genblk1[0]").unwrap()].kind,
        ScopeKind::Generate { named: false, .. }
    ));
    assert!(matches!(
        design.scopes[design.find("top.g").unwrap()].kind,
        ScopeKind::Gate { .. }
    ));
}

#[test]
fn a_parameter_declared_in_a_generate_block_is_seen_only_below_it() {
    let design = design(concat!(
        "module top;\n",
        "  if (1) begin : blk\n",
        "    localparam K = 3;\n",
        "    parameter Q = K + 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(decimal(&design, "top.blk", "Q"), "4");
    assert!(design.parameter(design.find("top").unwrap(), "K").is_none());
}

#[test]
fn a_defparam_finds_its_target_through_the_hierarchy() {
    let design = design(concat!(
        "module inner #(parameter A = 1, parameter B = A + 1);\n",
        "  localparam C = A * 10;\n",
        "endmodule\n",
        "module top;\n",
        "  parameter P = 5;\n",
        "  for (genvar i = 0; i < 2; i = i + 1) begin : blk\n",
        "    inner u();\n",
        "  end\n",
        "  defparam blk[1].u.A = P;\n",
        "  defparam top.blk[0].u.B = 100;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(decimal(&design, "top.blk[1].u", "A"), "5");
    assert_eq!(decimal(&design, "top.blk[1].u", "B"), "6");
    assert_eq!(decimal(&design, "top.blk[1].u", "C"), "50");
    assert_eq!(decimal(&design, "top.blk[0].u", "B"), "100");
    assert_eq!(decimal(&design, "top.blk[0].u", "A"), "1");
}

#[test]
fn every_bad_elaboration_is_reported_with_its_file_line_and_column() {
    let source = concat!(
        "module inner #(parameter A, localparam C = 1);\n",
        "endmodule\n",
        "module top;\n",
        "  parameter X = Y;\n",
        "  parameter P = Q, Q = P;\n",
        "  inner #(8) u0();\n",
        "  inner #(.C(2)) u1();\n",
        "  inner #(1, 2, 3) u2();\n",
        "  inner #(.Z(1)) u3();\n",
        "  missing u4();\n",
        "  defparam u0.C = 3;\n",
        "  defparam u0.nope = 3;\n",
        "  defparam ghost.A = 3;\n",
        "  parameter struct packed { logic a; } R = 1;\n",
        "  parameter H = top.X;\n",
        "  parameter F = func(1);\n",
        "endmodule\n",
    );
    let files = vec![SourceFile::new("top.sv", parse_systemverilog(source))];
    let design = elaborate(files, None);
    let rendered = design.render_diagnostics();
    for (line, column, message) in [
        (4, 17, "`Y` is not a name this scope knows"),
        (5, 24, "`P` is used in its own definition"),
        (
            7,
            11,
            "`C` is a localparam of `inner` and cannot be overridden",
        ),
        (7, 18, "parameter `A` has no value: `u1` gives no override"),
        (
            8,
            14,
            "too many parameter overrides: `inner` takes at most 1",
        ),
        (9, 11, "no parameter named `Z` in `inner`"),
        (9, 18, "parameter `A` has no value: `u3` gives no override"),
        (10, 3, "the design defines no module `missing`"),
        (
            11,
            12,
            "`C` is a localparam of `inner` and cannot be overridden by a defparam",
        ),
        (12, 12, "no parameter named `nope` in `inner`"),
        (13, 12, "no instance named `ghost.A`"),
        (
            14,
            40,
            "not supported yet: a parameter of an inline struct, union or enum type",
        ),
        (
            15,
            17,
            "`top.X` is a hierarchical name: a constant expression reads none \
             (IEEE 1800-2017 §6.20.2, §11.2.1)",
        ),
        (16, 17, "`func` is not a function this scope knows"),
    ] {
        let expected = format!("top.sv:{line}:{column}: error: {message}");
        assert!(
            rendered
                .lines()
                .any(|rendered| rendered.starts_with(&expected)),
            "missing `{expected}` in:\n{rendered}"
        );
    }
    assert_eq!(rendered.lines().count(), 15, "{rendered}");
}

#[test]
fn a_parameter_without_a_value_is_reported_in_the_file_of_its_instance_or_of_its_declaration() {
    use iapyx_syntax::Language;
    let files = || {
        vec![
            SourceFile::new(
                "child.sv",
                Language::SystemVerilog.parse("module child #(parameter A);\nendmodule\n"),
            ),
            SourceFile::new(
                "top.sv",
                Language::SystemVerilog.parse("module top;\n  child u();\nendmodule\n"),
            ),
        ]
    };
    let rendered = elaborate(files(), None).render_diagnostics();
    assert_eq!(
        rendered.trim(),
        "top.sv:2:9: error: parameter `A` has no value: `u` gives no override and the declaration has no default"
    );
    let rendered = elaborate(files(), Some("child")).render_diagnostics();
    assert_eq!(
        rendered.trim(),
        "child.sv:1:26: error: parameter `A` has no value: `child` gives no override and the declaration has no default"
    );
}

#[test]
fn a_recursive_instantiation_and_an_endless_loop_are_reported_not_followed() {
    let recursive = design(concat!("module top;\n", "  top self();\n", "endmodule\n",));
    let rendered = recursive.render_diagnostics();
    assert_eq!(rendered.lines().count(), 1, "{rendered}");
    assert!(
        rendered.contains("top.sv:2:7: error: the module `top` instantiates itself"),
        "{rendered}"
    );
    let design = design(concat!(
        "module top;\n",
        "  for (genvar i = 0; i != 1; i = i + 2) begin : loop\n",
        "    wire w;\n",
        "  end\n",
        "endmodule\n",
    ));
    let rendered = design.render_diagnostics();
    assert!(
        rendered.contains(
            "top.sv:2:3: error: the loop generate construct takes more than 100000 iterations"
        ),
        "{rendered}"
    );
}

#[test]
fn recursive_instantiation_extended_by_generated_defparams_hits_the_depth_limit() {
    // The planner walks to the instantiation limit on the caller's stack.
    let rendered = std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(|| {
            design(
                "module leaf; endmodule
module rec #(parameter N=0);
  leaf u();
  if (N>0) begin : b
    rec #(N-1) r();
    defparam r.N=N;
  end
endmodule
module top; rec t(); defparam t.N=1; endmodule",
            )
            .render_diagnostics()
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(
        rendered
            .contains("top.sv:5:16: error: `r` instantiates a module more than 200 levels deep"),
        "{rendered}"
    );
}

#[test]
fn bounded_recursion_applies_generated_defparams_at_each_level() {
    let plan = design(
        "module rec #(parameter N=0);
  if (N>0) begin : b
    rec #(0) r();
    defparam r.N=N-1;
  end
endmodule
module top; rec t(); defparam t.N=3; endmodule",
    );
    assert!(plan.diagnostics.is_empty(), "{}", plan.render_diagnostics());
    assert_eq!(decimal(&plan, "top.t.b.r.b.r", "N"), "1");
    assert_eq!(decimal(&plan, "top.t.b.r.b.r.b.r", "N"), "0");
    assert!(plan.find("top.t.b.r.b.r.b.r.b").is_none());
}

#[test]
fn a_design_read_as_verilog_2005_elaborates_the_same_hierarchy() {
    let source = concat!(
        "module leaf; initial $display(\"%m\"); endmodule\n",
        "module top;\n",
        "  parameter W = 2;\n",
        "  wire [W-1:0] a, b, c;\n",
        "  and g0(c[0], a[0], b[0]);\n",
        "  and g1[1:0](c, a, b);\n",
        "  generate\n",
        "    if (W == 2) begin : two leaf u(); end\n",
        "    else begin : other leaf v(); end\n",
        "  endgenerate\n",
        "  initial $display(\"%m\");\n",
        "endmodule\n",
    );
    let files = vec![SourceFile::new(
        "top.v",
        Language::Verilog2005.parse(source),
    )];
    let design = elaborate(files, Some("top"));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(
        paths(&design),
        [
            "top",
            "top.g0",
            "top.g1[0]",
            "top.g1[1]",
            "top.two",
            "top.two.u"
        ]
    );
    assert_eq!(design.probe_lines().unwrap(), ["top", "top.two.u"]);
}

#[test]
fn every_module_nobody_instantiates_is_a_root_and_a_named_top_is_the_only_one() {
    let source = concat!(
        "module leaf; endmodule\n",
        "module mid; leaf u(); endmodule\n",
        "module unused; leaf u(); endmodule\n",
    );
    let files = vec![SourceFile::new("top.sv", parse_systemverilog(source))];
    let design = elaborate(files, None);
    assert_eq!(
        design
            .roots
            .iter()
            .map(|root| design.path(*root))
            .collect::<Vec<_>>(),
        ["mid", "unused"]
    );
    let files = vec![SourceFile::new("top.sv", parse_systemverilog(source))];
    let design = elaborate(files, Some("mid"));
    assert_eq!(
        design
            .roots
            .iter()
            .map(|root| design.path(*root))
            .collect::<Vec<_>>(),
        ["mid"]
    );
    let files = vec![SourceFile::new("top.sv", parse_systemverilog(source))];
    let design = elaborate(files, Some("nowhere"));
    assert_eq!(
        design.render_diagnostics().trim(),
        "top.sv:1:1: error: no module named `nowhere` to elaborate"
    );
}

#[test]
fn nested_names_hide_definitions_only_in_their_body_and_its_descendants() {
    // Only the instantiation of sibling_name names a definition. The
    // declaration inside b is invisible in a. Both a.deep and the generate
    // block see the later declaration in top (IEEE 1800 §23.4).
    let design = design(concat!(
        "module outer_name; endmodule\n",
        "module inner_name; endmodule\n",
        "module sibling_name; endmodule\n",
        "module top;\n",
        "  if (1) begin : g outer_name early(); end\n",
        "  module a;\n",
        "    module deep; outer_name u(); sibling_name v(); endmodule\n",
        "  endmodule\n",
        "  module b;\n",
        "    inner_name i();\n",
        "    interface inner_name; endinterface\n",
        "    module sibling_name; endmodule\n",
        "  endmodule\n",
        "  module \\outer_name ; endmodule\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(
        paths(&design),
        [
            "outer_name",
            "inner_name",
            "top",
            "top.g",
            "top.g.early",
            "top.a",
            "top.a.deep",
            "top.a.deep.u",
            "top.a.deep.v",
            "top.b",
            "top.b.i",
            "top.b.sibling_name",
        ]
    );
}

#[test]
fn a_flat_body_with_many_instances_keeps_every_instance() {
    // Looking up a nested declaration by scanning the body for each
    // instance made even a module without such declarations quadratic.
    let mut source = String::from("module leaf; endmodule\nmodule top;\n");
    for i in 0..4096 {
        source.push_str(&format!("leaf u{i}();\n"));
    }
    source.push_str("endmodule\n");
    let plan = design(&source);
    assert!(plan.diagnostics.is_empty(), "{}", plan.render_diagnostics());
    assert_eq!(plan.scopes().count(), 4097);
    assert!(plan.find("top.u4095").is_some());
}

#[test]
fn generate_regions_share_the_enclosing_scope_and_genvar_steps_build_each_iteration() {
    let design = design(concat!(
        "module legacy; parameter N = 3; endmodule\n",
        "module top;\n",
        "  localparam OUTER = K + 1;\n",
        "  for (g = 1; g >= 0; g--) begin : descending end\n",
        "  generate\n",
        "    genvar g;\n",
        "    localparam K = 3;\n",
        "    if (K == 3) begin : active legacy #(9) u(); end\n",
        "    for (genvar i = 0; i < 2; i++) begin : ascending end\n",
        "    for (genvar j = 0; j < 4; j += 2) begin : stride end\n",
        "  endgenerate\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(
        paths(&design),
        [
            "top",
            "top.descending[1]",
            "top.descending[0]",
            "top.active",
            "top.active.u",
            "top.ascending[0]",
            "top.ascending[1]",
            "top.stride[0]",
            "top.stride[2]",
        ]
    );
    assert_eq!(decimal(&design, "top.active.u", "N"), "9");
    assert_eq!(decimal(&design, "top", "OUTER"), "4");
}

#[test]
fn implicit_generate_names_avoid_declarations_in_the_same_scope() {
    let design = design(concat!(
        "module top;\n",
        "  if (1) begin initial $display(\"%m\"); end\n",
        "  for (genvar i = 0; i < 1; i++) begin initial $display(\"%m\"); end\n",
        "  localparam genblk1 = 1, genblk01 = 1;\n",
        "  wire genblk2;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(paths(&design), ["top", "top.genblk001", "top.genblk02[0]"]);
}

#[test]
fn packed_parameter_context_sets_expression_width_and_select_bounds() {
    let design = design(concat!(
        "module inner #(parameter [8:0] P = 0, parameter [7:0] MASK = 0); endmodule\n",
        "module top;\n",
        "  inner #(.P(8'd255 + 8'd1), .MASK('1)) u();\n",
        "  localparam LIT = 8'hF;\n",
        "  localparam WIDE = 'h1_0000_0000;\n",
        "  localparam [8:0] SUM = (8'd255 + 8'd1) | 8'd0;\n",
        "  localparam [7:0] MASK = ('1);\n",
        "  localparam [7:0] BITWISE = '1 ^ 8'h0f;\n",
        "  localparam C = 1 ? 4'd3 : 8'd4;\n",
        "  localparam CBITS = $bits(C);\n",
        "  localparam [4:1] R = 4'b1000;\n",
        "  localparam [1:4] ASC = 4'b1010;\n",
        "  localparam [1:-2] NEG = 4'b0010;\n",
        "  localparam RBIT = R[4], ASLICE = ASC[1:3], NBIT = NEG[-1];\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, expected) in [
        ("LIT", "15"),
        ("WIDE", "4294967296"),
        ("SUM", "256"),
        ("MASK", "255"),
        ("BITWISE", "240"),
        ("C", "3"),
        ("CBITS", "8"),
        ("RBIT", "1"),
        ("ASLICE", "5"),
        ("NBIT", "1"),
    ] {
        assert_eq!(decimal(&design, "top", name), expected, "{name}");
    }
    assert_eq!(decimal(&design, "top.u", "P"), "256");
    assert_eq!(decimal(&design, "top.u", "MASK"), "255");
}

#[test]
fn defparam_rhs_errors_survive_the_second_pass() {
    let design = design(concat!(
        "module child #(parameter A = 1, parameter B = 2);\n",
        "  defparam A = 5;\n",
        "endmodule\n",
        "module top;\n",
        "  child u();\n",
        "  defparam u.B = 3;\n",
        "  defparam u.B = MISSING;\n",
        "  specify specparam D = 2; endspecify\n",
        "endmodule\n",
    ));
    assert_eq!(decimal(&design, "top.u", "A"), "5");
    assert_eq!(decimal(&design, "top.u", "B"), "3");
    // A specify block that declares a specparam and nothing else is read.
    assert_eq!(specparam_decimal(&design, "top", "D"), "2");
    let rendered = design.render_diagnostics();
    assert!(
        rendered.contains("top.sv:7:18: error: `MISSING` is not a name this scope knows"),
        "{rendered}"
    );
    assert_eq!(rendered.lines().count(), 1, "{rendered}");
}

#[test]
fn a_loop_header_reads_the_enclosing_declarations_not_the_body_s() {
    let design = design(concat!(
        "module top;\n",
        "  localparam STEP = 1;\n",
        "  for (genvar i = 0; i < 3; i += STEP) begin : g localparam STEP = 3; end\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(paths(&design), ["top", "top.g[0]", "top.g[1]", "top.g[2]"]);
}

#[test]
fn a_constant_index_in_a_defparam_target_is_evaluated_where_it_is_written() {
    let design = design(concat!(
        "module leaf; parameter V = 0; endmodule\n",
        "module top;\n",
        "  localparam N = 1;\n",
        "  leaf u[1:0]();\n",
        "  defparam u[N].V = 7;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(decimal(&design, "top.u[1]", "V"), "7");
    assert_eq!(decimal(&design, "top.u[0]", "V"), "0");
    let design = self::design(concat!(
        "module leaf; parameter V = 0; endmodule\n",
        "module top; leaf u[1:0](); defparam u[MISSING].V = 7; endmodule\n",
    ));
    let rendered = design.render_diagnostics();
    assert!(
        rendered.contains("`MISSING` is not a name this scope knows"),
        "{rendered}"
    );
    assert_eq!(rendered.lines().count(), 1, "{rendered}");
}

#[test]
fn a_parameter_of_a_body_is_a_localparam_when_the_header_lists_parameters() {
    let design = design(concat!(
        "module leaf #(parameter A = 0); parameter B = 2; endmodule\n",
        "module top;\n",
        "  leaf #(.B(9)) u();\n",
        "  leaf v();\n",
        "  defparam v.B = 3;\n",
        "  leaf #(5) w();\n",
        "endmodule\n",
    ));
    let rendered = design.render_diagnostics();
    assert!(
        rendered.contains("`B` is a localparam of `leaf` and cannot be overridden"),
        "{rendered}"
    );
    assert!(
        rendered.contains("`B` is a localparam of `leaf` and cannot be overridden by a defparam"),
        "{rendered}"
    );
    assert_eq!(rendered.lines().count(), 2, "{rendered}");
    assert_eq!(decimal(&design, "top.w", "A"), "5");
}

#[test]
fn a_relative_defparam_can_start_at_another_elaborated_root() {
    let plan = design(
        "module leaf #(parameter N=1)(); endmodule
module receiver; leaf u(); endmodule
module writer; defparam receiver.u.N=7; endmodule",
    );
    assert!(plan.diagnostics.is_empty(), "{}", plan.render_diagnostics());
    assert_eq!(decimal(&plan, "receiver.u", "N"), "7");
}

#[test]
fn a_defparam_distinguishes_instances_from_nested_declarations() {
    let plan = design(concat!(
        "module top;\n",
        "  local_leaf u(), v();\n",
        "  module local_leaf #(parameter P = 1); endmodule\n",
        "  module with_ports(input a); parameter P = 1; endmodule\n",
        "  interface bus; parameter P = 1; endinterface\n",
        "  program p #(parameter P = 1); endprogram\n",
        "  program q #(parameter P = 1); endprogram q i();\n",
        "  if (1) begin : g bus b(); end\n",
        "  defparam u.P = 2, top.v.P = 2, g.b.P = 2;\n",
        "  defparam p.P = 2, i.P = 2, q.P = 2;\n",
        "  defparam local_leaf.P = 2, with_ports.P = 2, bus.P = 2;\n",
        "endmodule\n",
    ));
    let rendered = plan.render_diagnostics();
    for path in ["top.u", "top.v", "top.g.b"] {
        assert_eq!(decimal(&plan, path, "P"), "2");
    }
    assert_eq!(
        rendered
            .matches("a defparam through an instance of a nested declaration")
            .count(),
        2,
        "{rendered}"
    );
    for name in ["local_leaf", "with_ports", "bus", "q"] {
        assert!(
            rendered.contains(&format!("no instance named `{name}.P`")),
            "{rendered}"
        );
    }
    assert_eq!(plan.diagnostics.len(), 6, "{rendered}");
}

#[test]
fn a_defparam_stops_at_a_nested_program_even_after_an_incomplete_upward_match() {
    // The instance named receiver has no p. The root of that name does.
    let plan = design(
        "module receiver; program p; parameter P=1; endprogram endmodule
         module writer; defparam receiver.p.P=7; endmodule
         module top; writer receiver(); endmodule",
    );
    let rendered = plan.render_diagnostics();
    assert_eq!(plan.diagnostics.len(), 1, "{rendered}");
    assert_eq!(plan.diagnostics[0].code, Code::Unsupported, "{rendered}");
    assert!(
        rendered.contains("a defparam through an instance of a nested declaration"),
        "{rendered}"
    );
}

#[test]
fn only_an_instantiation_of_the_same_declaration_suppresses_an_implicit_instance() {
    // Sibling bodies can instantiate an enclosing declaration or hide it
    // with a declaration of their own.
    let plan = design(concat!(
        "module top;\n",
        "  module a; explicit_leaf u(); endmodule\n",
        "  module b; implicit_leaf v(); module implicit_leaf; endmodule endmodule\n",
        "  module explicit_leaf #(parameter P = 1); endmodule\n",
        "  module implicit_leaf #(parameter P = 1); endmodule\n",
        "  defparam explicit_leaf.P = 2, implicit_leaf.P = 3;\n",
        "endmodule\n",
    ));
    let rendered = plan.render_diagnostics();
    assert_eq!(plan.diagnostics.len(), 1, "{rendered}");
    assert!(
        rendered.contains("no instance named `explicit_leaf.P`"),
        "{rendered}"
    );
    assert_eq!(decimal(&plan, "top.a.u", "P"), "1");
    assert_eq!(decimal(&plan, "top.implicit_leaf", "P"), "3");
    assert!(plan.find("top.b.v").is_some());
}

#[test]
fn only_active_instances_suppress_an_implicit_nested_module_in_their_parent() {
    let plan = design(concat!(
        "module mid #(parameter ON=0);\n",
        "  module inner #(parameter W=1); endmodule\n",
        "  if (ON) begin : g inner i(); end\n",
        "endmodule\n",
        "module top; mid a(); mid #(1) b();\n",
        "  defparam a.inner.W=7, b.inner.W=8, b.g.i.W=9;\n",
        "endmodule\n",
    ));
    let rendered = plan.render_diagnostics();
    assert_eq!(plan.diagnostics.len(), 1, "{rendered}");
    assert_eq!(decimal(&plan, "top.a.inner", "W"), "7");
    assert_eq!(decimal(&plan, "top.b.g.i", "W"), "9");
    assert!(
        rendered.contains("no instance named `b.inner.W`"),
        "{rendered}"
    );
}

#[test]
fn many_defparams_through_nested_instances_are_all_applied() {
    let mut source = String::from("module top; module local_leaf #(parameter P = 1); endmodule\n");
    for i in 0..1024 {
        source.push_str(&format!("local_leaf u{i}();\n"));
    }
    for i in 0..1024 {
        source.push_str(&format!("defparam u{i}.P = 7;\n"));
    }
    source.push_str("endmodule\n");
    let plan = design(&source);
    assert!(plan.diagnostics.is_empty(), "{}", plan.render_diagnostics());
    for i in 0..1024 {
        assert_eq!(decimal(&plan, &format!("top.u{i}"), "P"), "7");
    }
}

#[test]
fn an_empty_named_override_leaves_the_default_or_defparam_as_the_value_source() {
    let design = design(concat!(
        "module leaf #(parameter N = 3); endmodule\n",
        "module top; leaf #(.N()) a(), b(); defparam b.N = 7; endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (path, value, origin) in [
        ("top.a", "3", Origin::Default),
        ("top.b", "7", Origin::Defparam),
    ] {
        assert_eq!(decimal(&design, path, "N"), value);
        let scope = design.find(path).unwrap();
        assert_eq!(design.parameter(scope, "N").unwrap().origin, origin);
    }
}

/// A parameter value assignment nested in an override, the `#(8)` of the
/// class type in `.T(C#(8))` or of the class scope in `C#(8)::P`, gives its
/// values to the class it specializes (IEEE 1800-2017 §8.25). The overrides
/// of the instance are the values of its own list (§23.10), so a nested
/// value is not a second override, not one too many and not a parameter
/// the module lacks, and it takes the place of no later override.
#[test]
fn a_parameter_value_nested_in_an_override_is_no_override_of_the_instance() {
    const DECLARED: &str = concat!(
        "class C #(parameter int N = 4, parameter int M = 2);\n",
        "  localparam int P = N;\n",
        "  typedef logic [N-1:0] TD;\n",
        "endclass\n",
        "class Outer;\n",
        "  class Inner #(type T = int);\n",
        "    typedef T TD;\n",
        "  endclass\n",
        "endclass\n",
        "module leaf #(parameter type T = int) ();\n",
        "endmodule\n",
        "module val #(parameter int W = 1) ();\n",
        "endmodule\n",
        "module two #(parameter type T = int, parameter int W = 1) ();\n",
        "endmodule\n",
    );
    // The three reports of an override the module cannot take, as rendered.
    let reports = |design: &Plan| -> Vec<String> {
        design
            .render_diagnostics()
            .lines()
            .filter(|line| {
                [
                    "is overridden twice",
                    "too many parameter overrides",
                    "no parameter named",
                ]
                .iter()
                .any(|report| line.contains(report))
            })
            .map(str::to_owned)
            .collect()
    };

    let nested = design(&format!(
        "{DECLARED}{}",
        concat!(
            "module top;\n",
            "  leaf #(.T(C#(8))) c ();\n",
            "  leaf #(C#(8)) d ();\n",
            "  leaf #(.T(C#(.N(8)))) e ();\n",
            "  leaf #(.T(C#(8, 9))) f ();\n",
            "  leaf #(.T(C#(8)::TD)) g ();\n",
            "  val #(.W(C#(8)::P)) h ();\n",
            "  val #(C#(8)::P) i ();\n",
            "  leaf #(.T(Outer::Inner#(byte)::TD)) u ();\n",
            "  leaf #(.T(C#(C#(8)::P, 9))) n ();\n",
            "  two #(C#(8, 9), 5) p ();\n",
            "  two #(.T(C#(.N(8), .M(9))), .W(6)) q ();\n",
            "endmodule\n",
        )
    ));
    let misread = reports(&nested);
    assert!(misread.is_empty(), "{misread:#?}");
    // The override written after a specialized class is the one its own
    // place or name gives it: `8` and `9` are values of `C`.
    assert_eq!(decimal(&nested, "top.p", "W"), "5");
    assert_eq!(decimal(&nested, "top.q", "W"), "6");

    // What the instance itself writes twice, once too often or for a name
    // the module does not declare is reported where it is written.
    let written = design(&format!(
        "{DECLARED}{}",
        concat!(
            "module top;\n",
            "  leaf #(.T(C#(8)), .T(C#(9))) a ();\n",
            "  leaf #(C#(8), C#(9)) b ();\n",
            "  leaf #(.Z(C#(.N(8)))) c ();\n",
            "endmodule\n",
        )
    ));
    assert_eq!(
        reports(&written),
        [
            "top.sv:17:21: error: the parameter `T` is overridden twice",
            "top.sv:18:17: error: too many parameter overrides: `leaf` takes at most 1",
            "top.sv:19:10: error: no parameter named `Z` in `leaf`",
        ]
    );
}

#[test]
fn an_escaped_instance_name_is_found_by_its_path() {
    let design = design(concat!(
        "module leaf; parameter V = 0; endmodule\n",
        "module top; leaf \\a.b (); leaf plain(); defparam \\a.b .V = 4; endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for scope in design.scopes() {
        assert_eq!(
            design.find(&design.path(scope)),
            Some(scope),
            "{}",
            design.path(scope)
        );
    }
    assert_eq!(design.scopes().count(), 3);
    assert_eq!(decimal(&design, "top.\\a.b ", "V"), "4");
    assert_eq!(decimal(&design, "top.plain", "V"), "0");
}

#[test]
fn a_name_declared_twice_is_reported_and_not_elaborated_twice() {
    let design = design(concat!(
        "module leaf; endmodule\n",
        "module twice; parameter P = 1; parameter P = 2; endmodule\n",
        "module ported #(parameter Q = 1, parameter Q = 2); endmodule\n",
        "module mixed #(parameter R = 1); parameter R = 2; endmodule\n",
        "module top; leaf u(); leaf u(); endmodule\n",
    ));
    let rendered = design.render_diagnostics();
    for expected in [
        "top.sv:2:42: error: the parameter `P` is declared twice in `twice`",
        "top.sv:3:44: error: the parameter `Q` is declared twice in `ported`",
        "top.sv:4:44: error: the parameter `R` is declared twice in `mixed`",
        "top.sv:5:28: error: `u` is declared twice in the scope `top`",
    ] {
        assert!(rendered.contains(expected), "{expected}\n{rendered}");
    }
    assert_eq!(rendered.lines().count(), 4, "{rendered}");
    let top = design.find("top").unwrap();
    assert_eq!(design.scopes[top].children.len(), 1);
}

#[test]
fn a_scope_a_diagnostic_names_is_its_path_from_the_root() {
    let design = design(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  for (genvar i = 0; i < 2; i++) begin : blk\n",
        "    leaf u(); leaf u();\n",
        "    defparam ghost.A = 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    let rendered = design.render_diagnostics();
    for (line, column, message, scope) in [
        (4, 20, "`u` is declared twice", "top.blk[0]"),
        (4, 20, "`u` is declared twice", "top.blk[1]"),
        (5, 14, "no instance named `ghost.A`", "top.blk[0]"),
        (5, 14, "no instance named `ghost.A`", "top.blk[1]"),
    ] {
        let expected = format!("top.sv:{line}:{column}: error: {message} in the scope `{scope}`");
        assert!(
            rendered.contains(&expected),
            "missing `{expected}` in:\n{rendered}"
        );
    }
    assert_eq!(rendered.lines().count(), 4, "{rendered}");
    for scope in ["top.blk[0]", "top.blk[1]"] {
        assert_eq!(design.path(design.find(scope).unwrap()), scope);
    }
}

#[test]
fn bind_and_config_report_where_they_stand_beside_a_clocking_block() {
    let source = concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  bind top leaf bound();\n",
        "  clocking cb @(posedge clk); endclocking\n",
        "endmodule\n",
        "config cfg; design work.top; endconfig\n",
    );
    let rendered = design(source).render_diagnostics();
    for expected in [
        "top.sv:3:3: error: not supported yet: a bind directive",
        "top.sv:6:1: error: not supported yet: a configuration",
    ] {
        assert!(rendered.contains(expected), "{expected}\n{rendered}");
    }
    assert_eq!(rendered.lines().count(), 2, "{rendered}");

    // The clocking block between them is held rather than reported.
    let files = vec![SourceFile::new("top.sv", parse_systemverilog(source))];
    let elaborated = crate::elab::elaborate(files, None);
    let design = &elaborated.design;
    let Some(Found::Instance(top)) = design.find("top") else {
        panic!("`top` is not an instance");
    };
    let names: Vec<_> = design
        .clocking_blocks_of(top)
        .map(|id| design.clocking_block(id).name.as_deref())
        .collect();
    assert_eq!(names, [Some("cb")]);
}

#[test]
fn declared_signing_two_state_types_and_unsized_literals_set_parameter_values() {
    let design = design(concat!(
        "module top;\n",
        "  localparam int unsigned A = -1;\n",
        "  localparam byte unsigned B = -1;\n",
        "  localparam signed C = 4'hF;\n",
        "  localparam bit [3:0] D = 4'bz1x1;\n",
        "  localparam logic [3:0] E = 4'bz1x1;\n",
        "  localparam F = int'(8'hFF);\n",
        "  localparam G = $clog2(-1);\n",
        "  localparam H = (4'b000? === 4'b000z);\n",
        "  localparam unsigned I = -1;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, expected) in [
        ("A", "4294967295"),
        ("B", "255"),
        ("C", "-1"),
        ("D", "5"),
        ("E", "X"),
        ("F", "255"),
        ("G", "32"),
        ("H", "1"),
        ("I", "4294967295"),
    ] {
        assert_eq!(decimal(&design, "top", name), expected, "{name}");
    }
}

#[test]
fn header_parameter_continuations_inherit_type_and_localparam_status() {
    let design = design(concat!(
        "module leaf #(parameter logic [3:0] A = 4'hf, B = 8'hff,\n",
        "              parameter int unsigned C = -1, D = -1,\n",
        "              localparam E = 1, F = 2, parameter G = 3);\n",
        "endmodule\n",
        "module top;\n",
        "  leaf #(.F(9), .G(4)) u();\n",
        "  defparam u.F = 10;\n",
        "  leaf #(1, 2, 3, 4, 5) v();\n",
        "endmodule\n",
    ));
    assert_eq!(decimal(&design, "top.u", "B"), "15");
    assert_eq!(decimal(&design, "top.u", "D"), "4294967295");
    assert_eq!(decimal(&design, "top.u", "F"), "2");
    assert_eq!(decimal(&design, "top.u", "G"), "4");
    assert_eq!(decimal(&design, "top.v", "F"), "2");
    assert_eq!(decimal(&design, "top.v", "G"), "5");
    assert_eq!(
        design.diagnostics.len(),
        2,
        "{}",
        design.render_diagnostics()
    );
    for diagnostic in &design.diagnostics {
        assert!(diagnostic.message.contains("`F` is a localparam"));
    }
}

#[test]
fn escaped_identifiers_and_indices_remain_distinct_in_paths_and_defparams() {
    let design = design(
        r"
module leaf;
    parameter V = 1, \p.q  = 2;
endmodule
module branch; leaf b(); endmodule
module top;
    branch \a.x ();
    leaf \a.x.b ();
    defparam \a.x.b .V = 7;
    defparam \a.x .b.\p.q  = 8;
    leaf \a.b [1:0]();
    leaf \a.b[1] ();
    defparam \a.b [1].V = 9;
    defparam \a.b[1] .\p.q  = 10;
    for (genvar i = 0; i < 1; i++) begin : \g.x
        leaf u();
    end
    defparam \g.x [0].u.V = 11;
endmodule
",
    );
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (path, parameter, value) in [
        (r"top.\a.x .b", "V", "1"),
        (r"top.\a.x.b ", "V", "7"),
        (r"top.\a.x .b", r"\p.q", "8"),
        (r"top.\a.b [0]", "V", "1"),
        (r"top.\a.b [1]", "V", "9"),
        (r"top.\a.b[1] ", "V", "1"),
        (r"top.\a.b[1] ", r"\p.q", "10"),
        (r"top.\g.x [0].u", "V", "11"),
    ] {
        assert_eq!(
            decimal(&design, path, parameter),
            value,
            "{path}.{parameter}"
        );
    }
    for id in design.scopes() {
        let path = design.path(id);
        assert_eq!(design.find(&path), Some(id), "{path}");
    }
}

#[test]
fn duplicate_generate_declarations_are_reported_once_per_conflicting_construct() {
    let design = design(concat!(
        "module top;\n",
        "  if (1) begin : g end else begin : g end\n",
        "  if (1) begin : g end\n",
        "  case (2) 1: begin : c end 2: begin : c end endcase\n",
        "  for (genvar i = 0; i < 2; i++) begin : loop_g end\n",
        "  for (genvar j = 1; j < 2; j++) begin : loop_g end\n",
        "  for (genvar k = 2; k < 3; k++) begin : loop_g end\n",
        "endmodule\n",
    ));
    assert_eq!(
        paths(&design),
        ["top", "top.g", "top.c", "top.loop_g[0]", "top.loop_g[1]"]
    );
    assert_eq!(
        design.diagnostics.len(),
        3,
        "{}",
        design.render_diagnostics()
    );
    let diagnostics = design.render_diagnostics();
    for (line, name) in [(3, "g"), (6, "loop_g"), (7, "loop_g")] {
        assert!(
            diagnostics.contains(&format!(
                "top.sv:{line}:3: error: `{name}` is declared twice"
            )),
            "{diagnostics}"
        );
    }
}

#[test]
fn generate_case_matches_strings_and_nested_probes_see_the_loop_index() {
    let design = design(concat!(
        "module top;\n",
        "  localparam MODE = \"fast\";\n",
        "  localparam string TYPED = \"fast\";\n",
        "  case (TYPED) \"fast\": begin : typed_selector end endcase\n",
        "  case (\"fast\") TYPED: begin : typed_item end endcase\n",
        "  case (MODE)\n",
        "    \"slow\", \"fast\": begin : chosen\n",
        "      for (genvar i = 0; i < 2; i++) begin : g\n",
        "        if (1) begin : sub initial $display(\"%m %0d\", i); end\n",
        "      end\n",
        "    end\n",
        "    default: begin : unused end\n",
        "  endcase\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert!(design.find("top.unused").is_none());
    assert!(design.find("top.typed_selector").is_some());
    assert!(design.find("top.typed_item").is_some());
    assert_eq!(
        design.probe_lines().unwrap(),
        ["top.chosen.g[0].sub 0", "top.chosen.g[1].sub 1"]
    );
}

#[test]
fn generate_case_treats_unknown_bits_as_a_nonmatch_in_a_string_comparison() {
    let design = design(
        r#"
        module top;
          localparam string S = "AB";
          localparam P = 16'hzz42;
          case (S)
            16'hxx42: begin : unknown_item initial $display("%m"); end
            "AB": begin : matching_string initial $display("%m"); end
          endcase
          case (P)
            S: begin : string_item initial $display("%m"); end
            16'hzz42: begin : matching_integral initial $display("%m"); end
          endcase
        endmodule
    "#,
    );
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(
        design.probe_lines().unwrap(),
        ["top.matching_string", "top.matching_integral"]
    );
}

/// A probe reads a select of a two-state parameter as `0` outside the range
/// and at an unknown index, and an element of a two-state array read out of
/// range as `0`; a four-state parameter reads `x` (IEEE 1800-2017 §11.5.1).
#[test]
fn a_probe_reads_a_select_of_a_two_state_parameter_as_zero_outside_its_range() {
    let design = design(concat!(
        "module top;\n",
        "  localparam bit [7:0] BB = 8'hA5;\n",
        "  localparam logic [7:0] LL = 8'hA5;\n",
        "  localparam int A[2] = '{1, 2};\n",
        "  initial $display(\"%m %0d %0d %0d %0d %0d %0d\", BB[9], BB[2'bxx], A[2], LL[9], LL[2'bxx], A[1]);\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(design.probe_lines().unwrap(), ["top 0 0 0 x x 2"]);
}

/// An indexed part select of a constant, `[base+:width]` and `[base-:width]`,
/// reads the `width` indices from `base` upward or downward as the part
/// select that names them in the declared direction, of a vector declared
/// descending, ascending or across zero. Outside the declared range, and at
/// every index of a base with an `x` or a `z`, it reads the default of the
/// base's bits (IEEE 1364-2005 §5.2.1; IEEE 1800-2017 §11.5.1). The bits are
/// the ones Icarus Verilog 13.0 prints for each select of a four-state
/// constant and for each select inside the range of a two-state one.
#[test]
fn an_indexed_part_select_of_a_constant_reads_from_its_base_in_either_direction() {
    let design = design(concat!(
        "module top;\n",
        "  localparam [15:0] P = 16'hABCD;\n",
        "  localparam [1:4] ASC = 4'b1010;\n",
        "  localparam [1:-2] NEG = 4'b0010;\n",
        "  localparam [7:0] U = 8'b0000_1x00;\n",
        "  localparam bit [7:0] T = 8'hA5;\n",
        "  localparam logic [7:0] L = 8'hA5;\n",
        "  localparam UP = P[9+:6], DOWN = P[9-:6];\n",
        "  localparam AUP = ASC[2+:2], ADOWN = ASC[3-:2], AOUT = ASC[0+:2];\n",
        "  localparam NUP = NEG[-1+:2], NDOWN = NEG[1-:3];\n",
        "  localparam SUM = P[1+1+:2+2], SIGNED = P[32'sd7-:2], ONE = P[3+:1];\n",
        "  localparam ABOVE = P[12+:8], BELOW = P[1-:4], NEGATIVE = P[-2+:4];\n",
        "  localparam UNKNOWN = P[2'bx+:2], TRISTATE = P[1'bz-:4], USEL = U[1+:4];\n",
        "  localparam TWO_UP = T[2+:4], TWO_DOWN = T[3-:4], TWO_BELOW = T[0-:3];\n",
        "  localparam FOUR_BELOW = L[0-:3];\n",
        "  initial $display(\"%m %0d %0d %0d %0d %0d\", P[15-:8], T[7-:4], P[9+:6], ASC[2+:2], NEG[1-:3]);\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, expected) in [
        ("UP", "010101"),
        ("DOWN", "111100"),
        ("AUP", "01"),
        ("ADOWN", "01"),
        ("AOUT", "x1"),
        ("NUP", "01"),
        ("NDOWN", "001"),
        ("SUM", "0011"),
        ("SIGNED", "11"),
        ("ONE", "1"),
        ("ABOVE", "xxxx1010"),
        ("BELOW", "01xx"),
        ("NEGATIVE", "01xx"),
        ("UNKNOWN", "xx"),
        ("TRISTATE", "xxxx"),
        ("USEL", "01x0"),
        ("TWO_UP", "1001"),
        ("TWO_DOWN", "0101"),
        ("TWO_BELOW", "100"),
        ("FOUR_BELOW", "1xx"),
    ] {
        assert_eq!(binary(&design, "top", name), expected, "{name}");
    }
    // A process reads the same select through the design.
    assert_eq!(design.probe_lines().unwrap(), ["top 171 10 21 1 1"]);
}

#[test]
fn an_indexed_part_select_uses_wide_integer_operands() {
    let design = design(concat!(
        "module top;\n",
        "  localparam [3:0] P = 4'b1010;\n",
        "  localparam [1:-2] NEG = 4'b0010;\n",
        "  localparam BASE = P[256'd1+:2], WIDTH = P[1+:256'd2];\n",
        "  localparam SIGNED = NEG[-193'sd1+:129'sd2];\n",
        "  localparam OUTSIDE = P[256'h100000000000000000000000000000001+:2];\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, expected) in [
        ("BASE", "01"),
        ("WIDTH", "01"),
        ("SIGNED", "01"),
        ("OUTSIDE", "xx"),
    ] {
        assert_eq!(binary(&design, "top", name), expected, "{name}");
    }
}

#[test]
fn an_indexed_part_select_packs_string_literals_in_its_base_and_width() {
    let source = r#"module top;
        localparam [71:0] MASK = {5'b0, 2'b10, {65{1'b1}}};
        localparam BASE = MASK["A"+:2], WIDTH = MASK[0+:"A"];
        localparam NEXT = MASK[(("A")+1)+:2], PAIR = MASK[0+:(("A")-63)];
        localparam [16'h4142:16'h4141] LETTERS = 2'b10;
        localparam MULTIBYTE = LETTERS[("AB")-:2];
        endmodule"#;
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let design = elaborate(vec![SourceFile::new("top.v", language.parse(source))], None);
        assert!(
            design.diagnostics.is_empty(),
            "{}",
            design.render_diagnostics()
        );
        assert_eq!(binary(&design, "top", "BASE"), "10");
        assert_eq!(binary(&design, "top", "WIDTH"), "1".repeat(65));
        assert_eq!(binary(&design, "top", "MULTIBYTE"), "10");
        assert_eq!(binary(&design, "top", "NEXT"), "01");
        assert_eq!(binary(&design, "top", "PAIR"), "11");
    }
}

#[test]
fn an_indexed_part_select_reads_a_named_character_constant() {
    let source = r#"module top;
        localparam C = "A";
        localparam [71:0] MASK = {5'b0, 2'b10, {65{1'b1}}};
        localparam BASE = MASK[C+:2], WIDTH = MASK[0+:C];
        localparam BYTEVAL = C[0+:8];
        localparam NEXT = MASK[(C + 1)+:2];
        endmodule"#;
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let files = vec![SourceFile::new("top.v", language.parse(source))];
        let design = elaborate(files, None);
        assert!(
            design.diagnostics.is_empty(),
            "{}",
            design.render_diagnostics()
        );
        assert_eq!(binary(&design, "top", "BASE"), "10");
        assert_eq!(binary(&design, "top", "WIDTH"), "1".repeat(65));
        assert_eq!(binary(&design, "top", "BYTEVAL"), "01000001");
        assert_eq!(binary(&design, "top", "NEXT"), "01");
    }
}

#[test]
fn an_indexed_part_select_reads_bytes_from_a_string_parameter() {
    let design = design(
        r#"module top;
        localparam string S = "AB";
        localparam [0:127] P = {65'd0, 3'b101, 60'd0};
        localparam X = P[S[0]+:2], Y = P[S[1]+:2];
        localparam MISSING = S[2], WIDE_INDEX = S[256'd1];
        localparam ALIAS = 1 ? "AB" : S;
        localparam BY_WIDTH = P[65+:(ALIAS[1] - 64)];
        if (X == 2'b10) begin : first end
        if (Y == 2'b01) begin : second end
        endmodule"#,
    );
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert!(design.find("top.first").is_some());
    assert!(design.find("top.second").is_some());
    assert_eq!(binary(&design, "top", "MISSING"), "00000000");
    assert_eq!(binary(&design, "top", "WIDE_INDEX"), "01000010");
    assert_eq!(binary(&design, "top", "BY_WIDTH"), "10");
}

#[test]
fn an_indexed_part_select_uses_the_nonzero_bytes_of_a_string() {
    let design = design(
        r#"module top;
        localparam string S = "other";
        localparam string DIRECT = "A\000B";
        localparam string LEFT = 1 ? "A\000B" : S;
        localparam RIGHT = 0 ? S : "A\000B";
        localparam CAST = string'("A\000B");
        localparam [0:127] P = {66'd0, 2'b11, 60'd0};
        localparam X = P[DIRECT[1]+:2], Y = P[LEFT[1]+:2];
        localparam Z = P[RIGHT[1]+:2], W = P[CAST[1]+:2];
        if (X == 2'b11 && Y == 2'b11 && Z == 2'b11 && W == 2'b11) begin : selected end
        parameter type Word = logic [23:0];
        localparam PACKED_LITERAL = "A\000B", PACKED_CAST = Word'("A\000B");
        localparam PACKED_CHOICE = 1 ? "A\000B" : "AB";
        endmodule"#,
    );
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for name in ["DIRECT", "LEFT", "RIGHT", "CAST"] {
        assert_eq!(decimal(&design, "top", name), "AB", "{name}");
    }
    assert!(design.find("top.selected").is_some());
    for name in ["PACKED_LITERAL", "PACKED_CAST", "PACKED_CHOICE"] {
        assert_eq!(
            binary(&design, "top", name),
            "010000010000000001000010",
            "{name}"
        );
    }
}

#[test]
fn a_conditional_with_a_string_arm_indexes_bytes_whichever_arm_is_chosen() {
    let design = design(
        r#"module leaf; endmodule
        module top;
        localparam string S = "AB";
        localparam T = 1 ? {"A","B"} : S;
        localparam U = 0 ? {"A","B"} : S;
        localparam V = 1 ? S : {"A","B"};
        localparam W = 0 ? S : {"A","B"};
        localparam Q = 1 ? "AB" : S;
        localparam [0:127] P = {66'd0, 2'b11, 60'd0};
        localparam A = P[T[1]+:2], B = P[U[1]+:2], C = P[V[1]+:2];
        localparam D = P[W[1]+:2], E = P[Q[1]+:2];
        if (A == 2'b11 && B == 2'b11 && C == 2'b11 && D == 2'b11 && E == 2'b11)
          begin : equal leaf ok(); end
        else begin : different leaf bad(); end
        endmodule"#,
    );
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert!(design.find("top.equal").is_some());
    for name in ["T", "U", "V", "W", "Q"] {
        assert_eq!(decimal(&design, "top", name), "AB", "{name}");
    }
}

#[test]
fn an_indexed_part_select_keeps_its_width_at_overflowing_endpoints() {
    let design = design(concat!(
        "module top;\n",
        "  localparam [3:0] P = 4'b1010;\n",
        "  localparam MAXIMUM = 128'sh7fffffffffffffffffffffffffffffff;\n",
        "  localparam MINIMUM = 128'sh80000000000000000000000000000000;\n",
        "  localparam [MAXIMUM:MAXIMUM - 128'sd1] HIGH_EDGE = 2'b10;\n",
        "  localparam [MINIMUM:MINIMUM + 128'sd1] LOW_EDGE = 2'b10;\n",
        "  localparam UP = P[MAXIMUM+:4], DOWN = P[MINIMUM-:4];\n",
        "  localparam OVERLAP_UP = HIGH_EDGE[MAXIMUM+:4];\n",
        "  localparam OVERLAP_DOWN = LOW_EDGE[MINIMUM-:4];\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(binary(&design, "top", "UP"), "xxxx");
    assert_eq!(binary(&design, "top", "DOWN"), "xxxx");
    assert_eq!(binary(&design, "top", "OVERLAP_UP"), "xxx1");
    assert_eq!(binary(&design, "top", "OVERLAP_DOWN"), "xxx1");
}

#[test]
fn multidimensional_packed_parameters_keep_their_dimensions_and_state() {
    let design = design(concat!(
        "module top;\n",
        "  localparam logic [1:0][3:0] P = 8'ha5;\n",
        "  localparam bit [0:1][3:0] Q = 8'bx1z0_0011;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    assert_eq!(binary(&design, "top", "P"), "10100101");
    assert_eq!(binary(&design, "top", "Q"), "01000011");
    let top = design.find("top").unwrap();
    for (name, outer) in [("P", Range::new(1, 0)), ("Q", Range::new(0, 1))] {
        match &design.parameter(top, name).unwrap().ty {
            super::param::ResolvedType::Integral { vector, width: 8 } => {
                assert_eq!(vector.dims, [outer, Range::new(3, 0)], "{name}");
            }
            other => panic!("{name}: {other:?}"),
        }
    }
}

#[test]
fn integral_casts_use_context_and_clog2_uses_the_full_unsigned_vector() {
    let design = design(concat!(
        "module top;\n",
        "  localparam CARRY = int'(8'd255 + 8'd1);\n",
        "  localparam ROUND = int'(1.75), NEG = int'(-1.75);\n",
        "  localparam BYTE = byte'(8'b10xz0101), INTEGER = integer'(8'b10xz0101);\n",
        "  localparam WIDE = $clog2(128'hffff_ffff_ffff_ffff_ffff_ffff_ffff_ffff);\n",
        "  localparam POWER = $clog2(256'h1 << 200);\n",
        "  localparam ABOVE = $clog2((256'h1 << 200) | 1);\n",
        "  localparam ZERO = $clog2(256'h0), UNKNOWN = $clog2(128'hx);\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (parameter, value) in [
        ("CARRY", "256"),
        ("ROUND", "2"),
        ("NEG", "-2"),
        ("BYTE", "-123"),
        ("INTEGER", "X"),
        ("WIDE", "128"),
        ("POWER", "200"),
        ("ABOVE", "201"),
        ("ZERO", "0"),
        ("UNKNOWN", "x"),
    ] {
        assert_eq!(decimal(&design, "top", parameter), value, "{parameter}");
    }
}

/// `$clog2` of a real counts the bits of the integer it rounds to, at any
/// magnitude: a real of 2^127 or more does not fit a 128-bit count. The
/// values are what Icarus Verilog 13.0 prints, the reference for a real
/// argument, where Verilator 5.054 gives other values from about 2^32 up.
/// A NaN or an infinity names no integer to count: `x`, as Icarus Verilog
/// 13.0 prints it; Verilator 5.054 prints 0. A negative argument has no
/// value in the standard (IEEE 1364-2005 §17.11): 0, where Icarus Verilog
/// 13.0 prints 32 and Verilator 5.054 prints 32 or 0.
#[test]
fn clog2_of_a_real_counts_the_rounded_integer_beyond_128_bits() {
    let design = design(concat!(
        "module top;\n",
        "  localparam real R = 1e40;\n",
        "  localparam A = $clog2(1e40), B = $clog2(R);\n",
        "  localparam C = $clog2(1e300);\n",
        "  localparam D = $clog2(2.0**127), E = $clog2(2.0**128);\n",
        "  localparam F = $clog2(2.0**1023), G = $clog2(2.0**65);\n",
        "  localparam H = $clog2(2.5), I = $clog2(0.5), J = $clog2(-0.4);\n",
        "  localparam K = $clog2(4503599627370497.0), L = $clog2(4503599627370496.0);\n",
        "  localparam M = $clog2(2.0**128 + 2.0**100);\n",
        "  localparam N = $clog2(1.7976931348623157e308);\n",
        "  localparam O = $clog2(1.0/0.0), P = $clog2(-1.0/0.0), Q = $clog2(0.0/0.0);\n",
        "  localparam S = $clog2(-2.5);\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (parameter, value) in [
        ("A", "133"),
        ("B", "133"),
        ("C", "997"),
        ("D", "127"),
        ("E", "128"),
        ("F", "1023"),
        ("G", "65"),
        ("H", "2"),
        ("I", "0"),
        ("J", "0"),
        ("K", "53"),
        ("L", "52"),
        ("M", "129"),
        ("N", "1024"),
        ("S", "0"),
    ] {
        assert_eq!(decimal(&design, "top", parameter), value, "{parameter}");
    }
    for parameter in ["O", "P", "Q"] {
        assert_eq!(decimal(&design, "top", parameter), "x", "{parameter}");
        assert_eq!(
            binary(&design, "top", parameter),
            "x".repeat(32),
            "{parameter}"
        );
    }
}

/// A real given to an integral parameter is rounded to the nearest
/// integer, away from zero at a half, and written in two's complement
/// (IEEE 1364-2005 §4.8.2, §5.4.1), so a negative value is extended with
/// ones above bit 127 too: `localparam signed [199:0] X = -2.5;` is −3 in
/// 200 bits. The bits are the ones Icarus Verilog 13.0 and Verilator 5.054
/// print with `%h` and `%0d` for the same declarations.
#[test]
fn a_negative_real_is_extended_with_ones_in_a_parameter_wider_than_128_bits() {
    let design = design(concat!(
        "module top;\n",
        "  localparam signed [199:0] X = -2.5;\n",
        "  localparam [199:0] Y = -2.5;\n",
        "  localparam bit signed [199:0] Z = -2.5;\n",
        "  localparam signed [128:0] A = -2.5;\n",
        "  localparam signed [129:0] B = -0.5;\n",
        "  localparam signed [127:0] D = -2.5;\n",
        "  localparam signed [64:0] C = -2.5;\n",
        "  localparam signed [255:0] E = 2.5;\n",
        "  localparam [199:0] F = 2.5;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    // The bit an extension writes and how many of them, then the low bits
    // of 3, or of −3 where the value is negative.
    for (name, extension, count, low) in [
        ("X", '1', 198, "01"),
        ("Y", '1', 198, "01"),
        ("Z", '1', 198, "01"),
        ("A", '1', 127, "01"),
        ("B", '1', 130, ""),
        ("D", '1', 126, "01"),
        ("C", '1', 63, "01"),
        ("E", '0', 254, "11"),
        ("F", '0', 198, "11"),
    ] {
        let expected = extension.to_string().repeat(count) + low;
        assert_eq!(binary(&design, "top", name), expected, "{name}");
    }
    for (name, value) in [
        ("X", "-3"),
        (
            "Y",
            "1606938044258990275541962092341162602522202993782792835301373",
        ),
        ("A", "-3"),
        ("B", "-1"),
        ("E", "3"),
        ("F", "3"),
    ] {
        assert_eq!(decimal(&design, "top", name), value, "{name}");
    }
}

/// A real whose rounded value does not fit in 128 bits keeps that value in
/// a wider parameter, with every bit of the integer it names. The values
/// are what Icarus Verilog 13.0 and Verilator 5.054 print with `%0d` and
/// `%h`, except `P` and `Q`, exactly ±2^127, which only Verilator 5.054
/// gives. A narrower parameter keeps the low bits, which are zeros for a
/// real this large. The rounding is exact for an integer of 53 bits too:
/// `2^52 + 1` stays odd, as both references print it.
#[test]
fn a_real_beyond_128_bits_keeps_its_value_in_a_wider_parameter() {
    let design = design(concat!(
        "module top;\n",
        "  localparam signed [199:0] P = -2.0**127;\n",
        "  localparam signed [199:0] Q = 2.0**127;\n",
        "  localparam signed [199:0] S = 1e40;\n",
        "  localparam signed [199:0] T = -1e40;\n",
        "  localparam signed [199:0] J = -(2.0**128);\n",
        "  localparam [199:0] K = 2.0**128;\n",
        "  localparam [39:0] N = 1e40;\n",
        "  localparam integer O = 1e40;\n",
        "  localparam signed [255:0] V = 2.0**200 + 2.0**150;\n",
        "  localparam signed [255:0] W = -(2.0**200 + 2.0**150);\n",
        "  localparam [199:0] TB = 2.0**200 + 2.0**148;\n",
        "  localparam signed [199:0] SB = -(2.0**200 + 2.0**148);\n",
        "  localparam [159:0] R = -(2.0**200 + 2.0**148);\n",
        "  localparam signed [199:0] ODD = 4503599627370497.0;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, value) in [
        ("P", "-170141183460469231731687303715884105728"),
        ("Q", "170141183460469231731687303715884105728"),
        ("S", "10000000000000000303786028427003666890752"),
        ("T", "-10000000000000000303786028427003666890752"),
        ("J", "-340282366920938463463374607431768211456"),
        ("K", "340282366920938463463374607431768211456"),
        ("N", "0"),
        ("O", "0"),
        ("ODD", "4503599627370497"),
    ] {
        assert_eq!(decimal(&design, "top", name), value, "{name}");
    }
    for (name, bits) in [
        ("P", "1".repeat(73) + &"0".repeat(127)),
        ("Q", "0".repeat(72) + "1" + &"0".repeat(127)),
        (
            "V",
            "0".repeat(55) + "1" + &"0".repeat(49) + "1" + &"0".repeat(150),
        ),
        (
            "W",
            "1".repeat(55) + "0" + &"1".repeat(50) + &"0".repeat(150),
        ),
        ("TB", "0".repeat(51) + "1" + &"0".repeat(148)),
        ("SB", "1".repeat(52) + &"0".repeat(148)),
        ("R", "1".repeat(12) + &"0".repeat(148)),
    ] {
        assert_eq!(binary(&design, "top", name), bits, "{name}");
    }
}

/// A real that is a NaN or an infinity names no integer: every bit of a
/// four-state parameter is `x`, as Icarus Verilog 13.0 prints it, and of a
/// two-state parameter `0`, as Verilator 5.054 prints a two-state one.
#[test]
fn a_nan_or_an_infinity_is_unknown_in_an_integer_parameter() {
    let design = design(concat!(
        "module top;\n",
        "  localparam signed [199:0] PI = 1.0/0.0;\n",
        "  localparam signed [199:0] NI = -1.0/0.0;\n",
        "  localparam [199:0] PN = 0.0/0.0;\n",
        "  localparam [8:0] SHORT = 1.0/0.0;\n",
        "  localparam bit signed [199:0] T = 1.0/0.0;\n",
        "  localparam bit [7:0] U = 0.0/0.0;\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, width) in [("PI", 200), ("NI", 200), ("PN", 200), ("SHORT", 9)] {
        assert_eq!(binary(&design, "top", name), "x".repeat(width), "{name}");
        assert_eq!(decimal(&design, "top", name), "x", "{name}");
    }
    for (name, width) in [("T", 200), ("U", 8)] {
        assert_eq!(binary(&design, "top", name), "0".repeat(width), "{name}");
        assert_eq!(decimal(&design, "top", name), "0", "{name}");
    }
}

/// The element, bits, signing and state of an integral parameter type
/// that has no packed range.
fn integral(
    ty: &super::param::ResolvedType,
) -> (crate::design::Element, u32, iapyx_value::Sign, bool) {
    match ty {
        super::param::ResolvedType::Integral { width, vector } if vector.dims.is_empty() => (
            super::param::design_element(vector.element),
            *width,
            vector.sign,
            vector.element.is_two_state(),
        ),
        other => panic!("not an integral type without a range: {other:?}"),
    }
}

#[test]
fn each_integer_type_keyword_gives_its_width_signing_and_state_to_parameters_and_casts() {
    use crate::design::Element;
    use iapyx_value::Sign;

    // An integer type keyword with the element it names, its bits, whether a
    // declaration signs it unless it says otherwise, and whether it holds
    // `x` or `z` (IEEE 1800 §6.3). `reg` is `logic`.
    for (keyword, element, width, signed, two_state) in [
        ("bit", Element::Bit, 1, false, true),
        ("logic", Element::Logic, 1, false, false),
        ("reg", Element::Logic, 1, false, false),
        ("byte", Element::Byte, 8, true, true),
        ("shortint", Element::ShortInt, 16, true, true),
        ("int", Element::Int, 32, true, true),
        ("longint", Element::LongInt, 64, true, true),
        ("integer", Element::Integer, 32, true, false),
        ("time", Element::Time, 64, false, false),
    ] {
        let sign = |signed: bool| {
            if signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            }
        };
        let other_sign = if signed { "unsigned" } else { "signed" };
        let source = [
            "module top;".to_owned(),
            format!("  localparam {keyword} P = -1;"),
            format!("  localparam {keyword} {other_sign} O = -1;"),
            format!("  localparam {keyword} Z = 'z;"),
            format!("  localparam {keyword} X = 'x;"),
            format!("  localparam C = {keyword}'(-1);"),
            format!("  localparam D = {keyword}'(8'd255 + 8'd1);"),
            format!("  localparam E = {keyword}'('z);"),
            "endmodule".to_owned(),
        ]
        .join("\n");
        let design = design(&source);
        assert!(
            design.diagnostics.is_empty(),
            "{keyword}: {}",
            design.render_diagnostics()
        );
        let scope = design.find("top").unwrap();
        let parameter = |name: &str| design.parameter(scope, name).unwrap();
        // A declared parameter keeps the keyword's element with its bits,
        // its signing and its state.
        for (name, signed) in [("P", signed), ("O", !signed), ("Z", signed), ("X", signed)] {
            assert_eq!(
                integral(&parameter(name).ty),
                (element, width, sign(signed), two_state),
                "{keyword} {name}"
            );
        }
        // `-1` read with the keyword's width and signing.
        let all_ones = (1u128 << width) - 1;
        let minus_one = |signed: bool| {
            if signed {
                "-1".to_owned()
            } else {
                all_ones.to_string()
            }
        };
        // The cast's operand is read in the keyword's width: the carry of
        // `255 + 1` survives only where 256 fits.
        let carried = (256 % (1u128 << width)).to_string();
        // A two-state keyword reads `x` and `z` as 0.
        let unknown = |bit: &str| {
            if two_state {
                "0".to_owned()
            } else {
                bit.to_owned()
            }
        };
        for (name, expected) in [
            ("P", minus_one(signed)),
            ("O", minus_one(!signed)),
            ("C", minus_one(signed)),
            ("D", carried),
            ("Z", unknown("z")),
            ("X", unknown("x")),
            ("E", unknown("z")),
        ] {
            assert_eq!(
                parameter(name).value.format_decimal(),
                expected,
                "{keyword} {name}"
            );
        }
    }
    // A packed range takes its state from the vector type keyword it
    // follows.
    for (keyword, value) in [("bit", "2"), ("logic", "X"), ("reg", "X")] {
        let design = design(&format!(
            "module top; localparam {keyword} [1:0] R = 2'b1x; endmodule\n"
        ));
        assert!(
            design.diagnostics.is_empty(),
            "{keyword}: {}",
            design.render_diagnostics()
        );
        assert_eq!(decimal(&design, "top", "R"), value, "{keyword}");
    }
}

/// A parameter declared `shortreal` keeps its element through resolution
/// (IEEE 1800-2017 §6.3.3, §6.20.2): a scalar, each element of an array and
/// a parameter whose type is a type parameter given `shortreal`, by default
/// and from an override, and its value is rounded to single precision, as a
/// `shortreal` variable's is: once, so an integral value one above the
/// midpoint of two `shortreal` values, 2**54 and 2**54 + 2**31, takes the
/// upper one, where a `real` on the way would drop its low bit and leave the
/// midpoint. A `realtime` parameter keeps its element too, and a `real`
/// parameter's value is not rounded.
#[test]
fn a_shortreal_parameter_keeps_its_element_through_resolution() {
    use super::param::ResolvedType;
    use crate::design::Element;

    let design = design(concat!(
        "module child #(parameter shortreal P[2] = '{1.1, 2.0}, parameter shortreal Q = 1.1)();\n",
        "endmodule\n",
        "module top;\n",
        "  localparam shortreal A[2] = '{1.1, 2.0}, S = 1.1;\n",
        "  parameter type T = shortreal;\n",
        "  localparam T X = 1.1;\n",
        "  localparam real R = 1.1;\n",
        "  localparam realtime RT = 1.1;\n",
        "  localparam shortreal W = 64'h0040_0000_4000_0001;\n",
        "  localparam real RW = 64'h0040_0000_4000_0001;\n",
        "  child d();\n",
        "  child #(.P('{3.3, 4.0}), .Q(2.2)) o();\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    let single = |real: f64| f64::from(real as f32);
    let parameter =
        |path: &str, name: &str| design.parameter(design.find(path).unwrap(), name).unwrap();
    for (path, name, element, value) in [
        ("top", "S", Element::ShortReal, single(1.1)),
        ("top", "X", Element::ShortReal, single(1.1)),
        ("top", "R", Element::Real, 1.1),
        ("top", "RT", Element::RealTime, 1.1),
        ("top", "W", Element::ShortReal, 18_014_400_656_965_632.0),
        ("top", "RW", Element::Real, 18_014_399_583_223_808.0),
        ("top.d", "Q", Element::ShortReal, single(1.1)),
        ("top.o", "Q", Element::ShortReal, single(2.2)),
    ] {
        match parameter(path, name) {
            super::Parameter {
                ty: ResolvedType::Real(found),
                value: Value::Real(found_value),
                ..
            } => assert_eq!((*found, *found_value), (element, value), "{path}.{name}"),
            found => panic!("{path}.{name} is {:?}, not a real parameter", found.ty),
        }
    }
    for (path, name, first, second) in [
        ("top", "A", single(1.1), 2.0),
        ("top.d", "P", single(1.1), 2.0),
        ("top.o", "P", single(3.3), 4.0),
    ] {
        match parameter(path, name) {
            super::Parameter {
                ty: ResolvedType::Array { element, .. },
                value: Value::Array { elements, .. },
                ..
            } => {
                assert!(
                    matches!(**element, ResolvedType::Real(Element::ShortReal)),
                    "{path}.{name}: {element:?}"
                );
                assert_eq!(
                    elements,
                    &[Value::Real(first), Value::Real(second)],
                    "{path}.{name}"
                );
            }
            found => panic!("{path}.{name} is {:?}, not an array of reals", found.ty),
        }
    }
}

#[test]
fn casts_are_read_as_the_typing_layer_reads_them() {
    let one = |cast: &str| design(&format!("module top; localparam E = {cast}; endmodule\n"));
    // A signing, a real and a string each cast a number their own way. A
    // real reads an integral value by its known bits, and a string literal
    // as the unsigned constant it stands for. An integer type keyword, a
    // `shortreal'` and a `realtime'` cast a number through their element and
    // a string literal as the constant it stands for, and `const'` keeps the
    // operand's own type, as Verilator 5.054 reads each (IEEE 1800 §6.24.1,
    // §6.24.2): the typing layer reads them for elaboration.
    for (cast, value) in [
        ("signed'(3)", "3"),
        ("unsigned'(-1)", "4294967295"),
        ("real'(3)", "3"),
        ("real'(8'hx1)", "1"),
        ("real'(\"ab\")", "24930"),
        ("string'(65)", "A"),
        ("int'(\"ab\")", "24930"),
        ("longint'(\"a\")", "97"),
        ("int'(\"a\")", "97"),
        ("shortreal'(3)", "3"),
        ("realtime'(3)", "3"),
        ("const'(3)", "3"),
    ] {
        let design = one(cast);
        assert_eq!(decimal(&design, "top", "E"), value, "{cast}");
        assert!(
            design.diagnostics.is_empty(),
            "{cast}: {}",
            design.render_diagnostics()
        );
    }
    // A cast to `void` gives no value a parameter can hold (IEEE 1800 §6.24).
    let design = one("void'(3)");
    assert_eq!(decimal(&design, "top", "E"), "<error>");
    assert_eq!(
        design.render_diagnostics(),
        "top.sv:1:28: error: `void'(3)` gave no value\n"
    );
}

#[test]
fn a_defparam_in_a_discarded_generate_branch_does_not_reach_its_replacement() {
    let design = design(concat!(
        "module leaf #(parameter A=0); endmodule\n",
        "module top;\n",
        "  parameter ENABLE=1;\n",
        "  if (ENABLE) begin : g\n",
        "    leaf u();\n",
        "    defparam u.A=7;\n",
        "  end else begin : g\n",
        "    leaf u();\n",
        "  end\n",
        "  defparam ENABLE=0;\n",
        "endmodule\n",
    ));
    assert_eq!(decimal(&design, "top.g.u", "A"), "0");
    assert!(
        design
            .render_diagnostics()
            .contains("is no longer in the design"),
        "{}",
        design.render_diagnostics()
    );
}

#[test]
fn generated_defparams_report_errors_only_in_the_selected_branch() {
    let plan = design(
        "module leaf #(parameter P=0, Q=0); endmodule
module stage #(parameter ENABLE=0);
  if (ENABLE) begin : g
    leaf u[1:0]();
    defparam u[0].P=7, u[MISSING].P=3, u[1].BAD=9, u[0].Q=4;
  end else begin : g
    defparam absent.P=1;
  end
  defparam g.u[0].Q=9;
endmodule
module top; stage s(); defparam s.ENABLE=1; endmodule",
    );
    assert_eq!(decimal(&plan, "top.s.g.u[0]", "P"), "7");
    assert_eq!(decimal(&plan, "top.s.g.u[1]", "P"), "0");
    // The later statement keeps precedence over the newly discovered one.
    assert_eq!(decimal(&plan, "top.s.g.u[0]", "Q"), "9");
    assert_eq!(
        plan.render_diagnostics(),
        "top.sv:5:26: error: `MISSING` is not a name this scope knows\n\
         top.sv:5:40: error: no parameter named `BAD` in `leaf`\n"
    );
}

#[test]
fn a_transient_generate_block_does_not_introduce_a_defparam() {
    let plan = design(
        "module leaf #(parameter P=0); endmodule
module stage #(parameter A=0, B=0);
  if (A != B) begin : transient
    leaf u(); defparam u.P=99;
  end
  if (A == 2 && B == 2) begin : ready
    leaf u(); defparam u.P=A+B;
  end
endmodule
module holder #(parameter K=0);
  stage #(.A(K)) s(); defparam s.B=K;
endmodule
module top; holder h(); defparam h.K=2; endmodule",
    );
    assert!(plan.diagnostics.is_empty(), "{}", plan.render_diagnostics());
    assert_eq!(decimal(&plan, "top.h.s.ready.u", "P"), "4");
}

#[test]
fn a_generated_defparam_cannot_replace_its_own_loop_iteration() {
    let plan = design(
        "module top;
  parameter N=0;
  for (genvar i=N; i==N; i++) begin : g
    defparam top.N=i+1;
  end
endmodule",
    );
    assert_eq!(decimal(&plan, "top", "N"), "0");
    assert_eq!(
        plan.render_diagnostics(),
        "top.sv:4:14: warning: ignoring defparam target `top.N` outside the hierarchy of `top.g[0]`\n"
    );
}

#[test]
fn a_loop_standing_alone_in_a_conditional_branch_takes_the_implicit_block() {
    let design = design(concat!(
        "module top;\n",
        "  if (1) for (genvar i=0; i<2; i++) begin : lanes end\n",
        "endmodule\n",
    ));
    let all = paths(&design);
    assert!(all.contains(&"top.genblk1.lanes[0]".to_owned()), "{all:?}");
    assert!(all.contains(&"top.genblk1.lanes[1]".to_owned()), "{all:?}");
}

#[test]
fn a_multidimensional_instance_array_has_a_scope_for_every_element() {
    // IEEE 1800 §23.3.2, §23.6: one index for each dimension, whichever
    // bound of it is the larger.
    let design = design(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  leaf u[1:0][2]();\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for path in ["top.u[0][0]", "top.u[0][1]", "top.u[1][0]", "top.u[1][1]"] {
        assert!(design.find(path).is_some(), "{path}");
    }
    assert!(design.find("top.u[0]").is_none());
    assert!(design.find("top.u[0][2]").is_none());
}

#[test]
fn an_escaped_simple_identifier_names_the_same_module_and_parameter() {
    for instance in [
        "\\leaf #(.V(3)) u();",
        "leaf #(.\\V (3)) u();",
        "\\leaf #(.\\V (3)) u();",
    ] {
        let source = format!(
            "module leaf #(parameter V=1); endmodule\nmodule top;\n  {instance}\nendmodule\n"
        );
        let design = design(&source);
        assert!(
            design.diagnostics.is_empty(),
            "{instance}: {}",
            design.render_diagnostics()
        );
        assert_eq!(decimal(&design, "top.u", "V"), "3", "{instance}");
    }
}

#[test]
fn a_named_type_a_wide_signed_negative_and_an_unknown_bit_index_are_not_misread() {
    let design = design(concat!(
        "module top;\n",
        "  typedef logic [3:0] nibble_t;\n",
        "  localparam nibble_t P=8'hff;\n",
        "  localparam pkg::nibble_t Q=8'hff;\n",
        "  localparam real R=-128'sd1;\n",
        "  localparam real S = (R < 0) ? 1.0 : 2.0;\n",
        "  parameter [7:0] W=8'hff;\n",
        "  localparam X=W[1'bx];\n",
        "endmodule\n",
    ));
    let rendered = design.render_diagnostics();
    // The typedef gives `P` its four bits (IEEE 1800-2017 §6.18). A type
    // named through a scope is reported and not read as an inferred one.
    assert_eq!(decimal(&design, "top", "P"), "15");
    assert!(
        rendered.contains("a parameter of a named type"),
        "{rendered}"
    );
    assert_eq!(decimal(&design, "top", "S"), "1");
    assert_eq!(decimal(&design, "top", "X"), "x");
    assert!(
        !rendered.contains("`X`") && !rendered.contains("unsupported"),
        "{rendered}"
    );
}

#[test]
fn a_parameter_of_an_inline_packed_type_is_reported_not_read_as_inferred() {
    for decl in [
        "localparam struct packed { logic [3:0] a; } Q=8'hff;",
        "localparam union packed { logic [1:0] a; logic [1:0] b; } Q=8'hff;",
        "localparam enum logic [1:0] {A,B} Q=8'hff;",
    ] {
        let design = design(&format!("module top;\n  {decl}\nendmodule\n"));
        let rendered = design.render_diagnostics();
        assert!(
            rendered.contains("a parameter of an inline struct, union or enum type"),
            "{decl}: {rendered}"
        );
    }
}

/// The value of a parameter as the elements of an unpacked array, from its
/// left bound to its right.
fn elements(design: &Plan, path: &str, name: &str) -> Vec<Value> {
    match &design
        .parameter(design.find(path).unwrap(), name)
        .unwrap()
        .value
    {
        Value::Array { elements, .. } => elements.clone(),
        other => panic!("{path}.{name}: {other:?}"),
    }
}

/// The data type a type parameter names.
fn named(design: &Plan, path: &str, name: &str) -> crate::design::Type {
    match &design
        .parameter(design.find(path).unwrap(), name)
        .unwrap()
        .value
    {
        Value::Type(ty) => ty.clone(),
        other => panic!("{path}.{name}: {other:?}"),
    }
}

#[test]
fn a_type_parameter_takes_a_data_type_or_another_type_parameter() {
    let design = design(concat!(
        "module inner #(type T = int, parameter V = 1);\n",
        "  localparam W = $bits(T);\n",
        "endmodule\n",
        "module real_leaf #(type T = int);\n",
        "endmodule\n",
        "module top;\n",
        "  parameter type U = logic [7:0];\n",
        "  localparam type L = bit [3:0];\n",
        "  inner a();\n",
        "  inner #(shortint) b();\n",
        "  inner #(.T(logic signed [1:0][3:0])) c();\n",
        "  inner #(.T(U)) d();\n",
        "  inner #(.T(L), .V(2)) e();\n",
        "  inner #(.T()) f();\n",
        "  inner #(.T(int unsigned)) g();\n",
        "  real_leaf #(real) r();\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    use crate::design::{Dim, Element, Type};
    assert_eq!(named(&design, "top.a", "T"), Type::of(Element::Int));
    assert_eq!(named(&design, "top.b", "T"), Type::of(Element::ShortInt));
    assert_eq!(named(&design, "top.r", "T"), Type::of(Element::Real));
    assert_eq!(
        named(&design, "top.c", "T"),
        Type::logic(vec![Dim::new(1, 0), Dim::new(3, 0)], true)
    );
    assert_eq!(
        named(&design, "top.d", "T"),
        Type::logic(vec![Dim::new(7, 0)], false)
    );
    assert_eq!(
        named(&design, "top.e", "T"),
        Type {
            element: Element::Bit,
            packed: vec![Dim::new(3, 0)],
            unpacked: Vec::new(),
            signed: false
        }
    );
    assert_eq!(named(&design, "top.f", "T"), Type::of(Element::Int));
    assert_eq!(
        named(&design, "top.g", "T"),
        Type {
            element: Element::Int,
            packed: Vec::new(),
            unpacked: Vec::new(),
            signed: false
        }
    );
    assert_eq!(
        named(&design, "top", "U"),
        Type::logic(vec![Dim::new(7, 0)], false)
    );
    for (path, bits) in [
        ("top.a", "32"),
        ("top.b", "16"),
        ("top.c", "8"),
        ("top.d", "8"),
        ("top.e", "4"),
        ("top.f", "32"),
        ("top.g", "32"),
    ] {
        assert_eq!(decimal(&design, path, "W"), bits, "{path}");
    }
    assert_eq!(decimal(&design, "top.e", "V"), "2");
}

#[test]
fn a_parameter_may_take_its_type_from_a_type_parameter_and_be_cast_to_it() {
    let design = design(concat!(
        "module top;\n",
        "  parameter type T = int;\n",
        "  parameter T P = 300;\n",
        "  localparam T Q = -1;\n",
        "  localparam R = P + 1;\n",
        "  localparam S = Q + 1;\n",
        "  localparam C = T'(8'hff);\n",
        "  parameter type B = bit [3:0];\n",
        "  localparam B K = 4'hxz;\n",
        "  localparam D = B'(8'hff);\n",
        "  localparam [7:0] L = T'(8'hff) + D;\n",
        "  parameter type F = real;\n",
        "  localparam F G = 7 / 2;\n",
        "  localparam H = F'(3);\n",
        "  parameter type N = string;\n",
        "  localparam N I = \"ab\";\n",
        "  localparam J = N'(65);\n",
        "  localparam W = $bits(T), X = $bits(B);\n",
        "  if (1) begin : g\n",
        "    parameter type U = T;\n",
        "    localparam W = $bits(U);\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, value) in [
        ("P", "300"),
        ("Q", "-1"),
        ("R", "301"),
        ("S", "0"),
        ("C", "255"),
        ("K", "0"),
        ("D", "15"),
        ("L", "14"),
        ("W", "32"),
        ("X", "4"),
    ] {
        assert_eq!(decimal(&design, "top", name), value, "{name}");
    }
    let value = |name: &str| {
        design
            .parameter(design.find("top").unwrap(), name)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(value("G"), Value::Real(3.0));
    assert_eq!(value("H"), Value::Real(3.0));
    assert_eq!(value("I"), Value::Str(b"ab".to_vec()));
    assert_eq!(value("J"), Value::Str(b"A".to_vec()));
    assert_eq!(decimal(&design, "top.g", "W"), "32");
    let scope = design.find("top").unwrap();
    let width = |name: &str| match &design.parameter(scope, name).unwrap().value {
        Value::Int(bits, _) => bits.width(),
        other => panic!("{name}: {other:?}"),
    };
    assert_eq!(width("P"), 32);
    assert_eq!(width("Q"), 32);
    assert_eq!(width("K"), 4);
}

#[test]
fn an_unpacked_array_parameter_holds_its_elements_from_its_left_bound() {
    let design = design(concat!(
        "module inner #(parameter logic [31:0] p [3:0] = '{1, 2, 3, 4});\n",
        "endmodule\n",
        "module top;\n",
        "  parameter logic [31:0] p [3:0] = '{1, 2, 3, 4};\n",
        "  localparam E = p[1];\n",
        "  localparam [31:0] q [0:3] = p;\n",
        "  localparam F = q[1];\n",
        "  parameter int m [1:0][2:0] = '{'{1, 2, 3}, '{4, 5, 6}};\n",
        "  localparam G = m[1][2];\n",
        "  localparam H = m[0][1];\n",
        "  parameter logic [7:0] s [4] = '{1, 2, 3, 4};\n",
        "  localparam S0 = s[0], S3 = s[3], S4 = s[4];\n",
        "  parameter real r [1:0] = '{1.5, 2};\n",
        "  parameter string n [1:0] = '{\"a\", 8'h41};\n",
        "  parameter byte t [1:0] = '{300, -129};\n",
        "  localparam T0 = t[0], T1 = t[1];\n",
        "  localparam Z = p[7];\n",
        "  parameter logic [31:0] u [3:0] = '{1, 2, 3, 4};\n",
        "  parameter logic [31:0] v [3:0] = u;\n",
        "  localparam V1 = v[1];\n",
        "  parameter w [1:0] = '{1, 0};\n",
        "  localparam W0 = w[0], W1 = w[1];\n",
        "  inner i0();\n",
        "  inner #(.p('{5, 6, 7, 8})) i1();\n",
        "  inner #(.p(v)) i2();\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    for (name, value) in [
        ("E", "3"),
        ("F", "2"),
        ("G", "1"),
        ("H", "5"),
        ("S0", "1"),
        ("S3", "4"),
        ("S4", "x"),
        ("T0", "127"),
        ("T1", "44"),
        ("Z", "x"),
        ("V1", "3"),
        ("W0", "0"),
        ("W1", "1"),
    ] {
        assert_eq!(decimal(&design, "top", name), value, "{name}");
    }
    let shown = |path: &str, name: &str| {
        elements(&design, path, name)
            .iter()
            .map(|element| element.format_decimal())
            .collect::<Vec<_>>()
    };
    assert_eq!(shown("top", "p"), ["1", "2", "3", "4"]);
    assert_eq!(shown("top", "s"), ["1", "2", "3", "4"]);
    assert_eq!(shown("top.i0", "p"), ["1", "2", "3", "4"]);
    assert_eq!(shown("top.i1", "p"), ["5", "6", "7", "8"]);
    assert_eq!(shown("top.i2", "p"), ["1", "2", "3", "4"]);
    assert_eq!(
        elements(&design, "top", "r"),
        [Value::Real(1.5), Value::Real(2.0)]
    );
    assert_eq!(
        elements(&design, "top", "n"),
        [Value::Str(b"a".to_vec()), Value::Str(b"A".to_vec())]
    );
    let nested = elements(&design, "top", "m");
    assert_eq!(nested.len(), 2);
    assert_eq!(shown("top", "m"), ["'{1, 2, 3}", "'{4, 5, 6}"]);
    assert_eq!(
        design
            .parameter(design.find("top").unwrap(), "w")
            .unwrap()
            .value,
        Value::Array {
            left: 1,
            right: 0,
            elements: vec![Value::uint(1, 1), Value::uint(1, 0)],
        }
    );
}

#[test]
fn a_string_parameter_keeps_its_text_and_reads_an_integer_as_its_bytes() {
    let design = design(concat!(
        "module top;\n",
        "  localparam string a = \"foo\";\n",
        "  localparam string b = 40'h68656c6c6f;\n",
        "  localparam string c = 16'h0041;\n",
        "  localparam string d = '0;\n",
        "  localparam string e = 9'h141;\n",
        "  localparam string f = a;\n",
        "  localparam [7:0] g = \"A\";\n",
        "  localparam [15:0] h = \"abc\";\n",
        "  localparam [23:0] i = \"ab\";\n",
        "  localparam real j = \"a\";\n",
        "  localparam k = string'(65);\n",
        "  localparam m = string'(\"ab\");\n",
        "  localparam string u = 24'h410042;\n",
        "  localparam string v = 16'h4100;\n",
        "  localparam real r = \"ABCDEFGHI\";\n",
        "endmodule\n",
    ));
    assert!(
        design.diagnostics.is_empty(),
        "{}",
        design.render_diagnostics()
    );
    let scope = design.find("top").unwrap();
    let value = |name: &str| design.parameter(scope, name).unwrap().value.clone();
    for (name, text) in [
        ("a", "foo"),
        ("b", "hello"),
        ("c", "A"),
        ("d", ""),
        ("e", "\u{1}A"),
        ("f", "foo"),
        ("k", "A"),
        ("m", "ab"),
        ("u", "AB"),
        ("v", "A"),
    ] {
        assert_eq!(value(name), Value::Str(text.as_bytes().to_vec()), "{name}");
    }
    for (name, number) in [("g", "65"), ("h", "25187"), ("i", "24930")] {
        assert_eq!(decimal(&design, "top", name), number, "{name}");
    }
    assert_eq!(value("j"), Value::Real(97.0));
    // The whole literal, nine bytes, is read as an unsigned value.
    assert_eq!(
        value("r"),
        Value::Real(0x41_4243_4445_4647_4849_u128 as f64)
    );
}

#[test]
fn a_defparam_an_expression_and_a_mismatched_value_are_reported_for_these_parameters() {
    use iapyx_syntax::Language;
    let reports = |sources: &[(&str, &str)]| -> String {
        let files: Vec<_> = sources
            .iter()
            .map(|(name, text)| SourceFile::new(*name, Language::SystemVerilog.parse(text)))
            .collect();
        elaborate(files, None).render_diagnostics()
    };
    let one = |source: &str| reports(&[("top.sv", source)]);
    for (source, expected) in [
        (
            "module inner #(type T = int); endmodule\nmodule top; inner #(.T(8'd1)) u(); endmodule\n",
            "top.sv:2:24: error: `8'd1` is not a type: the type parameter `T` of `inner` takes a data type",
        ),
        (
            "module inner #(type T = int); endmodule\nmodule top; parameter N = 5; inner #(.T(N)) u(); endmodule\n",
            "top.sv:2:41: error: `N` is a value parameter, not a type: the type parameter `T` of `inner` takes a data type",
        ),
        (
            "module inner #(type T = int); endmodule\nmodule top; inner u(); defparam u.T = 8'd1; endmodule\n",
            "top.sv:2:33: error: a defparam shall not override the type parameter `T` of `inner`",
        ),
        (
            "module leaf #(parameter V = 2); endmodule\nmodule top; leaf #(.V(int)) a(); endmodule\n",
            "top.sv:2:23: error: the value parameter `V` of `leaf` takes an expression, not the type `int`",
        ),
        (
            "module leaf #(parameter V = 2); endmodule\nmodule top; leaf #(int) b(); endmodule\n",
            "top.sv:2:20: error: the value parameter `V` of `leaf` takes an expression, not the type `int`",
        ),
        (
            "module top; parameter logic [31:0] p [3:0] = '{1, 2, 3}; endmodule\n",
            "top.sv:1:46: error: the assignment pattern has 3 values, and `logic [31:0] $ [3:0]` has 4 elements",
        ),
        (
            "module top; parameter logic [31:0] p [3:0] = '{1, 2, 3, 4, 5}; endmodule\n",
            "top.sv:1:46: error: the assignment pattern has 5 values, and `logic [31:0] $ [3:0]` has 4 elements",
        ),
        (
            "module leaf #(parameter logic [31:0] p [3:0] = '{1, 2, 3, 4}); endmodule\nmodule top; leaf #(.p(5)) a(); endmodule\n",
            "top.sv:2:23: error: the array parameter `p` of `leaf` takes an array, not `5`",
        ),
        (
            "module top; parameter logic [31:0] r [3:0] = '{1, 2, 3, 4}; parameter logic [31:0] s [0:2] = r; endmodule\n",
            "top.sv:1:94: error: an array of type `logic [31:0] $ [3:0]` cannot be assigned to an array parameter of type `logic [31:0] $ [0:2]`",
        ),
        (
            "module top; localparam string s = 2.5; endmodule\n",
            "top.sv:1:35: error: a string parameter given a real",
        ),
        (
            "module top; localparam string e = 8'hx; endmodule\n",
            "top.sv:1:35: error: a string parameter given a value with x or z bits",
        ),
        (
            "module top; parameter type T = int; localparam string s = T; endmodule\n",
            "top.sv:1:59: error: `T` is a type parameter and is not a value",
        ),
        (
            "module top; parameter N = 1; parameter N x = 2; endmodule\n",
            "top.sv:1:40: error: `N` is a value parameter and does not name a type",
        ),
        (
            "module inner #(type T = int); endmodule\nmodule top; parameter \\M = 5; inner #(.T(\\M )) u(); endmodule\n",
            "top.sv:2:42: error: `\\M` is a value parameter, not a type: the type parameter `T` of `inner` takes a data type",
        ),
        (
            "module inner #(type T = int); endmodule\nmodule top; parameter [3:0] W = 5; inner #(.T(W[0])) u(); endmodule\n",
            "top.sv:2:47: error: `W[0]` is not a type: the type parameter `T` of `inner` takes a data type",
        ),
        (
            "module inner #(type T = int); endmodule\nmodule top; parameter N = 5; inner #(.T((N))) u(); endmodule\n",
            "top.sv:2:41: error: `(N)` is not a type: the type parameter `T` of `inner` takes a data type",
        ),
        (
            "module top; parameter type \\T = int; localparam string s = \\T ; endmodule\n",
            "top.sv:1:60: error: `\\T` is a type parameter and is not a value",
        ),
        (
            "module top; parameter type T = int; localparam string s = (T); endmodule\n",
            "top.sv:1:59: error: the value parameter `s` of `top` takes an expression, not a data type",
        ),
    ] {
        let rendered = one(source);
        assert!(
            rendered.contains(expected),
            "missing `{expected}` in:\n{rendered}"
        );
        assert_eq!(rendered.lines().count(), 1, "{rendered}");
    }
    for (source, expected) in [
        (
            "module top; parameter [31:0] p = '{1, 2, 3, 4}; endmodule\n",
            "top.sv:1:34: error: the assignment pattern has 4 values, and `logic [31:0]` has 32 elements",
        ),
        (
            "module top; localparam int A[3] = '{0: 1, 2: 2}; endmodule\n",
            "top.sv:1:35: error: the assignment pattern gives no value to element `1` of `int $ [0:2]` and has no `default`",
        ),
        (
            "module top; localparam int A[2] = '{0: 1, 0: 2}; endmodule\n",
            "top.sv:1:43: error: two entries of the assignment pattern give a value to element `0` of `int $ [0:1]`",
        ),
        (
            "module top; localparam int A[2] = '{2: 1, default: 0}; endmodule\n",
            "top.sv:1:37: error: the index `2` is outside `[0:1]`, the declared range of `int $ [0:1]`",
        ),
        (
            "module top; localparam int A[2] = '{default: 1, default: 2}; endmodule\n",
            "top.sv:1:49: error: the assignment pattern has a `default` entry already",
        ),
        (
            "module top; localparam unsigned U = '{1, 0}; endmodule\n",
            "top.sv:1:37: error: an assignment pattern has no type of its own, and nothing here gives it one: write the type before it, as in `T'{...}`",
        ),
        (
            "module top; localparam real R = '{1.5}; endmodule\n",
            "top.sv:1:33: error: an assignment pattern constructs an array or a structure, and `real` is neither",
        ),
        (
            "module top; localparam logic V = '{1}; endmodule\n",
            "top.sv:1:34: error: an assignment pattern constructs an array or a structure, and `logic` is neither",
        ),
        (
            "module top; localparam int A[1] = '{0: 1, default: 2 + MISSING}; endmodule\n",
            "top.sv:1:56: error: `MISSING` is not a name this scope knows",
        ),
    ] {
        let rendered = one(source);
        assert!(
            rendered.contains(expected),
            "missing `{expected}` in:\n{rendered}"
        );
        assert_eq!(rendered.lines().count(), 1, "{rendered}");
    }
}

/// A constant expression read from a finished plan, as name resolution
/// reads a constant index and a range bound, finds the parameters of the
/// scope for the size of a size cast, and reads the cast as a parameter
/// initializer does (IEEE 1800 §6.24.1).
#[test]
fn a_size_cast_is_read_from_a_finished_plan_by_the_name_of_its_size() {
    let design = design("module top; localparam [7:0] A = 8'hAB; localparam W = 4; endmodule");
    let scope = design.find("top").expect("the scope `top`");
    let source = parse_systemverilog(
        "module top; localparam X = W'(A), Y = 12'(A), Z = 4'(NOPE); endmodule",
    );
    let casts: Vec<_> = source
        .syntax()
        .descendants()
        .filter(|node| node.kind() == iapyx_syntax::SyntaxKind::CAST_EXPR)
        .collect();
    assert_eq!(casts.len(), 3);
    assert_eq!(
        casts
            .iter()
            .map(|node| design.constant_index(scope, node).value())
            .collect::<Vec<_>>(),
        [Some(11), Some(171), None]
    );
}

/// A bit-vector query and `$countbits` read from a finished plan, as name
/// resolution reads a constant index and a range bound: through the typing
/// layer's evaluator, over the parameters and the functions of the scope
/// (IEEE 1800-2017 §20.9; #522).
#[test]
fn a_bit_vector_query_is_read_from_a_finished_plan_through_the_typing_evaluator() {
    let design = design(concat!(
        "module top; localparam [7:0] A = 8'hAB; localparam X = 4'bx010;\n",
        "  function automatic integer f(input integer n); f = n * 2; endfunction\n",
        "  function automatic integer g(input integer n); if (n == 0) return 0; return 1 + g(n - 1); endfunction\n",
        "endmodule",
    ));
    let scope = design.find("top").expect("the scope `top`");
    let source = parse_systemverilog(concat!(
        "module top; localparam P = $countones(A), Q = $onehot(X), R = $isunknown(f(1)),\n",
        "  S = $countbits(A, '0, 'x), T = $countbits(A), U = $countones(g(70)), V = $countones(.x(A));\n",
        "endmodule",
    ));
    let calls: Vec<_> = source
        .syntax()
        .descendants()
        .filter(|node| node.kind() == iapyx_syntax::SyntaxKind::CALL)
        .collect();
    // In the order of the tree, the call of `f` inside `$isunknown` comes
    // after it, and reads 2 on its own too, as a range bound of name
    // resolution reads a constant function (IEEE 1364-2005 §10.3.5).
    // `$countones(g(70))` runs `g` past the depth constant functions may
    // call one another, `$countbits(A)` has no control bit, and a named
    // argument is refused (Annex A.8.2).
    assert_eq!(
        calls
            .iter()
            .map(|node| design.constant_index(scope, node).value())
            .collect::<Vec<_>>(),
        [
            Some(5),
            Some(1),
            Some(0),
            Some(2),
            Some(3),
            None,
            None,
            None,
            None
        ]
    );
}

#[test]
fn a_named_cast_width_uses_the_nearest_declaration() {
    const VARIABLE: &str = "`W` is a variable: a constant expression may only read parameters, \
        localparams, specparams, genvars and the members of enums";
    // Events and genvars outside their loops have no value or type binding
    // in the typing resolver, just as when they are used as select indices.
    const UNBOUND: &str = "`W` is not a name this scope knows";
    for (declaration, expected) in [
        ("integer W;", Err(VARIABLE)),
        ("wire [3:0] W;", Err(VARIABLE)),
        ("event W;", Err(UNBOUND)),
        ("genvar W;", Err(UNBOUND)),
        ("localparam W = 2;", Ok(3)),
        ("localparam type W = byte;", Ok(-85)),
        ("", Ok(11)),
    ] {
        let source = format!(
            r#"module top;
  localparam W = 4;
  if (1) begin : g
    {declaration}
    initial $display("%m X=%0d", W'(8'hAB));
  end
endmodule"#
        );
        let design = design(&source);
        let scope = design.find("top.g").unwrap();
        let cast = design.scopes[scope].processes[0]
            .descendants()
            .find(|node| node.kind() == iapyx_syntax::SyntaxKind::CAST_EXPR)
            .unwrap();
        let probe = design.probe_lines();
        match expected {
            Ok(value) => assert_eq!(probe.unwrap(), [format!("top.g X={value}")]),
            Err(message) => assert_eq!(probe.unwrap_err(), message, "{declaration}"),
        }
        assert_eq!(
            design.constant_index(scope, &cast).value(),
            expected.ok(),
            "{source}"
        );
    }
}
