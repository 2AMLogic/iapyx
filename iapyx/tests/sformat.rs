//! The values `$swrite`, `$sformat` and `$sformatf` give their destinations,
//! and `$sformatf` as a constant (IEEE 1364-2005 §17.2.3; IEEE 1800-2017
//! §21.3.3).

use std::sync::Arc;

use iapyx::design::{Const, Found, ObjKind, SourceUnit};
use iapyx::elab::{elaborate, Elaborated, SourceFile};
use iapyx::format::{
    display, packed_value, sformat, string_value, Argument, Base, Context, Formatted,
};
use iapyx_syntax::Language;
use iapyx_value::{Sign, Vec4};

fn vector(width: u32, value: u64) -> Argument {
    Argument::Vector(Vec4::from_u64(width, value), Sign::Unsigned)
}

fn literal(text: &str) -> Argument {
    Argument::Literal(text.as_bytes().to_vec())
}

fn packed(text: &[u8], width: u32) -> u64 {
    packed_value(text, width).to_u128().expect("known bits") as u64
}

/// The text of `$swrite` or one of its variants.
fn swrite(base: Base, arguments: &[Argument]) -> Formatted {
    let context = Context {
        base,
        ..Context::default()
    };
    display(arguments, &context)
}

#[test]
fn each_task_gives_a_string_and_a_packed_destination_its_value() {
    let context = Context::default();
    let value = [vector(8, 0x3f)];
    let cases = [
        (swrite(Base::Decimal, &value), " 63"),
        (swrite(Base::Binary, &value), "00111111"),
        (swrite(Base::Octal, &value), "077"),
        (swrite(Base::Hex, &value), "3f"),
        // `$sformat` and `$sformatf` have the one text.
        (
            sformat(&[literal("v=%0d"), vector(8, 63)], &context),
            "v=63",
        ),
    ];
    for (formatted, expected) in cases {
        assert_eq!(formatted.diagnostics, []);
        assert_eq!(string_value(&formatted.text), expected.as_bytes());
        let bytes = expected
            .bytes()
            .fold(0u64, |value, byte| value << 8 | u64::from(byte));
        // Shorter than the destination, so zero filled on the left.
        assert_eq!(packed(&formatted.text, 64), bytes);
    }
}

#[test]
fn a_packed_destination_is_cut_and_filled_on_the_left() {
    assert_eq!(packed(b"abcd", 32), 0x6162_6364);
    // Longer than the destination, at a width that is not a multiple of 8.
    assert_eq!(packed(b"abcd", 20), 0x2_6364);
    assert_eq!(packed(b"abcd", 16), 0x6364);
    // Shorter than it.
    assert_eq!(packed(b"a", 20), 0x61);
    assert_eq!(packed(b"", 20), 0);
    assert_eq!(packed_value(b"abcd", 20).width(), 20);
    assert_eq!(packed_value(b"a", 200).width(), 200);
}

#[test]
fn a_zero_byte_is_kept_in_a_packed_destination_and_not_in_a_string() {
    let context = Context::default();
    let c = sformat(&[literal("a%cb"), vector(8, 0)], &context);
    assert_eq!(c.text, b"a\0b");
    assert_eq!(string_value(&c.text), b"ab");
    assert_eq!(packed(&c.text, 32), 0x0061_0062);

    let u = sformat(&[literal("a%ub"), vector(32, 0x41)], &context);
    assert_eq!(u.text, b"aA\0\0\0b");
    assert_eq!(string_value(&u.text), b"aAb");
    assert_eq!(packed(&u.text, 32), 0x0000_0062);
    assert_eq!(packed(&u.text, 48), 0x6141_0000_0062);
}

