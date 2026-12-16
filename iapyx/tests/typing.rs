//! The rules of expression typing and constant evaluation, one test per
//! rule of the standard: the bit lengths of IEEE 1364-2005 §5.4.1 (Table
//! 5-22) and IEEE 1800-2017 §11.6.1 (Table 11-21), the signedness of §5.5.1
//! and §11.6.3, the literal forms, and what a constant expression may
//! contain. The rows of `docs/typing-coverage.md` name these tests.

#[path = "typing_common/mod.rs"]
mod common;

use common::{bin, dec, eval, eval_in, expr, hex, scope_of, typed, typed_diags, with_scope};
use iapyx::typing::{DataType, Diagnostics, Sign, Value};

/// `a + b` is evaluated at the width of its widest operand and then
/// truncated to the target (§5.4.1, example 1).
#[test]
fn arithmetic_takes_the_widest_operand_and_the_assignment_truncates() {
    let scope = scope_of("localparam [3:0] a = 4'd9, b = 4'd3;");
    assert_eq!(typed(&scope, "a + b"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(
        eval_in(&scope, "a + b", "reg [1:0] c"),
        Value::int(0, 2, Sign::Unsigned)
    );
}

/// A wider target widens the whole context-determined expression (§5.4.1,
/// example 2).
#[test]
fn a_wider_target_widens_the_expression_before_it_is_evaluated() {
    let scope = scope_of("localparam [3:0] a = 4'd15, b = 4'd3;");
    assert_eq!(
        eval_in(&scope, "a + b", "reg [5:0] c"),
        Value::int(18, 6, Sign::Unsigned)
    );
}

/// A shift's amount is self-determined, and its left operand takes the
/// context: `(a + b) >> 1` is summed at eight bits because `c` is eight
/// bits wide (§5.4.1, examples 3 and 4).
#[test]
fn a_shift_amount_is_self_determined_and_its_left_operand_takes_the_context() {
    let scope = scope_of("localparam [3:0] a = 4'd15; localparam [5:0] b = 6'd20;");
    assert_eq!(
        bin(&eval_in(&scope, "(a + b) >> 1", "reg [7:0] c")),
        "8'b00010001"
    );
    assert_eq!(
        bin(&eval_in(&scope, "a + (b >> 1)", "reg [7:0] c")),
        "8'b00011001"
    );
    assert_eq!(typed(&scope, "a << b"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(typed(&scope, "a ** b"), DataType::vector(4, Sign::Unsigned));
}

/// An expression is signed only when every context-determined operand is
/// signed (§5.5.1).
#[test]
fn an_expression_is_signed_only_when_every_context_determined_operand_is_signed() {
    let scope = scope_of("localparam signed [3:0] s = 4'sb1111; localparam [3:0] u = 4'b0011; localparam signed [3:0] t = 4'sb0011;");
    assert_eq!(typed(&scope, "s + t"), DataType::vector(4, Sign::Signed));
    assert_eq!(typed(&scope, "s + u"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(typed(&scope, "s & t"), DataType::vector(4, Sign::Signed));
    assert_eq!(typed(&scope, "-s"), DataType::vector(4, Sign::Signed));
    assert_eq!(
        typed(&scope, "s ? t : t"),
        DataType::vector(4, Sign::Signed)
    );
    assert_eq!(
        typed(&scope, "s ? t : u"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(
        typed(&scope, "u ? s : t"),
        DataType::vector(4, Sign::Signed)
    );
    for operator in ["==", "!=", "===", "<", "<=", ">", ">=", "&&", "||"] {
        assert_eq!(
            typed(&scope, &format!("s {operator} t")),
            DataType::vector(1, Sign::Unsigned),
            "{operator}"
        );
    }
    for operator in ["&", "~&", "|", "~|", "^", "~^"] {
        assert_eq!(
            typed(&scope, &format!("{operator}s")),
            DataType::vector(1, Sign::Unsigned),
            "{operator}"
        );
    }
}

/// The signedness of an assignment target takes no part in the expression:
/// the value is extended by the sign of the right-hand side alone (§5.5.1,
/// §11.6.2 step 3 propagates the type to the operands of the expression).
#[test]
fn a_target_signedness_does_not_change_the_expression() {
    let scope = scope_of("localparam signed [7:0] s = -8'd1;");
    assert_eq!(hex(&eval_in(&scope, "s", "reg [15:0] u16")), "16'hffff");
    assert_eq!(hex(&eval_in(&scope, "s + 0", "reg [15:0] u16")), "16'hffff");
    assert_eq!(
        hex(&eval_in(&scope, "s + 8'd0", "reg [15:0] u16")),
        "16'h00ff"
    );
    assert_eq!(
        hex(&eval_in(&scope, "s >>> 2", "reg [15:0] u16")),
        "16'hffff"
    );
    assert_eq!(
        hex(&eval_in(&scope, "$unsigned(s)", "reg [15:0] u16")),
        "16'h00ff"
    );
}

/// A signed operand in an unsigned expression is converted to the unsigned
/// type of the expression, so it is zero extended (§5.5.1, §11.6.3).
#[test]
fn a_signed_operand_of_an_unsigned_expression_is_zero_extended() {
    let scope = scope_of("localparam integer i = -1;");
    assert_eq!(
        hex(&eval_in(&scope, "i + 1'b0", "reg [31:0] u32")),
        "32'hffffffff"
    );
    assert_eq!(eval(&scope, "i + 1'b0 < 0"), Value::bit(false));
    assert_eq!(eval(&scope, "i + 0 < 0"), Value::bit(true));
    assert_eq!(eval(&scope, "-1 < 1'b0"), Value::bit(false));
    assert_eq!(eval(&scope, "-1 < 0"), Value::bit(true));
}

/// A constant function is evaluated by running its body on constant
/// arguments (§10.3.5).
#[test]
fn a_constant_function_runs_its_body_on_constant_arguments() {
    let scope = scope_of(
        "function [7:0] myfunc; input [3:0] x; input y; integer i; reg [7:0] acc; \
         begin acc = 8'h00; for (i = 0; i < 4; i = i + 1) begin \
         if (x[i]) acc = acc | (y << i); end myfunc = acc; end endfunction",
    );
    assert_eq!(
        typed(&scope, "myfunc(4'd0, 1'b1)"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "myfunc(4'b1010, 1'b1)"),
        Value::int(10, 8, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "myfunc(4'hF, 1'b1)"),
        Value::int(15, 8, Sign::Unsigned)
    );
}

#[test]
fn the_helpers_report_what_an_expression_is() {
    let scope = scope_of("parameter P = 8'hFF; parameter integer N = 5;");
    assert_eq!(typed(&scope, "P"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(typed(&scope, "N"), DataType::integer());
    assert_eq!(typed(&scope, "5"), DataType::vector(32, Sign::Signed));
    assert_eq!(typed(&scope, "1.5"), DataType::real());
    assert_eq!(eval(&scope, "P[3:0]"), Value::int(15, 4, Sign::Unsigned));
    let mut diagnostics = Diagnostics::new();
    let unknown = typed_diags(&scope, "Q", &mut diagnostics);
    assert_eq!(unknown, DataType::Error);
    assert!(diagnostics.has_errors());
    let node = expr(&scope, "N + 1");
    let mut diagnostics = Diagnostics::new();
    let value = with_scope(&scope, &mut diagnostics, |evaluator| {
        evaluator.evaluate(&node, Some(&DataType::integer()))
    });
    assert_eq!(value, Some(Value::int(6, 32, Sign::Signed)));
    assert_eq!(dec(&eval(&scope, "P")), "255");
    assert_eq!(dec(&eval(&scope, "1.5 + 1")), "2.5");
}