#[test]
fn sformat_reads_its_format_argument_as_a_format_and_swrite_as_text() {
    let context = Context::default();
    let variable = Argument::Str(b"n=%0d".to_vec());
    let held = vector(40, 0x6e_3d25_3064);
    for format in [variable.clone(), held] {
        let formatted = sformat(&[format, vector(32, 7)], &context);
        assert_eq!(formatted.text, b"n=7");
    }
    let written = swrite(Base::Decimal, &[variable, vector(4, 7)]);
    assert_eq!(written.text, b"n=%0d 7");
}

#[test]
fn only_the_format_argument_of_sformat_is_a_format() {
    let arguments = [literal("%0d,"), vector(4, 1), literal("%0d")];
    let formatted = sformat(&arguments, &Context::default());
    assert_eq!(formatted.text, b"1,%0d");
}

#[test]
fn sformat_without_a_format_is_reported() {
    for arguments in [&[][..], &[Argument::Real(1.0)], &[Argument::Empty]] {
        let formatted = sformat(arguments, &Context::default());
        assert_eq!(formatted.text, b"");
        assert_eq!(formatted.diagnostics.len(), 1);
    }
}

fn systemverilog(text: &str) -> Elaborated {
    let unit = SourceUnit::file("top.sv", Arc::from(text));
    elaborate(
        vec![SourceFile::with_source(
            Language::SystemVerilog.parse(text),
            unit,
        )],
        None,
    )
}

fn parameter(found: &Elaborated, path: &str) -> Const {
    let Some(Found::Object(object)) = found.design.find(path) else {
        panic!("no object `{path}`: {}", found.render());
    };
    match &found.design.object(object).kind {
        ObjKind::Param {
            value: Some(value), ..
        } => value.clone(),
        other => panic!("{path} is {other:?}"),
    }
}

fn assert_string(found: &Elaborated, path: &str, expected: &str) {
    assert_eq!(
        parameter(found, path),
        Const::Str(expected.as_bytes().to_vec()),
        "{path}"
    );
}

#[test]
fn a_constant_sformatf_has_a_value() {
    let found = systemverilog(
        r#"`timescale 1ns/1ps
module sub #(parameter string N = $sformatf("%m"));
  localparam string M = $sformatf("%m");
endmodule
module top;
  localparam string S = $sformatf("%0d", 42);
  parameter string P = $sformatf("%h|%s|", 8'h5a, "ab", 7);
  localparam string F = "n=%0d %s";
  localparam string G = $sformatf(F, 7, "%d");
  localparam logic [19:0] W = $sformatf("abcd");
  localparam logic [31:0] Z = $sformatf("a%cb", 8'h0);
  localparam string T = $sformatf("%t %0.1f", 5, 1.5us);
  localparam int B = $bits($sformatf("%0d", 100));
  localparam U = $sformatf("%0d", 3);
  localparam string E = $sformatf("a",, "%b");
  function automatic string name(int a);
    return $sformatf("%m:%0d", a);
  endfunction
  localparam string FN = name(3);
  sub u1();
  sub u2();
  if ($sformatf("%0d", 3) == "3") begin : g
    localparam string M = $sformatf("%m");
  end
  for (genvar i = 0; i < 2; i++) begin : loop
    localparam string M = $sformatf("%m=%0d", i);
  end
endmodule
"#,
    );
    assert!(!found.has_errors(), "{}", found.render());
    assert_string(&found, "top.S", "42");
    assert_string(&found, "top.P", "5a|ab|          7");
    assert_string(&found, "top.G", "n=7 %d");
    // A string has no zero byte, so what takes the result takes none.
    for (path, expected) in [("top.W", 0x2_6364u64), ("top.Z", 0x6162)] {
        let Const::Int { value, .. } = parameter(&found, path) else {
            panic!("{path} is no integer");
        };
        assert_eq!(value.to_u128(), Some(u128::from(expected)), "{path}");
    }
    // `%t` and a time literal are read in the scale of the scope.
    assert_string(&found, "top.T", "                5000 1500.0");
    assert_eq!(parameter(&found, "top.B"), Const::int(24, 32, true));
    assert_string(&found, "top.U", "3");
    assert_string(&found, "top.E", "a %b");
    assert_string(&found, "top.FN", "top.name:3");
    assert_string(&found, "top.u1.M", "top.u1");
    assert_string(&found, "top.u2.M", "top.u2");
    assert_string(&found, "top.g.M", "top.g");
    assert_string(&found, "top.loop[0].M", "top.loop[0]=0");
    assert_string(&found, "top.loop[1].M", "top.loop[1]=1");
}

#[test]
fn a_constant_sformatf_takes_text_that_is_complete_despite_a_problem() {
    let found = systemverilog(
        r#"module top;
  localparam string P = $sformatf("ab%");
  localparam string W = $sformatf("%70000d", 1);
  localparam string R = $sformatf("%.2000f", 1.0);
endmodule
"#,
    );
    assert!(!found.has_errors(), "{}", found.render());
    assert_string(&found, "top.P", "ab%");
    // The width and the precision are held to their limits.
    assert_string(&found, "top.W", &format!("{}1", " ".repeat(65535)));
    assert_string(&found, "top.R", &format!("{:.1024}", 1.0));
}

#[test]
fn pattern_format_preserves_the_shape_and_types_of_constant_values() {
    let found = systemverilog(
        r#"module top;
  localparam int ROW[5:3] = '{-3, 12, 4};
  localparam string FMT = "%p";
  localparam string ROW_TEXT = $sformatf(FMT, ROW);
  localparam string LEFT_OVER = $sformatf("row=", ROW);
  localparam string SCALARS = $sformatf("%p/%0p/%p/%p", -2, 8'd13, 1.25, "A");
  function automatic string tables();
    int table_by_name[string] = '{"z": 7, "a": 3, default: 11};
    int q[$];
    return $sformatf("%p|%p", table_by_name, q);
  endfunction
  localparam string TABLES = tables();
endmodule"#,
    );
    assert!(!found.has_errors(), "{}", found.render());
    assert_string(&found, "top.ROW_TEXT", "'{'hfffffffd, 'hc, 'h4}");
    assert_string(&found, "top.LEFT_OVER", "row='{'hfffffffd, 'hc, 'h4}");
    assert_string(&found, "top.SCALARS", "-2/'hd/1.25/65");
    assert_string(
        &found,
        "top.TABLES",
        r#"'{"a":'h3, "z":'h7, default:'hb}|'{}"#,
    );
}

#[test]
fn pattern_format_orders_wildcard_keys_as_unsigned_and_typed_keys_by_their_type() {
    let found = systemverilog(
        r#"module top;
  function automatic string tables(bit reverse);
    int wildcard_keys[*];
    int signed_keys[byte];
    if (reverse) begin
      wildcard_keys[8'shff] = 10;
      wildcard_keys[8'd1] = 20;
    end else begin
      wildcard_keys[8'd1] = 20;
      wildcard_keys[8'shff] = 10;
    end
    wildcard_keys[129'h100000000000000000000000000000000] = 40;
    wildcard_keys[16'd256] = 30;
    signed_keys[1] = 20;
    signed_keys[-1] = 10;
    return $sformatf("%p|%0p|%p", wildcard_keys, wildcard_keys, signed_keys);
  endfunction
  localparam string FORWARD = tables(0);
  localparam string REVERSE = tables(1);
endmodule"#,
    );
    assert!(!found.has_errors(), "{}", found.render());
    let wildcard = "'{'h1:'h14, 'hff:'ha, 'h100:'h1e, 'h100000000000000000000000000000000:'h28}";
    let expected = format!("{wildcard}|{wildcard}|'{{'hff:'ha, 'h1:'h14}}");
    assert_string(&found, "top.FORWARD", &expected);
    assert_string(&found, "top.REVERSE", &expected);
}

#[test]
fn pattern_format_round_trips_real_array_elements() {
    for real in [
        "4294967296.0",
        "-0.0",
        "1e999",
        "-1e999",
        "$bitstoreal(64'h7ff8000000001234)",
        "$bitstoreal(64'hfff0000000004321)",
    ] {
        let original = systemverilog(&format!(
            "module top;
  localparam real A[1] = '{{{real}}};
  localparam bit [63:0] BITS = $realtobits(A[0]);
  localparam string TEXT = $sformatf(\"%p\", A);
  localparam string SCALAR = $sformatf(\"%0p\", A[0]);
endmodule"
        ));
        assert!(!original.has_errors(), "{}", original.render());
        let Const::Str(pattern) = parameter(&original, "top.TEXT") else {
            panic!("expected a formatted pattern for {real}");
        };
        let pattern = std::str::from_utf8(&pattern).unwrap();
        let restored = systemverilog(&format!(
            "module top;
  localparam real NaN = 17.0;
  localparam real A[1] = {pattern};
  localparam bit [63:0] BITS = $realtobits(A[0]);
endmodule"
        ));
        assert!(!restored.has_errors(), "{}", restored.render());
        assert_eq!(
            parameter(&restored, "top.BITS"),
            parameter(&original, "top.BITS"),
            "{pattern}"
        );
        assert_string(&original, "top.SCALAR", real);
    }
}

#[test]
fn a_constant_sformatf_that_cannot_be_evaluated_says_why() {
    let cases = [
        ("$sformatf(\"%0d\", v)", "`v` is a variable"),
        (
            "$sformatf(\"%0d\", $time)",
            "`$time` is not a constant system function",
        ),
        ("$sformatf()", "takes a format argument"),
        (
            "$sformatf(A)",
            "the format of `$sformatf` is a string or an integral value",
        ),
        (
            "$sformatf(\"%0d\", A)",
            "`%0d` does not write an argument of this type",
        ),
        ("$sformatf(\"%0d\")", "`%0d` has no argument"),
        ("$sformatf(\"%q\", 1)", "`%q` names no conversion"),
        (
            "$sformatf(\"%5p\", 1)",
            "`%5p` has flags, a width or a precision it does not take",
        ),
        (
            "$sformatf(1.5)",
            "the format of `$sformatf` is a string or an integral value",
        ),
    ];
    for (expression, reason) in cases {
        let found = systemverilog(&format!(
            "module top;\n  int v;\n  localparam int A[1] = '{{17}};\n  localparam string S = {expression};\nendmodule\n"
        ));
        assert!(found.has_errors(), "{expression}");
        assert!(
            found.render().contains(reason),
            "{expression}: {}",
            found.render()
        );
    }
}

#[test]
fn sformatf_of_a_variable_elaborates_where_no_constant_is_required() {
    let found = systemverilog(
        r#"module top;
  int v;
  string s, r;
  logic [63:0] w;
  initial begin
    s = $sformatf("%0d %s", v, r);
    $sformat(w, r, v);
    $swrite(s, "%0d", v);
    $swriteb(w, v);
    $swriteo(w, v);
    $swriteh(w, v);
    $display($sformatf("%m %0d", $time));
  end
endmodule
"#,
    );
    assert!(!found.has_errors(), "{}", found.render());
}

/// The result of `$sformatf` is a `string`, which a packed net does not take
/// without a cast (IEEE 1800 §6.16, §21.3.3).
#[test]
fn sformatf_assigned_to_a_packed_net_is_refused() {
    let found = systemverilog(
        r#"module top;
  int v;
  wire [23:0] n = $sformatf("%0d", v);
endmodule
"#,
    );
    let [diagnostic] = &found.diagnostics[..] else {
        panic!("{}", found.render());
    };
    assert_eq!(diagnostic.code, iapyx::design::Code::Assignment);
    assert_eq!(
        found.design.sources().text(diagnostic.loc.unwrap()),
        Some(r#"$sformatf("%0d", v)"#)
    );
}
