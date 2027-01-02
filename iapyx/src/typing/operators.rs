//! The operators of an expression: unary, binary, conditional,
//! concatenation and replication.

use crate::typing::expr::operands;
use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::case::{CaseComparison, DontCares};
use crate::typing::constructs::flag;
use crate::typing::data_type::{DataType, ElementType, RealType, VectorType};
use crate::typing::diagnostics::Diagnostics;
use crate::typing::evaluator::{
    checked_total, checked_width, ArrayTarget, Context, Evaluated, Evaluator, OperandState,
    StreamWidth, SELF,
};
use crate::typing::expr::{class_of, integral_bits, signs_together, wildcard_eq, Class, Index};
use crate::typing::literal::MAX_WIDTH;
use crate::typing::methods::compare;
use crate::typing::scope::LocalNames;
use crate::typing::value::Value;

/// The error of the empty braces `{}` that no unpacked array takes. They
/// are the unpacked array concatenation of no elements, which stands only
/// as the source of an assignment-like context whose target is an unpacked
/// array (IEEE 1800-2017 §10.10; Annex A.8.1, footnote 35), and a vector or
/// a string concatenation has at least one operand (§11.4.12).
pub(crate) const EMPTY_BRACES: &str =
    "`{}` is an empty unpacked array concatenation, which only an assignment to an unpacked \
     array takes: a vector or a string concatenation has at least one operand";

/// The type of `i ? j : k`: a real when a branch is one, a string when a
/// branch is one (IEEE 1800-2017 §6.16), and else the wider branch with the
/// signedness of both (Table 5-22: `max(L(j), L(k))`), of a two-state
/// element when the condition and each branch give a two-state type to the
/// result.
fn type_of_branches(if_true: &DataType, if_false: &DataType, two_state: bool) -> DataType {
    if if_true.is_real() || if_false.is_real() {
        return real_result(if_true, if_false);
    }
    if string_branches(if_true, if_false) {
        return DataType::String;
    }
    // Arms of the same enum or tagged union type keep it (§11.4.11).
    if (matches!(if_true, DataType::Enum(_))
        || matches!(if_true, DataType::Struct(record) if record.tagged))
        && if_true == if_false
    {
        return if_true.clone();
    }
    let sign = signs_together(
        if_true.sign().unwrap_or_default(),
        if_false.sign().unwrap_or_default(),
    );
    DataType::vector_of(
        if_true
            .bit_width()
            .unwrap_or(0)
            .max(if_false.bit_width().unwrap_or(0)),
        sign,
        two_state,
    )
}

/// Two string arms give a string result. As an extension, a bare integral
/// arm beside a string is converted as if cast to `string`. A string
/// literal beside an integral value stays integral (§5.9).
fn string_branches(if_true: &DataType, if_false: &DataType) -> bool {
    let string_or_integral = |ty: &DataType| *ty == DataType::String || ty.is_integral();
    (*if_true == DataType::String || *if_false == DataType::String)
        && string_or_integral(if_true)
        && string_or_integral(if_false)
}

/// The type of an integral operator's result, `width` bits wide: a `bit`
/// vector when each operand is of an integral two-state type, and a `logic`
/// vector otherwise (IEEE 1800-2017 §6.11.2, §11.3.4). A number literal is
/// of a four-state type whatever its digits (§5.7), so `a + 8'd0` is of a
/// four-state type where `a + b` over two two-state operands is not.
fn result_vector(width: u32, sign: Sign, operands: [&DataType; 2]) -> DataType {
    DataType::vector_of(
        width,
        sign,
        operands
            .iter()
            .all(|ty| ty.is_integral() && ty.is_two_state()),
    )
}

/// Whether a type takes part in arithmetic: an integral or a real.
fn numeric(ty: &DataType) -> bool {
    ty.is_integral() || ty.is_real()
}

/// The type of an operator whose value is not asked for, with the state its
/// operands carry forward.
fn typed_result(ty: DataType, two_state: bool) -> Evaluated {
    Evaluated::new(ty, None).computed(two_state)
}

/// The real type of an expression over reals: `shortreal` when both
/// operands are, `real` otherwise (IEEE 1800-2017 §6.3.3).
fn real_result(first: &DataType, second: &DataType) -> DataType {
    if *first == DataType::Real(RealType::Shortreal)
        && *second == DataType::Real(RealType::Shortreal)
    {
        DataType::shortreal()
    } else {
        DataType::real()
    }
}

/// The bits of an evaluated operand of an integral operator.
fn bits_of(value: &Option<Value>) -> Option<Vec4> {
    value.as_ref().and_then(integral_bits)
}

/// The real of an evaluated operand of an operator over reals.
fn real_number(value: &Option<Value>) -> Option<f64> {
    value
        .as_ref()
        .map(|value| value.as_real().unwrap_or(f64::NAN))
}

/// The value of an integral `+ - * / % & | ^ ~^ ^~` over two evaluated
/// operands. The operands are taken to the width of the evaluation, whichever
/// gave them their own width: a concatenation or a comparison keeps its
/// width inside a wider expression. `None` when an operand is not integral.
fn integral_arithmetic_value(
    kind: SyntaxKind,
    left: &Option<Value>,
    right: &Option<Value>,
    at_width: u32,
    sign: Sign,
) -> Option<Value> {
    let (Some(left), Some(right)) = (bits_of(left), bits_of(right)) else {
        return None;
    };
    let (left, right) = (left.resized(at_width, sign), right.resized(at_width, sign));
    Some(Value::Int(
        match kind {
            SyntaxKind::PLUS => left.add(&right, at_width, sign),
            SyntaxKind::DASH => left.sub(&right, at_width, sign),
            SyntaxKind::STAR => left.mul(&right, at_width, sign),
            SyntaxKind::SLASH => left.div(&right, at_width, sign),
            SyntaxKind::PERCENT => left.rem(&right, at_width, sign),
            SyntaxKind::AMP => left.and(&right, at_width, sign),
            SyntaxKind::PIPE => left.or(&right, at_width, sign),
            SyntaxKind::CARET => left.xor(&right, at_width, sign),
            _ => left.xnor(&right, at_width, sign),
        },
        sign,
    ))
}

/// The result determined by the left operand alone, if any.
fn short_circuit(kind: SyntaxKind, left: &Evaluated) -> Option<bool> {
    match (kind, left.value.as_ref().and_then(Value::truth)) {
        (SyntaxKind::AND2 | SyntaxKind::ARROW, Some(false)) | (SyntaxKind::OR2, Some(true)) => {
            Some(kind != SyntaxKind::AND2)
        }
        _ => None,
    }
}

/// A binary operand, including a value read through an already resolved lvalue.
#[derive(Clone, Copy)]
pub(super) enum Operand<'a> {
    Expression(&'a SyntaxElement),
    Value(&'a DataType, Option<&'a Value>, TextRange),
    /// The left operand already read in a chain of operators.
    Computed(&'a Evaluated, TextRange),
}

impl Operand<'_> {
    /// The operand typed on its own, in the state an operator reads it.
    fn typed(self, evaluator: &mut Evaluator<'_>) -> Evaluated {
        match self {
            Self::Expression(expression) => evaluator.value_of_element(expression, SELF, false),
            Self::Value(ty, value, _) => Evaluated::new(ty.clone(), value.cloned()),
            Self::Computed(result, _) => result.clone(),
        }
    }

    fn eval(self, evaluator: &mut Evaluator<'_>, ctx: Context) -> Evaluated {
        match self {
            Self::Expression(expression) => evaluator.eval_element(expression, ctx, true),
            Self::Value(ty, value, _) => Evaluated::new(ty.clone(), value.cloned()),
            Self::Computed(result, _) => result.clone(),
        }
    }

    fn range(self) -> TextRange {
        match self {
            Self::Expression(expression) => expression.text_range(),
            Self::Value(_, _, range) | Self::Computed(_, range) => range,
        }
    }
}

/// The error of a concatenation that holds nothing but replications with a
/// count of zero (IEEE 1800-2017 §11.4.12.1).
pub(crate) const NO_POSITIVE_OPERAND: &str =
    "a replication with a count of zero shall appear only in a concatenation with an operand of \
     a positive size";

/// Why a value cannot be the count of a packed replication (IEEE 1800-2017
/// §11.4.12.1); `None` for a valid one and for one with an error of its own.
/// An operand of a concatenation alone can be repeated zero times. One rule
/// for the typing layer and for lowering.
pub(crate) fn replication_count_error(count: &Index, zero: bool) -> Option<&'static str> {
    match count {
        Index::Known { number } if *number < 0 => Some("a replication count shall not be negative"),
        Index::Known { number: 0 } if !zero => Some("a replication count shall be positive"),
        Index::Known { .. } | Index::Broken => None,
        Index::Unknown => Some("a replication count shall be constant"),
    }
}

/// A select reads the replication before its enclosing concatenation can
/// ignore a zero-width operand (IEEE 1800-2017 §11.4.12.1).
pub(crate) fn zero_count_select(count: &Index, node: &SyntaxNode) -> Option<&'static str> {
    (matches!(count, Index::Known { number: 0 }) && node.child_node(SyntaxKind::SELECT).is_some())
        .then_some("a select of a replication with a zero count")
}

impl Evaluator<'_> {
    // ---- unary (IEEE 1364-2005 §5.1.1, §5.1.6, §5.1.7; IEEE 1800-2017 §11.4.2, §11.4.6, §11.4.8) ----

    pub(crate) fn unary(&mut self, unary: &ast::UnaryExpr, ctx: Context, want: bool) -> Evaluated {
        let node = unary.syntax();
        let operator = unary.op().unwrap_or_default().to_owned();
        let operands = operands(node);
        let [operand] = operands.as_slice() else {
            return self.error(node.text_range(), "the unary operator has no operand");
        };
        match operator.as_str() {
            "+" | "-" | "~" => self.sign_operator(&operator, operand, ctx, want),
            "&" | "~&" | "|" | "~|" | "^" | "~^" | "^~" => self.reduction(&operator, operand, want),
            "!" => self.logical_not(operand, want),
            other => self.error(
                node.text_range(),
                format!("`{other}` is not a unary operator"),
            ),
        }
    }

    /// `+`, `-` and `~`: the operand's type is the expression's type, so the
    /// context passes through (Table 5-22: `L(i)`).
    fn sign_operator(
        &mut self,
        operator: &str,
        operand: &SyntaxElement,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let evaluated = self.value_of_element(operand, ctx, want);
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        if evaluated.ty.is_real() {
            if operator == "~" {
                return self.error(
                    operand.text_range(),
                    format!(
                        "`~` needs an integral operand, and this is a {}",
                        evaluated.ty
                    ),
                );
            }
            let value = evaluated.value.map(|value| {
                Value::Real(match (operator, value.as_real()) {
                    ("-", Some(real)) => -real,
                    (_, Some(real)) => real,
                    (_, None) => f64::NAN,
                })
            });
            return Evaluated::new(evaluated.ty, value);
        }
        if !evaluated.ty.is_integral() {
            return self.error(
                operand.text_range(),
                format!(
                    "`{operator}` needs an integral or a real operand, and this is a {}",
                    evaluated.ty
                ),
            );
        }
        // The operand is taken to the width of the evaluation before the
        // operator runs (Table 5-22: `L(i)`, context-determined): `~x` in a
        // 12-bit target inverts the 12 bits `x` was extended to.
        let own_width = evaluated.ty.bit_width().unwrap_or(1);
        let sign = ctx
            .sign
            .unwrap_or_else(|| evaluated.ty.sign().unwrap_or_default());
        let at_width = ctx.width.unwrap_or(own_width).max(own_width);
        let value = bits_of(&evaluated.value).map(|bits| {
            let bits = bits.resized(at_width, sign);
            let bits = match operator {
                "-" => bits.neg(at_width, sign),
                "~" => bits.not(at_width, sign),
                _ => bits,
            };
            Value::Int(bits, sign)
        });
        let two_state = evaluated.operand_two_state();
        Evaluated::new(evaluated.ty, value).computed(two_state)
    }

    /// A reduction gives one bit from a self-determined operand.
    fn reduction(&mut self, operator: &str, operand: &SyntaxElement, want: bool) -> Evaluated {
        let evaluated = self.value_of_element(operand, SELF, want);
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        if !evaluated.ty.is_integral() {
            return self.error(
                operand.text_range(),
                format!(
                    "`{operator}` needs an integral operand, and this is a {}",
                    evaluated.ty
                ),
            );
        }
        let bit = bits_of(&evaluated.value).map(|bits| match operator {
            "&" => bits.reduce_and(),
            "~&" => bits.reduce_nand(),
            "|" => bits.reduce_or(),
            "~|" => bits.reduce_nor(),
            "^" => bits.reduce_xor(),
            _ => bits.reduce_xnor(),
        });
        flag(bit, evaluated.operand_two_state())
    }

    /// `!` reads the truth of any operand a condition may read.
    pub(crate) fn logical_not(&mut self, operand: &SyntaxElement, want: bool) -> Evaluated {
        let evaluated = self.value_of_element(operand, SELF, want);
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        if !truthful(&evaluated.ty) {
            return self.error(
                operand.text_range(),
                format!(
                    "`!` needs an integral, a real or a string operand, and this is a {}",
                    evaluated.ty
                ),
            );
        }
        // A value that an unknown bit leaves undecided has an unknown `!`.
        flag(
            evaluated
                .value
                .as_ref()
                .map(|value| value.truth().map_or(Bit::X, |truth| Bit::from_bool(!truth))),
            evaluated.operand_two_state(),
        )
    }

    // ---- binary (§5.1.1 to §5.1.5, §5.1.8; §11.4.2 to §11.4.7, §11.4.9, §11.4.10) ----

    pub(crate) fn binary(
        &mut self,
        binary: &ast::BinaryExpr,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let node = binary.syntax();
        let operands = operands(node);
        let [lhs, rhs] = operands.as_slice() else {
            return self.error(node.text_range(), "the binary operator has no operands");
        };
        // The operator is the one token of a binary operator's class: a
        // string literal is a token too, and may stand as an operand.
        let Some(kind) = node
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .map(|token| token.kind())
            .find(|kind| class_of(*kind).is_some())
        else {
            return self.error(
                node.text_range(),
                "this token is not a binary operator here",
            );
        };
        // A type reference stands as an operand of an equality or a case
        // equality operator alone, compared with another (IEEE 1800-2017
        // §6.23).
        if let Some(evaluated) = self.type_comparison(node, kind, lhs, rhs, want) {
            return evaluated;
        }
        match class_of(kind) {
            Some(Class::Arithmetic | Class::Bitwise)
                if self.in_select_bound && lhs.kind() == SyntaxKind::BINARY_EXPR =>
            {
                self.arithmetic_chain(kind, lhs, rhs, ctx, want)
            }
            Some(Class::Arithmetic | Class::Bitwise) => self.arithmetic(
                kind,
                Operand::Expression(lhs),
                Operand::Expression(rhs),
                ctx,
                want,
            ),
            Some(Class::Power | Class::Shift) => self.sized_by_left(
                kind,
                Operand::Expression(lhs),
                Operand::Expression(rhs),
                ctx,
                want,
            ),
            Some(Class::Comparison | Class::Equality) => self.comparison(kind, lhs, rhs, want),
            Some(Class::Logical) => self.logical(kind, lhs, rhs, want),
            _ => unreachable!("a binary operator is of one class"),
        }
    }

    /// Parse-time grouping to the left (§11.3.2) can make a flat bound
    /// arbitrarily deep. Type the chain from the left, then read its values
    /// in the width and sign of the whole integral expression (§11.6–11.8).
    /// A real operand ends that integral part and takes it at its own size.
    fn arithmetic_chain(
        &mut self,
        kind: SyntaxKind,
        lhs: &SyntaxElement,
        rhs: &SyntaxElement,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let mut steps = vec![(kind, rhs.clone())];
        let mut first = lhs.clone();
        while let SyntaxElement::Node(node) = &first {
            let Some(binary) = ast::BinaryExpr::cast(node.clone()) else {
                break;
            };
            let Some(op) = binary.op_token().map(|token| token.kind()) else {
                break;
            };
            if !matches!(class_of(op), Some(Class::Arithmetic | Class::Bitwise)) {
                break;
            }
            let parts = operands(node);
            let [left, right] = parts.as_slice() else {
                break;
            };
            if let Some(error) = self.type_comparison(node, op, left, right, want) {
                return error;
            }
            steps.push((op, right.clone()));
            first = left.clone();
        }
        let mut at = SELF;
        let mut integral = 0;
        let mut range = first.text_range();
        let mut result = self.value_of_element(&first, SELF, false);
        for (op, right) in steps.iter().rev() {
            result = self.arithmetic(
                *op,
                Operand::Computed(&result, range),
                Operand::Expression(right),
                SELF,
                false,
            );
            range = range.cover(right.text_range());
            if result.ty.is_integral() {
                integral += 1;
                at.width = result.ty.bit_width();
                at.sign = result.ty.sign();
            }
        }
        if !want || result.ty == DataType::Error {
            return result;
        }
        if result.ty.is_integral() {
            at.width = at.width.max(ctx.width);
            at.sign = ctx.sign.or(at.sign);
        }
        range = first.text_range();
        result = self.value_of_element(&first, at, true);
        for (i, (op, right)) in steps.iter().rev().enumerate() {
            if i == integral {
                at = SELF;
            }
            // These operators evaluate both operands, even when a variable
            // read in the left operand prevented a constant result.
            if result.ty == DataType::Error {
                self.eval_element(right, at, true);
                continue;
            }
            result = self.arithmetic(
                *op,
                Operand::Computed(&result, range),
                Operand::Expression(right),
                at,
                true,
            );
            range = range.cover(right.text_range());
        }
        result
    }

    /// Check the binary operation of a compound assignment or increment.
    /// When a value is wanted, evaluate and convert the result for storage.
    pub(super) fn assignment_operator(
        &mut self,
        kind: SyntaxKind,
        lhs: Operand<'_>,
        rhs: Operand<'_>,
        target: &DataType,
        want: bool,
    ) -> Result<Option<Value>, ()> {
        let ctx = Context::of_target(target);
        let result = match class_of(kind) {
            Some(Class::Arithmetic | Class::Bitwise) => self.arithmetic(kind, lhs, rhs, ctx, want),
            Some(Class::Shift) => self.sized_by_left(kind, lhs, rhs, ctx, want),
            _ => unreachable!("assignment operators use arithmetic, bitwise or shift operators"),
        };
        if result.ty == DataType::Error {
            return Err(());
        }
        if result.incompatible_assignment(target, want) {
            self.diags.error(
                lhs.range().cover(rhs.range()),
                format!(
                    "the result of {} has type `{}`, and the target has type `{target}`",
                    kind.name(),
                    result.ty
                ),
            );
            return Err(());
        }
        Ok(result.value.map(|value| value.convert_to(target)))
    }

    /// `+ - * / % & | ^ ~^ ^~`: the operands are evaluated at the width of
    /// the context and the widest operand, with the signedness of both
    /// (Table 5-22: `max(L(i), L(j))`). The result has a two-state type when
    /// each operand is of a two-state type, and it gives a two-state type to
    /// the expression it stands in when each operand gives it one and the
    /// value holds no unknown bit.
    pub(super) fn arithmetic(
        &mut self,
        kind: SyntaxKind,
        lhs: Operand<'_>,
        rhs: Operand<'_>,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let first_operand = lhs.typed(self);
        let second_operand = rhs.typed(self);
        let (first, second) = (&first_operand.ty, &second_operand.ty);
        if first == &DataType::Error || second == &DataType::Error {
            return Self::poison();
        }
        if !numeric(first) || !numeric(second) {
            return self.operands_not_numeric(kind, lhs.range().cover(rhs.range()), first, second);
        }
        if first.is_real() || second.is_real() {
            return self.real_arithmetic(kind, lhs, rhs, first, second, want);
        }
        let (Some(first_width), Some(second_width)) = (first.bit_width(), second.bit_width())
        else {
            return self.no_bits(first, lhs.range());
        };
        let Ok(width) = checked_width(first_width.max(second_width), "the expression") else {
            return self.error(lhs.range().cover(rhs.range()), "the expression is too wide");
        };
        let own_sign = signs_together(
            first.sign().unwrap_or_default(),
            second.sign().unwrap_or_default(),
        );
        let ty = result_vector(width, own_sign, [first, second]);
        if !want {
            return typed_result(
                ty,
                first_operand.operand_two_state() && second_operand.operand_two_state(),
            );
        }
        // The type is signed when both operands are; the evaluation takes the
        // signedness of the whole expression the operator is in (§5.5.1).
        let sign = ctx.sign.unwrap_or(own_sign);
        let at_width = ctx.width.map_or(width, |context| context.max(width));
        self.integral_arithmetic(kind, lhs, rhs, at_width, sign, ty)
    }

    /// Reports an arithmetic or a bitwise operator with an operand that is
    /// neither integral nor real.
    fn operands_not_numeric(
        &mut self,
        kind: SyntaxKind,
        range: TextRange,
        first: &DataType,
        second: &DataType,
    ) -> Evaluated {
        self.error(
            range,
            format!(
                "{} needs integral or real operands, not `{first}` and `{second}`",
                kind.name()
            ),
        )
    }

    /// Reports an operator over a type that has no bits, as an unsized one.
    fn no_bits(&mut self, ty: &DataType, range: TextRange) -> Evaluated {
        self.error(range, format!("`{ty}` has no bits"))
    }

    /// [`Self::arithmetic`] where an operand is real: the value is a real
    /// for the arithmetic operators, and a bitwise operator is refused.
    fn real_arithmetic(
        &mut self,
        kind: SyntaxKind,
        lhs: Operand<'_>,
        rhs: Operand<'_>,
        first: &DataType,
        second: &DataType,
        want: bool,
    ) -> Evaluated {
        if matches!(class_of(kind), Some(Class::Bitwise)) {
            return self.error(
                lhs.range().cover(rhs.range()),
                format!("{} needs integral operands, and one is real", kind.name()),
            );
        }
        if !want {
            return Evaluated::new(real_result(first, second), None);
        }
        let left = lhs.eval(self, SELF);
        let right = rhs.eval(self, SELF);
        if left.ty == DataType::Error || right.ty == DataType::Error {
            return Self::poison();
        }
        let value = match (real_number(&left.value), real_number(&right.value)) {
            (Some(left), Some(right)) => Some(Value::Real(match kind {
                SyntaxKind::PLUS => left + right,
                SyntaxKind::DASH => left - right,
                SyntaxKind::STAR => left * right,
                SyntaxKind::SLASH => left / right,
                _ => left % right,
            })),
            _ => None,
        };
        Evaluated::new(real_result(first, second), value)
    }

    /// [`Self::arithmetic`] of integral operands, evaluated `width` bits
    /// wide and with the signedness of the whole expression the operator is
    /// in (§5.5.1).
    fn integral_arithmetic(
        &mut self,
        kind: SyntaxKind,
        lhs: Operand<'_>,
        rhs: Operand<'_>,
        width: u32,
        sign: Sign,
        ty: DataType,
    ) -> Evaluated {
        let at = Context {
            width: Some(width),
            sign: Some(sign),
            zero_replication: false,
        };
        let left = lhs.eval(self, at);
        let right = rhs.eval(self, at);
        if left.ty == DataType::Error || right.ty == DataType::Error {
            return Self::poison();
        }
        let two_state = left.operand_two_state() && right.operand_two_state();
        let value = integral_arithmetic_value(kind, &left.value, &right.value, width, sign);
        Evaluated::new(ty, value).computed(two_state)
    }

    /// `i ** j`, `i << j`, `i >> j`, `i <<< j` and `i >>> j`: the left operand
    /// is context-determined and the right one self-determined (Table 5-22:
    /// `L(i)`). An integral result has a two-state type when both operands
    /// are of two-state types. `**` also takes real operands.
    fn sized_by_left(
        &mut self,
        kind: SyntaxKind,
        lhs: Operand<'_>,
        rhs: Operand<'_>,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let first_operand = lhs.typed(self);
        let second_operand = rhs.typed(self);
        let (first, second) = (&first_operand.ty, &second_operand.ty);
        if first == &DataType::Error || second == &DataType::Error {
            return Self::poison();
        }
        let power = class_of(kind) == Some(Class::Power);
        let accepted = |ty: &DataType| if power { numeric(ty) } else { ty.is_integral() };
        if !accepted(first) || !accepted(second) {
            let needed = if power {
                "integral or real"
            } else {
                "integral"
            };
            return self.error(
                lhs.range().cover(rhs.range()),
                format!(
                    "{} needs {needed} operands, not `{first}` and `{second}`",
                    kind.name()
                ),
            );
        }
        // Only `**` gets this far with a real operand.
        if first.is_real() || second.is_real() {
            if !want {
                return Evaluated::new(real_result(first, second), None);
            }
            let left = lhs.eval(self, SELF);
            let right = rhs.eval(self, SELF);
            let value = match (real_number(&left.value), real_number(&right.value)) {
                (Some(left), Some(right)) => Some(Value::Real(left.powf(right))),
                _ => None,
            };
            return Evaluated::new(real_result(first, second), value);
        }
        let Some(width) = first.bit_width() else {
            return self.no_bits(first, lhs.range());
        };
        let own_sign = first.sign().unwrap_or_default();
        let right_sign = second.sign().unwrap_or_default();
        let ty = result_vector(width, own_sign, [first, second]);
        if !want {
            return Evaluated::new(ty, None)
                .computed(first_operand.operand_two_state() && second_operand.operand_two_state());
        }
        // The signedness of the whole expression, which `>>>` reads too: in
        // an unsigned one it is a logical shift (§5.1.10).
        let sign = ctx.sign.unwrap_or(own_sign);
        let width = ctx.width.map_or(width, |context| context.max(width));
        let at = Context {
            width: Some(width),
            sign: Some(sign),
            zero_replication: false,
        };
        let left = lhs.eval(self, at);
        let right = rhs.eval(self, SELF);
        if left.ty == DataType::Error || right.ty == DataType::Error {
            return Self::poison();
        }
        let value = match (bits_of(&left.value), bits_of(&right.value)) {
            (Some(left), Some(right)) => {
                // The left operand is taken to the width of the evaluation.
                let left = left.resized(width, sign);
                Some(Value::Int(
                    match kind {
                        _ if power => left.pow(&right, width, sign, right_sign),
                        SyntaxKind::SHL | SyntaxKind::ASHL => left.shl(&right, width, sign),
                        SyntaxKind::SHR => left.shr(&right, width, sign),
                        _ => left.shr_arithmetic(&right, width, sign),
                    },
                    sign,
                ))
            }
            _ => None,
        };
        Evaluated::new(ty, value).computed(left.operand_two_state() && right.operand_two_state())
    }

    /// `< <= > >= == != === !== ==? !=?`: one bit, from operands evaluated
    /// at the width of the wider one, outside the context (Table 5-22: one
    /// bit). The bit is `bit` when each operand is of a two-state type, and
    /// `logic` otherwise, as it is for a real operand. String equality
    /// accepts two strings or a string and an integral value. String
    /// ordering accepts two strings or a string and a string literal
    /// (§6.16, Table 6-9), and gives a two-state bit in the lexicographic
    /// order whose sign `compare` gives (§6.16.6). `===` and `!==` take two
    /// strings or a string and an integral operand, using plain `case`
    /// matching (§11.3, Table 11-1). `==`, `!=`, `===` and `!==` compare
    /// two values of one unpacked type part by part.
    fn comparison(
        &mut self,
        kind: SyntaxKind,
        lhs: &SyntaxElement,
        rhs: &SyntaxElement,
        want: bool,
    ) -> Evaluated {
        let range = lhs.text_range().cover(rhs.text_range());
        if !self.type_tagged_pair((lhs, &LocalNames::default()), rhs) {
            return Self::poison();
        }
        let first_operand = self.value_of_element(lhs, SELF, false);
        let second_operand = self.value_of_element(rhs, SELF, false);
        let (first, second) = (&first_operand.ty, &second_operand.ty);
        if first == &DataType::Error || second == &DataType::Error {
            return Self::poison();
        }
        let left_string = *first == DataType::String;
        let right_string = *second == DataType::String;
        let string_order = matches!(
            kind,
            SyntaxKind::LT | SyntaxKind::LE | SyntaxKind::GT | SyntaxKind::GE
        ) && can_order_strings(lhs, first, rhs, second);
        let equality = matches!(kind, SyntaxKind::EQ2 | SyntaxKind::NE);
        let case_equality = matches!(kind, SyntaxKind::EQ3 | SyntaxKind::NE3);
        let string_equality = (equality || case_equality)
            && ((left_string && (right_string || second.is_integral()))
                || (right_string && first.is_integral()));
        if string_order || string_equality {
            // A case equality's bit is never `x`, and a string is two-state.
            let two_state = string_order || case_equality;
            if !want {
                return flag(None, two_state);
            }
            let left = self.eval_element(lhs, SELF, want);
            let right = self.eval_element(rhs, SELF, want);
            let value = left
                .value
                .as_ref()
                .zip(right.value.as_ref())
                .and_then(|(left, right)| {
                    if case_equality {
                        let equal = CaseComparison::String.matches(left, right, DontCares::None)?;
                        Some(Bit::from_bool(equal == (kind == SyntaxKind::EQ3)))
                    } else {
                        Some(compare_strings(kind, &string_of(left)?, &string_of(right)?))
                    }
                });
            return flag(value, two_state);
        }
        if (equality || case_equality) && (first.is_aggregate() || second.is_aggregate()) {
            return self.unpacked_equality(kind, lhs, rhs, first, second, want);
        }
        if !numeric(first) || !numeric(second) {
            return self.error(
                range,
                format!(
                    "{} needs integral or real operands, not `{first}` and `{second}`",
                    kind.name()
                ),
            );
        }
        if first.is_real() || second.is_real() {
            if !matches!(
                kind,
                SyntaxKind::LT
                    | SyntaxKind::LE
                    | SyntaxKind::GT
                    | SyntaxKind::GE
                    | SyntaxKind::EQ2
                    | SyntaxKind::NE
            ) {
                return self.error(
                    range,
                    format!("{} needs integral operands, and one is real", kind.name()),
                );
            }
            if !want {
                return flag(None, false);
            }
            let left = self.eval_element(lhs, SELF, want);
            let right = self.eval_element(rhs, SELF, want);
            let value = match (real_number(&left.value), real_number(&right.value)) {
                (Some(left), Some(right)) => {
                    // A NaN compares as in IEEE 754: every relation is
                    // false but `!=`, which is true.
                    Some(Bit::from_bool(match kind {
                        SyntaxKind::LT => left < right,
                        SyntaxKind::LE => left <= right,
                        SyntaxKind::GT => left > right,
                        SyntaxKind::GE => left >= right,
                        SyntaxKind::EQ2 => left == right,
                        _ => left != right,
                    }))
                }
                _ => Some(Bit::X),
            };
            return flag(value, false);
        }
        let (Some(first_width), Some(second_width)) = (first.bit_width(), second.bit_width())
        else {
            return self.no_bits(first, range);
        };
        let Ok(width) = checked_width(first_width.max(second_width), "the comparison") else {
            return self.error(range, "the comparison is too wide");
        };
        let sign = signs_together(
            first.sign().unwrap_or_default(),
            second.sign().unwrap_or_default(),
        );
        if !want {
            return flag(
                None,
                first_operand.operand_two_state() && second_operand.operand_two_state(),
            );
        }
        let at = Context {
            width: Some(width),
            sign: Some(sign),
            zero_replication: false,
        };
        let left = self.eval_element(lhs, at, want);
        let right = self.eval_element(rhs, at, want);
        if left.ty == DataType::Error || right.ty == DataType::Error {
            return Self::poison();
        }
        let bit = match (bits_of(&left.value), bits_of(&right.value)) {
            (Some(left), Some(right)) if true => {
                let (left, right) = (left.resized(width, sign), right.resized(width, sign));
                Some(match kind {
                    SyntaxKind::LT => left.lt(&right, sign),
                    SyntaxKind::LE => left.le(&right, sign),
                    SyntaxKind::GT => left.gt(&right, sign),
                    SyntaxKind::GE => left.ge(&right, sign),
                    SyntaxKind::EQ2 => left.eq(&right, sign),
                    SyntaxKind::NE => left.ne(&right, sign),
                    SyntaxKind::EQ3 => left.case_eq(&right, sign),
                    SyntaxKind::NE3 => left.case_ne(&right, sign),
                    SyntaxKind::EQ_QUESTION => wildcard_eq(&left, &right),
                    _ => match wildcard_eq(&left, &right) {
                        Bit::Zero => Bit::One,
                        Bit::One => Bit::Zero,
                        Bit::X => Bit::X,
                        Bit::Z => Bit::X,
                    },
                })
            }
            _ => None,
        };
        flag(bit, left.operand_two_state() && right.operand_two_state())
    }

    /// `==`, `!=`, `===` and `!==` over two values of one unpacked type
    /// (IEEE 1800-2017 §11.2.2, §11.4.5): the operands shall be of
    /// equivalent types (§6.22.2), and each pair of elements or members
    /// compares under the operator. Under `==` a pair that differs makes the
    /// whole differ and otherwise a pair that is ambiguous makes the whole
    /// ambiguous; under `===` an `x` or a `z` bit matches the same bit, so
    /// the result is always known. The bit is `bit` when each operand is of
    /// a two-state type in every part, and `logic` otherwise.
    fn unpacked_equality(
        &mut self,
        kind: SyntaxKind,
        lhs: &SyntaxElement,
        rhs: &SyntaxElement,
        first: &DataType,
        second: &DataType,
        want: bool,
    ) -> Evaluated {
        if !(first.is_aggregate() && second.is_aggregate() && first.equivalent_element(second)) {
            return self.error(
                lhs.text_range().cover(rhs.text_range()),
                format!(
                    "{} compares operands of equivalent types, not `{first}` and `{second}`",
                    kind.name()
                ),
            );
        }
        let two_state = first.wholly_two_state() && second.wholly_two_state();
        if !want {
            return flag(None, two_state);
        }
        let left = self.eval_element(lhs, SELF, want);
        let right = self.eval_element(rhs, SELF, want);
        if left.ty == DataType::Error || right.ty == DataType::Error {
            return Self::poison();
        }
        let bit = match (&left.value, &right.value) {
            (Some(left), Some(right)) => {
                let equal = match kind {
                    SyntaxKind::EQ2 | SyntaxKind::NE => logical_equality(left, right),
                    _ => Bit::from_bool(case_equality(left, right)),
                };
                Some(match equal {
                    equal if matches!(kind, SyntaxKind::EQ2 | SyntaxKind::EQ3) => equal,
                    Bit::Zero => Bit::One,
                    Bit::One => Bit::Zero,
                    _ => Bit::X,
                })
            }
            _ => None,
        };
        flag(bit, two_state)
    }

    /// `&& || -> <->`: one bit, from the truth of self-determined operands.
    /// The bit is `bit` when each operand is of a two-state type.
    fn logical(
        &mut self,
        kind: SyntaxKind,
        lhs: &SyntaxElement,
        rhs: &SyntaxElement,
        want: bool,
    ) -> Evaluated {
        let first_operand = self.value_of_element(lhs, SELF, false);
        let second_operand = self.value_of_element(rhs, SELF, false);
        let (first, second) = (&first_operand.ty, &second_operand.ty);
        if first == &DataType::Error || second == &DataType::Error {
            return Self::poison();
        }
        if !truthful(first) || !truthful(second) {
            return self.error(
                lhs.text_range().cover(rhs.text_range()),
                format!(
                    "{} needs integral, real or string operands, not `{first}` and `{second}`",
                    kind.name()
                ),
            );
        }
        if !want {
            return flag(
                None,
                first_operand.operand_two_state() && second_operand.operand_two_state(),
            );
        }
        let left = self.eval_element(lhs, SELF, want);
        // The right operand of `&&`, `||` and `->` is not evaluated once the
        // left one decides the result, so a pop it holds removes nothing
        // (IEEE 1800-2017 §11.4.7); it is still typed.
        let right = if let Some(result) = short_circuit(kind, &left) {
            let right = self.skipped_logical_operand(rhs);
            if left.ty == DataType::Error || right.ty == DataType::Error {
                return Self::poison();
            }
            let two_state = left.operand_two_state() && right.operand_two_state();
            return flag(Some(Bit::from_bool(result)), two_state);
        } else {
            self.eval_element(rhs, SELF, want)
        };
        if left.ty == DataType::Error || right.ty == DataType::Error {
            return Self::poison();
        }
        if left.value.is_none() || right.value.is_none() {
            return flag(None, left.operand_two_state() && right.operand_two_state());
        }
        let two_state = left.operand_two_state() && right.operand_two_state();
        let (left, right) = (
            left.value.as_ref().and_then(Value::truth),
            right.value.as_ref().and_then(Value::truth),
        );
        let decided: Option<bool> = match kind {
            SyntaxKind::AND2 => match (left, right) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            SyntaxKind::OR2 => match (left, right) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            SyntaxKind::ARROW => match (left, right) {
                (Some(false), _) | (_, Some(true)) => Some(true),
                (Some(true), Some(false)) => Some(false),
                _ => None,
            },
            _ => match (left, right) {
                (Some(left), Some(right)) => Some(left == right),
                _ => None,
            },
        };
        flag(Some(decided.map_or(Bit::X, Bit::from_bool)), two_state)
    }

    /// A skipped conditional may use a constant function's result to select
    /// an arm. Fold its predicate with the enclosing evaluator's limits
    /// and keep speculative diagnostics local to the probe.
    fn skipped_predicate_truth(&self, condition: &SyntaxElement) -> Option<bool> {
        let SyntaxElement::Node(condition) = condition else {
            return None;
        };
        self.skipped_value(|probe| probe.eval(condition, SELF, true).value)
            .as_ref()
            .and_then(Value::truth)
    }

    // ---- conditional (IEEE 1364-2005 §5.1.8; IEEE 1800-2017 §11.4.11) ----

    /// The result operands of `?:` and `min:typ:max` inherit any unpacked
    /// array target, including when only their types are needed (§10.8).
    fn result_operand(
        &mut self,
        operand: &SyntaxElement,
        ctx: Context,
        want: bool,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        match operand {
            SyntaxElement::Node(node) => {
                let evaluated = self.eval_in(node, ctx, want, array);
                self.only_value(evaluated, node.text_range())
            }
            SyntaxElement::Token(_) => self.value_of_element(operand, ctx, want),
        }
    }

    /// `i ? j : k`: the condition is self-determined; the branches take the
    /// width of the wider one and the context (Table 5-22: `max(L(j), L(k))`).
    /// The result has a two-state type when the condition and each branch
    /// are of two-state types, and gives a two-state type to the expression
    /// it stands in when each of the three gives it one. Under an ambiguous
    /// condition, arms of an unpacked type give their common value when they
    /// agree. Arms that differ are combined element by element when they are
    /// arrays of one length, and give the default of the type otherwise
    /// (IEEE 1800-2017 §11.4.11, Table 7-1).
    pub(super) fn conditional(
        &mut self,
        conditional: &ast::ConditionalExpr,
        ctx: Context,
        want: bool,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        let node = conditional.syntax();
        let operands = operands(node);
        let [condition, if_true, if_false] = operands.as_slice() else {
            return self.error(
                node.text_range(),
                "the conditional operator needs a condition and two branches",
            );
        };
        // The variables a `matches` of the condition binds are read by the
        // first branch alone (IEEE 1800-2017 §12.6.3).
        let (condition_operand, mut names, matching) =
            match self.pattern_predicate(condition, false) {
                Some((operand, names)) => (operand, names, true),
                None => {
                    let operand = self.value_of_element(condition, SELF, false);
                    (operand, Default::default(), false)
                }
            };
        // A predicate that failed leaves its variables unbound: the first
        // branch, which reads them, would report each as unknown. The second
        // is read where it takes no type from the first.
        if matching && condition_operand.ty == DataType::Error {
            if self.holds_tagged_types(&self.untyped_tagged(if_false)) {
                self.result_operand(if_false, SELF, false, array);
            }
            return Self::poison();
        }
        let early_truth = condition_operand.value.as_ref().and_then(Value::truth);
        // A branch that is a tagged union expression takes the type of the
        // other (IEEE 1800-2017 §11.9), each read in its own scope.
        if !self.type_tagged_pair((if_true, &names), if_false) {
            return Self::poison();
        }
        let true_operand = self.with_local_names(&names, |inner| {
            inner.result_operand(if_true, SELF, false, array)
        });
        let false_operand = self.result_operand(if_false, SELF, false, array);
        let typed_two_state = condition_operand.operand_two_state()
            && true_operand.operand_two_state()
            && false_operand.operand_two_state();
        let width = (true_operand.ty.is_aggregate() && false_operand.ty.is_aggregate())
            .then(|| StreamWidth::of_arms(&true_operand, &false_operand))
            .flatten();
        let (condition_type, true_type, false_type) =
            (&condition_operand.ty, true_operand.ty, false_operand.ty);
        if [condition_type, &true_type, &false_type].contains(&&DataType::Error) {
            return Self::poison();
        }
        if !truthful(condition_type) {
            return self.error(
                condition.text_range(),
                format!("the condition of `?:` shall be integral, real or a string, not `{condition_type}`"),
            );
        }
        let aggregate = true_type.is_aggregate() || false_type.is_aggregate();
        // The call of a function declared `void` gives neither branch a
        // value (IEEE 1800-2017 §13.4.1), whichever one is selected and
        // whether or not the value is asked for here.
        if true_type == DataType::Void
            || false_type == DataType::Void
            || aggregate
                && !(true_type.is_aggregate()
                    && false_type.is_aggregate()
                    && true_type.equivalent_element(&false_type))
        {
            return self.error(
                node.text_range(),
                format!("the branches of `?:` are `{true_type}` and `{false_type}`"),
            );
        }
        if !want {
            if let Some(reads) = &self.skipped_reads {
                // Check both arms first. If both are legal value reads,
                // even a recursive predicate can stay unevaluated.
                let truth = early_truth.or_else(|| {
                    // A pattern's predicate is not folded here: both arms
                    // keep their reads.
                    if matching {
                        None
                    } else if reads.borrow().fold_predicates {
                        self.skipped_predicate_truth(condition)
                    } else {
                        reads.borrow_mut().has_deferred_predicate = true;
                        None
                    }
                });
                if let Some(take_true) = truth {
                    if let SyntaxElement::Node(node) = if take_true { if_false } else { if_true } {
                        reads.borrow_mut().site().untaken_arms.push(node.clone());
                    }
                }
            }
            if aggregate {
                return Evaluated::new(true_type, None).streamed_as(width);
            }
            let ty = type_of_branches(&true_type, &false_type, typed_two_state);
            return Evaluated::new(ty, None).computed(typed_two_state);
        }
        let condition = if matching {
            let Some((condition, bound)) = self.pattern_predicate(condition, want) else {
                return Self::poison();
            };
            names = bound;
            condition
        } else {
            self.eval_element(condition, SELF, want)
        };
        if condition.ty == DataType::Error {
            return Self::poison();
        }
        let truth = condition.value.as_ref().and_then(Value::truth);
        if let Some(take_true) = truth {
            let skipped = if take_true { if_false } else { if_true };
            let checked = if take_true {
                self.check_untaken_expression(skipped)
            } else {
                self.with_local_names(&names, |inner| inner.check_untaken_expression(skipped))
            };
            if !checked {
                return Self::poison();
            }
        }
        if aggregate {
            let selected = match truth {
                Some(true) => if_true,
                Some(false) => if_false,
                // Under an ambiguous condition both arms are read and
                // compared, as the arms of a real or a string conditional
                // are.
                None => {
                    return self.ambiguous_branches(
                        node,
                        &condition.value,
                        (if_true, &names),
                        if_false,
                        &true_type,
                        array,
                    );
                }
            };
            let branch = if truth == Some(true) {
                self.with_local_names(&names, |inner| {
                    inner.result_operand(selected, SELF, true, array)
                })
            } else {
                self.result_operand(selected, SELF, true, array)
            };
            return if branch.ty == DataType::Error {
                branch
            } else {
                Evaluated::new(true_type, branch.value).streamed_as(width)
            };
        }
        if true_type.is_real() || false_type.is_real() {
            if !numeric(&true_type) || !numeric(&false_type) {
                return self.error(
                    node.text_range(),
                    format!("the branches of `?:` are `{true_type}` and `{false_type}`"),
                );
            }
            // Only the branch the condition selects runs when it is known:
            // the other may be a call that never ends.
            let left = self.first_branch(&names, if_true, SELF, want, truth != Some(false));
            let right = self.branch(if_false, SELF, want, truth != Some(true));
            if left.ty == DataType::Error || right.ty == DataType::Error {
                return Self::poison();
            }
            // An integral arm reads as a real by its known bits, an `x` or a
            // `z` bit reading 0 (IEEE 1364-2005 §4.8.2), as Icarus Verilog
            // 13.0 and Verilator 5.054 read `1 ? 8'hx1 : 2.0`: 1.0.
            let value = match truth {
                Some(true) => real_number(&left.value),
                Some(false) => real_number(&right.value),
                // With an ambiguous condition the real result is the common
                // value when the branches agree, and zero otherwise.
                None => real_number(&left.value)
                    .zip(real_number(&right.value))
                    .map(|(left, right)| if left == right { left } else { 0.0 }),
            }
            .map(Value::Real);
            return Evaluated::new(real_result(&true_type, &false_type), value);
        }
        if true_type == DataType::String || false_type == DataType::String {
            if !string_branches(&true_type, &false_type) {
                return self.error(
                    node.text_range(),
                    format!("the branches of `?:` are `{true_type}` and `{false_type}`"),
                );
            }
            let left = self.first_branch(&names, if_true, SELF, want, truth != Some(false));
            let right = self.branch(if_false, SELF, want, truth != Some(true));
            if left.ty == DataType::Error || right.ty == DataType::Error {
                return Self::poison();
            }
            // Only the evaluated arms can contribute to the result. An `x`
            // or a `z` bit in an integral arm names no character.
            let left = left.value.filter(|_| truth != Some(false));
            let right = right.value.filter(|_| truth != Some(true));
            if [&left, &right]
                .iter()
                .any(|value| matches!(value, Some(Value::Int(bits, _)) if !bits.is_two_state()))
            {
                return self.error(
                    node.text_range(),
                    "a branch of `?:` read as a string holds an `x` or a `z` bit",
                );
            }
            let left = left.map(|value| value.convert_to(&DataType::String));
            let right = right.map(|value| value.convert_to(&DataType::String));
            let value = match truth {
                Some(true) => left,
                Some(false) => right,
                // Under x or z, equal strings keep their value and unequal
                // strings give "" (IEEE 1800-2017 §11.4.11, Table 7-1).
                None if left == right => left,
                None if condition.value.is_some() && left.is_some() && right.is_some() => {
                    Some(Value::string(""))
                }
                None => None,
            };
            return Evaluated::new(DataType::String, value);
        }
        let (Some(true_width), Some(false_width)) = (true_type.bit_width(), false_type.bit_width())
        else {
            return self.error(
                node.text_range(),
                format!("the branches of `?:` are `{true_type}` and `{false_type}`"),
            );
        };
        let Ok(width) = checked_width(true_width.max(false_width), "the conditional") else {
            return self.error(node.text_range(), "the conditional is too wide");
        };
        let own_sign = signs_together(
            true_type.sign().unwrap_or_default(),
            false_type.sign().unwrap_or_default(),
        );
        // The type is the one a read without a value gives (above): the
        // wider branch, of a two-state element when the condition and each
        // branch give a two-state type to the operator they stand in.
        let result = type_of_branches(&true_type, &false_type, typed_two_state);
        let sign = ctx.sign.unwrap_or(own_sign);
        let at = Context {
            width: Some(ctx.width.map_or(width, |context| context.max(width))),
            sign: Some(sign),
            zero_replication: false,
        };
        let left = self.first_branch(&names, if_true, at, want, truth != Some(false));
        let right = self.branch(if_false, at, want, truth != Some(true));
        if left.ty == DataType::Error || right.ty == DataType::Error {
            return Self::poison();
        }
        // The branches are taken to the width of the evaluation.
        let to = at.width.unwrap_or(width);
        let value = match (truth, bits_of(&left.value), bits_of(&right.value)) {
            (Some(true), Some(left), _) => Some(left.resized(to, sign)),
            (Some(false), _, Some(right)) => Some(right.resized(to, sign)),
            (None, Some(left), Some(right)) => bits_of(&condition.value).map(|condition| {
                Vec4::select(
                    &condition,
                    &left.resized(to, sign),
                    &right.resized(to, sign),
                    to,
                    sign,
                )
            }),
            _ => None,
        }
        .map(|bits| Value::Int(bits, sign));
        // A branch the condition does not select is typed and not run, so an
        // unknown bit that only its evaluation would produce is not seen.
        Evaluated::new(result, value).computed(
            condition.operand_two_state() && left.operand_two_state() && right.operand_two_state(),
        )
    }

    /// A branch of `?:`: run when `run` is set, and only typed otherwise, so a
    /// branch the condition does not select is never evaluated.
    fn branch(&mut self, node: &SyntaxElement, ctx: Context, want: bool, run: bool) -> Evaluated {
        self.eval_element(node, ctx, want && run)
    }

    /// The first branch, which reads the variables `names` of the condition.
    fn first_branch(
        &mut self,
        names: &LocalNames,
        node: &SyntaxElement,
        ctx: Context,
        want: bool,
        run: bool,
    ) -> Evaluated {
        self.with_local_names(names, |inner| inner.branch(node, ctx, want, run))
    }

    /// The arms of a conditional over unpacked values under an ambiguous
    /// condition (IEEE 1800-2017 §11.4.11): both are read, as the arms of a
    /// real or a string conditional are, and compared for logical equality
    /// (§11.4.5). Arms that agree give their common value; arms that differ
    /// give what [`differing_arms`] combines them to. A condition that is no
    /// constant, or an arm that is one, gives no value.
    fn ambiguous_branches(
        &mut self,
        node: &SyntaxNode,
        condition: &Option<Value>,
        (if_true, names): (&SyntaxElement, &LocalNames),
        if_false: &SyntaxElement,
        ty: &DataType,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        let left = self.with_local_names(names, |inner| {
            inner.result_operand(if_true, SELF, true, array)
        });
        if left.ty == DataType::Error {
            return Self::poison();
        }
        let right = self.result_operand(if_false, SELF, true, array);
        if right.ty == DataType::Error {
            return Self::poison();
        }
        let (Some(left), Some(right)) = (left.value, right.value) else {
            return Evaluated::new(ty.clone(), None);
        };
        if arms_agree(&left, &right) {
            return Evaluated::new(ty.clone(), Some(left));
        }
        if condition.is_none() {
            return Evaluated::new(ty.clone(), None);
        }
        match differing_arms(ty, left, right) {
            Ok(combined) => Evaluated::new(ty.clone(), Some(combined)),
            Err(message) => self.error(node.text_range(), message),
        }
    }

    // ---- concatenation and replication (§5.1.9, §5.1.10; §11.4.12) ----

    /// An unpacked array target changes how the braces are read (§10.10).
    /// A select after the braces leaves them self-determined.
    pub(super) fn braces(
        &mut self,
        node: &SyntaxNode,
        ctx: Context,
        want: bool,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        let target = array.filter(|_| Self::array_braces(node));
        if let Some(ArrayTarget::Known { ty, origin }) = target {
            return self.unpacked_concatenation(node, ty, origin, want);
        }
        if node.kind() == SyntaxKind::REPLICATION {
            return self.replication(node, ctx, want);
        }
        let operands = operands_of(node);
        if matches!(target, Some(ArrayTarget::Failed)) {
            // A failed formal type cannot require vector sizing or an array
            // length. Check the items independently.
            for item in &operands {
                self.value_of_element(item, SELF, false);
            }
            return Self::poison();
        }
        if operands.is_empty() && matches!(target, Some(ArrayTarget::Pending)) {
            // The deferred assignment check decides these braces.
            return Self::poison();
        }
        self.concat(node, &operands, ctx, want)
    }

    /// `{i, ..., j}`: every operand is self-determined and sized; the width
    /// is their sum and the result unsigned (Table 5-22). An operand of the
    /// string type makes the whole a string (IEEE 1800-2017 §6.16): each
    /// operand is then converted to a string as an assignment converts it,
    /// and the characters are joined in order. A replication with a count of
    /// zero stands among the operands as one that is ignored, of no width
    /// and of no state type, when another operand has a positive size, and
    /// is an error when none does (§11.4.12.1). The one select after it
    /// (IEEE 1800-2017 Annex A.8.1) reads an unsigned vector (§11.4.12)
    /// or one byte of a string (§6.16).
    fn concat(
        &mut self,
        node: &SyntaxNode,
        operands: &[SyntaxElement],
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        if operands.is_empty() {
            return self.error(node.text_range(), EMPTY_BRACES);
        }
        let at = Context {
            zero_replication: true,
            ..SELF
        };
        let mut read = Vec::new();
        let mut width = 0u32;
        let mut ignored = false;
        for (i, operand) in operands.iter().enumerate() {
            let evaluated = self.concat_operand(operand, at, want);
            if evaluated.ty == DataType::Error {
                if self.checking_parameter_reads {
                    for remaining in &operands[i + 1..] {
                        self.concat_operand(remaining, at, false);
                    }
                }
                return Self::poison();
            }
            if evaluated.state == OperandState::Ignored {
                ignored = true;
                continue;
            }
            let part = evaluated.ty.bit_width();
            read.push(evaluated);
            let remaining = &operands[i + 1..];
            if let Some(part) = part {
                width = width.saturating_add(part);
                if width <= MAX_WIDTH {
                    continue;
                }
                // A later string can still make this prefix fit by dropping
                // zero bytes. Check types before retaining any more values.
                let mut string = false;
                for operand in remaining {
                    match self.value_of_element(operand, at, false).ty {
                        DataType::String => {
                            string = true;
                            break;
                        }
                        DataType::Error => return Self::poison(),
                        _ => (),
                    }
                }
                if !string {
                    return self.error(node.text_range(), "the concatenation is too wide");
                }
            }
            let joined = self.joined(node, read, remaining, at, want);
            return self.selected(joined, node, ctx, want);
        }
        if width == 0 && ignored {
            return self.error(node.text_range(), NO_POSITIVE_OPERAND);
        }
        let packed = self.concatenated(read, width);
        self.selected(packed, node, ctx, want)
    }

    fn concat_operand(&mut self, operand: &SyntaxElement, at: Context, want: bool) -> Evaluated {
        if matches!(operand, SyntaxElement::Node(node) if is_unsized_literal(node)) {
            return self.error(
                operand.text_range(),
                "an operand of a concatenation shall be sized",
            );
        }
        let evaluated = self.value_of_element(operand, at, want);
        if evaluated.ty != DataType::String {
            if let Some(message) = evaluated.ty.packed_concat_operand_error() {
                return self.error(operand.text_range(), message);
            }
        }
        evaluated
    }

    /// Integral operands joined into one unsigned vector, the first operand
    /// the most significant.
    fn concatenated(&self, read: Vec<Evaluated>, width: u32) -> Evaluated {
        let mut parts = Vec::with_capacity(read.len());
        let mut element = ElementType::Bit;
        let mut known = true;
        for evaluated in read {
            // The state of the vector is the state each operand gives it,
            // as `concatenated_two_state` reads it; a number literal standing
            // as an operand is four-state whatever its digits.
            if !evaluated.concatenated_two_state() {
                element = ElementType::Logic;
            }
            match bits_of(&evaluated.value) {
                Some(bits) => parts.push(bits),
                None => known = false,
            }
        }
        let value = known.then(|| {
            Value::Int(
                Vec4::concat(&parts.iter().collect::<Vec<_>>()),
                Sign::Unsigned,
            )
        });
        Evaluated::new(
            DataType::Vector(VectorType {
                element,
                ..VectorType::of_width(width, Sign::Unsigned)
            }),
            value,
        )
    }

    /// Operands of which one is a string, joined into one string (IEEE
    /// 1800-2017 §6.16): a string as it stands, and an integral value as an
    /// assignment converts it to a string, its bytes without the zero
    /// bytes. The characters are bounded as the bits of a value are.
    fn joined(
        &mut self,
        node: &SyntaxNode,
        prefix: Vec<Evaluated>,
        remaining: &[SyntaxElement],
        at: Context,
        want: bool,
    ) -> Evaluated {
        let mut bytes = Vec::new();
        let mut known = true;
        let checking_reads = self.checking_parameter_reads;
        let mut failed = false;
        let rest = remaining
            .iter()
            .map(|operand| self.concat_operand(operand, at, want));
        for evaluated in prefix.into_iter().chain(rest) {
            if evaluated.ty == DataType::Error {
                if !checking_reads {
                    return Self::poison();
                }
                failed = true;
            }
            if failed || evaluated.state == OperandState::Ignored {
                continue;
            }
            let Some(value) = evaluated.value else {
                known = false;
                continue;
            };
            let Value::Str(part) = value.convert_to(&DataType::String) else {
                unreachable!("an integral value converts to a string")
            };
            let bits = (bytes.len() as u128 + part.len() as u128) * 8;
            if let Err(message) = checked_total(bits, "the concatenation") {
                return self.error(node.text_range(), message);
            }
            bytes.extend_from_slice(&part);
        }
        if failed {
            return Self::poison();
        }
        Evaluated::new(DataType::String, known.then_some(Value::Str(bytes)))
    }

    /// Repeat a string by an integral count, which need only have a value
    /// when evaluating the replication.
    fn repeated(
        &mut self,
        inner: Evaluated,
        count: &SyntaxElement,
        node: &SyntaxNode,
        want: bool,
    ) -> Evaluated {
        let errors = self.diags.error_count();
        let evaluated = self.value_of_element(count, SELF, want);
        if evaluated.ty == DataType::Error || self.diags.error_count() != errors {
            return Self::poison();
        }
        if !evaluated.ty.is_integral() {
            return self.error(
                count.text_range(),
                format!("`{}` is not an integer", evaluated.ty),
            );
        }
        let Some(Value::Int(bits, sign)) = evaluated.value else {
            return if want {
                self.error(
                    count.text_range(),
                    "a replication count in a constant expression shall have a value",
                )
            } else {
                Evaluated::new(DataType::String, None)
            };
        };
        if !bits.is_two_state() {
            return self.error(
                count.text_range(),
                "a replication count shall not contain x or z",
            );
        }
        if sign.is_signed() && bits.width() > 0 && bits.bit(bits.width() - 1) == Bit::One {
            return self.error(
                count.text_range(),
                "a replication count shall not be negative",
            );
        }
        let Some(Value::Str(bytes)) = inner.value else {
            return Evaluated::new(DataType::String, None);
        };
        if bytes.is_empty() {
            return Evaluated::new(DataType::String, Some(Value::Str(bytes)));
        }
        // Ignore leading zero limbs, but never narrow a significant bit.
        let count = bits
            .one_plane()
            .iter()
            .rev()
            .try_fold(0u128, |n, &word| {
                n.checked_mul(1u128 << 64)?.checked_add(u128::from(word))
            })
            .unwrap_or(u128::MAX);
        let Some(width) = count.checked_mul(bytes.len() as u128 * 8) else {
            return self.error(
                node.text_range(),
                format!("the replication would be wider than the limit of {MAX_WIDTH} bits"),
            );
        };
        if let Err(message) = checked_total(width, "the replication") {
            return self.error(node.text_range(), message);
        }
        Evaluated::new(
            DataType::String,
            Some(Value::Str(bytes.repeat(count as usize))),
        )
    }

    /// Whether a replication of this concatenation permits a runtime
    /// count (§6.16). A list of string literals becomes a string in that
    /// case even though the concatenation alone has a packed type.
    pub(crate) fn allows_runtime_count(&mut self, inner: &SyntaxNode) -> bool {
        let operands = operands_of(inner);
        string_literals(inner, &operands)
            || operands
                .iter()
                .any(|part| self.element_type(part) == DataType::String)
    }

    /// The constant count of a packed replication, as
    /// [`Self::constant_position`] reads it. A string repeats by a rule of
    /// its own (§6.16) and gives `None`.
    pub(crate) fn packed_count(
        &mut self,
        count: &SyntaxNode,
        inner: &SyntaxNode,
    ) -> Result<Option<Index>, String> {
        let operands = operands_of(inner);
        if operands
            .iter()
            .any(|part| self.element_type(part) == DataType::String)
        {
            return Ok(None);
        }
        self.constant_position(count)
    }

    /// `{i {j, ..., k}}`: the count and the operands are self-determined; the
    /// width is the count times the concatenation's (Table 5-22). A list of
    /// the string type gives its characters `i` times over, as one string
    /// (IEEE 1800-2017 §6.16). A select reads the result as it reads a
    /// concatenation.
    fn replication(&mut self, node: &SyntaxNode, ctx: Context, want: bool) -> Evaluated {
        let operands = operands_of(node);
        let [count, inner] = operands.as_slice() else {
            return self.error(
                node.text_range(),
                "the replication has no count or no concatenation",
            );
        };
        let inner = match inner {
            SyntaxElement::Node(inner) if inner.kind() == SyntaxKind::CONCAT => inner.clone(),
            _ => return self.error(inner.text_range(), "the replication has no concatenation"),
        };
        let at = Context {
            zero_replication: true,
            ..SELF
        };
        // With literal operands the count determines the type: a constant
        // count gives a packed vector, a runtime count a string (§6.16).
        let literal_list = operands_of(&inner);
        let literals = string_literals(&inner, &literal_list);
        let unread = self.leaves_unread(count, want);
        let constant_count = if unread {
            if let Err(reported) = self.check_unread_bound(count) {
                return reported;
            }
            // The type is of the same kind at every count.
            Some(Index::Known { number: 1 })
        } else if literals {
            match self.probe_constant(|probe| probe.index_element(count)) {
                Ok(value) => value,
                Err(error) => return error,
            }
        } else {
            None
        };
        let inner = if literals && constant_count.is_none() {
            self.joined(&inner, Vec::new(), &literal_list, at, want)
        } else {
            self.concat(&inner, &literal_list, at, want)
        };
        if inner.ty == DataType::Error {
            return Self::poison();
        }
        if inner.ty == DataType::String {
            let repeated = if unread {
                Evaluated::new(DataType::String, None)
            } else {
                self.repeated(inner, count, node, want)
            };
            return self.selected(repeated, node, ctx, want);
        }
        let count_index =
            constant_count.unwrap_or_else(|| self.in_constant_scope().index_element(count));
        if let Some(message) = replication_count_error(&count_index, ctx.zero_replication) {
            let at = match count_index {
                Index::Known { number: 0 } => node.text_range(),
                _ => count.text_range(),
            };
            return self.error(at, message);
        }
        if let Some(message) = zero_count_select(&count_index, node) {
            return self.unsupported(node.text_range(), message);
        }
        let Index::Known { number: count } = count_index else {
            return Self::poison();
        };
        let DataType::Vector(unit) = inner.ty else {
            return Self::poison();
        };
        let width = unit.width();
        // A count that does not fit a `u32` is far past the widest value, so
        // saturate rather than narrow it: the product is then reported as too
        // wide instead of overflowing or wrapping to a different count.
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let Ok(width) = checked_width(width.saturating_mul(count), "the replication") else {
            return self.error(node.text_range(), "the replication is too wide");
        };
        let value = inner
            .value
            .and_then(|value| integral_bits(&value))
            .map(|bits| Value::Int(bits.replicate(count), Sign::Unsigned));
        let replicated = Evaluated::new(
            DataType::Vector(VectorType {
                element: unit.element,
                ..VectorType::of_width(width, Sign::Unsigned)
            }),
            value,
        );
        // A count of zero gives no bits: the concatenation that reads the
        // replication ignores it (IEEE 1800-2017 §11.4.12.1).
        if count == 0 {
            return replicated.ignored();
        }
        self.selected(replicated, node, ctx, want)
    }

    /// The select after a concatenation or a replication, `{a, b}[i]` and
    /// `{n{a}}[i]` (IEEE 1800-2017 Annex A.8.1, A.8.4): it reads `inner` as
    /// a select reads a constant of a name (§11.5.1), and, of a string, the
    /// byte an index of a string reads (§6.16); the result is read in its
    /// context as a leaf is. Without a select, `inner` as it is.
    fn selected(
        &mut self,
        inner: Evaluated,
        node: &SyntaxNode,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        if node.child_node(SyntaxKind::SELECT).is_none() {
            return inner;
        }
        let mut evaluated = inner;
        for select in node.child_nodes(SyntaxKind::SELECT) {
            if evaluated.ty == DataType::Error {
                return Self::poison();
            }
            evaluated = self.select(&evaluated.ty, evaluated.value, &select, want);
        }
        self.leaf(evaluated.ty, evaluated.value, ctx)
    }

    /// Type-check all three expressions and read the selected corner in the
    /// context of the enclosing operand (IEEE 1800-2017 §11.11).
    pub(super) fn min_typ_max(
        &mut self,
        min_typ_max: &ast::MinTypMax,
        ctx: Context,
        want: bool,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        let node = min_typ_max.syntax();
        let values = operands(node);
        let Some(selected) = self.scope.delay_corner().select(&values) else {
            return self.error(node.text_range(), "`min:typ:max` has no values");
        };
        // The other corners are typed without reading their values.
        let mut valid = true;
        for value in values.iter().filter(|value| *value != selected) {
            let ty = self.result_operand(value, SELF, false, array).ty;
            if ty == DataType::Error || want && !self.check_untaken_expression(value) {
                // Each array concatenation has its own element count. A
                // bad count does not settle the other corners. Preserve
                // the first error for expressions without an array context.
                if array.is_none() {
                    return Self::poison();
                }
                valid = false;
            }
        }
        if !valid {
            self.result_operand(selected, SELF, false, array);
            return Self::poison();
        }
        let at = Context {
            zero_replication: false,
            ..ctx
        };
        self.result_operand(selected, at, want, array)
    }
}

/// The characters a value is compared by beside a string, as `==` and the
/// relational operators read it: a string as it stands and an integral
/// value as an assignment to a string converts it (IEEE 1800-2017 §6.16).
/// `None` for a value that gives no string.
pub(super) fn string_of(value: &Value) -> Option<Vec<u8>> {
    match value.convert_to(&DataType::String) {
        Value::Str(bytes) => Some(bytes),
        _ => None,
    }
}

/// Compare the characters of two operands using a string equality or ordering operator.
pub(super) fn compare_strings(kind: SyntaxKind, first: &[u8], second: &[u8]) -> Bit {
    let order = compare(first, second, false);
    Bit::from_bool(match kind {
        SyntaxKind::LT => order < 0,
        SyntaxKind::LE => order <= 0,
        SyntaxKind::GT => order > 0,
        SyntaxKind::GE => order >= 0,
        SyntaxKind::EQ2 => order == 0,
        SyntaxKind::NE => order != 0,
        _ => unreachable!("a string comparison operator"),
    })
}

/// `==` over two values of one type (IEEE 1800-2017 §11.4.6): each pair of
/// parts compares under `==`, and the results combine as `&&` combines them,
/// so a pair that differs makes the whole `0` and otherwise a pair that is
/// ambiguous makes the whole `x`; an `x` or a `z` bit in either is not equal
/// to itself. A real and a string compare their value and their bytes, the
/// elements of an array and the members of a struct compare in order, two
/// variable-size arrays of different lengths differ, and two associative
/// arrays agree when each key of one names an entry of the other whose
/// element agrees; the value a `default` gave one is no entry and is not
/// compared. Values of different kinds do not compare.
fn logical_equality(left: &Value, right: &Value) -> Bit {
    part_equality(left, right, &|left, right| left.eq(right, Sign::Unsigned))
}

/// `===` over two values of one type (IEEE 1800-2017 §11.4.5): the parts
/// compare as [`logical_equality`] walks them, except that each bit of an
/// integral part, an `x` or a `z` included, matches the same bit alone.
fn case_equality(left: &Value, right: &Value) -> bool {
    part_equality(left, right, &|left, right| {
        left.case_eq(right, Sign::Unsigned)
    }) == Bit::One
}

/// The walk [`logical_equality`] and [`case_equality`] share, with
/// `integral` comparing the bits of two integral parts.
fn part_equality(left: &Value, right: &Value, integral: &dyn Fn(&Vec4, &Vec4) -> Bit) -> Bit {
    fn combined(all: Bit, part: Bit) -> Bit {
        match (all, part) {
            (Bit::Zero, _) | (_, Bit::Zero) => Bit::Zero,
            (Bit::One, Bit::One) => Bit::One,
            _ => Bit::X,
        }
    }
    match (left, right) {
        (Value::Int(left, _), Value::Int(right, _)) => integral(left, right),
        (Value::Real(left), Value::Real(right)) => Bit::from_bool(left == right),
        (Value::Str(left), Value::Str(right)) => Bit::from_bool(left == right),
        (Value::Tagged(a, left), Value::Tagged(b, right)) if a == b => match (left, right) {
            (None, None) => Bit::One,
            (Some(left), Some(right)) => part_equality(left, right, integral),
            _ => Bit::Zero,
        },
        (Value::Array(left), Value::Array(right)) | (Value::Struct(left), Value::Struct(right)) => {
            if left.len() != right.len() {
                return Bit::Zero;
            }
            left.iter()
                .zip(right)
                .map(|(left, right)| part_equality(left, right, integral))
                .fold(Bit::One, combined)
        }
        (Value::Assoc(left, _), Value::Assoc(right, _)) => {
            if left.len() != right.len() {
                return Bit::Zero;
            }
            left.iter()
                .map(|(key, value)| {
                    right
                        .iter()
                        .find(|(seen, _)| Value::key_names(key, seen))
                        .map_or(Bit::Zero, |(_, element)| {
                            part_equality(value, element, integral)
                        })
                })
                .fold(Bit::One, combined)
        }
        _ => Bit::Zero,
    }
}

/// Whether two values of one type are equal under `==` (IEEE 1800-2017
/// §11.4.11): the comparison is `1`, so an ambiguous pair makes them differ.
fn arms_agree(left: &Value, right: &Value) -> bool {
    logical_equality(left, right) == Bit::One
}

/// What two arms of the type `ty` that differ give under an ambiguous
/// condition (IEEE 1800-2017 §11.4.11). Two arrays that are not associative
/// and hold the same number of elements are combined element by element, in
/// order, whatever bounds each was declared with (§6.22.2): an element that
/// agrees with the one at its position is kept, and one that does not takes
/// what Table 7-1 gives the type of the element. The element is what one
/// index of the array reads (§7.4.5), so a row of a matrix is kept or
/// defaulted as a whole, and a vector that differs in one bit loses the bits
/// that agree with it. Every other pair gives what Table 7-1 gives the type
/// itself: the default of each member of a struct, and no element for an
/// associative array and for two variable-size arrays of different lengths.
/// The message of an error is that of a default that is not constructed.
fn differing_arms(ty: &DataType, left: Value, right: Value) -> Result<Value, String> {
    match (ty, left, right) {
        (DataType::Array(array), Value::Array(left), Value::Array(right))
            if left.len() == right.len() =>
        {
            let absent = Value::checked_initial(&array.element_type())?;
            let combined = left.into_iter().zip(right).map(|(left, right)| {
                if arms_agree(&left, &right) {
                    left
                } else {
                    absent.clone()
                }
            });
            Ok(Value::Array(combined.collect()))
        }
        _ => Value::checked_initial(ty),
    }
}

/// String ordering permits a string on both sides, or a string and a string literal.
pub(super) fn can_order_strings(
    lhs: &SyntaxElement,
    first: &DataType,
    rhs: &SyntaxElement,
    second: &DataType,
) -> bool {
    (*first == DataType::String && (*second == DataType::String || is_string_literal(rhs)))
        || (*second == DataType::String && is_string_literal(lhs))
}

/// The expression inside any grouping parentheses around an operand.
pub(super) fn unparenthesized(node: &SyntaxNode) -> Option<ast::Expr> {
    let mut expr = ast::expr_of(node.clone())?;
    while let ast::Expr::Node(ast::ExprKind::Paren(paren)) = expr {
        expr = ast::expr_of(paren.inner()?)?;
    }
    Some(expr)
}

/// A `$` that constitutes a whole range endpoint, through grouping parentheses
/// (IEEE 1800-2017 §11.4.13).
pub(super) fn is_unbounded_endpoint(bound: &SyntaxElement) -> bool {
    match bound {
        SyntaxElement::Token(token) => token.kind() == SyntaxKind::DOLLAR,
        SyntaxElement::Node(node) => matches!(
            unparenthesized(node),
            Some(ast::Expr::Token(token)) if token.kind() == SyntaxKind::DOLLAR
        ),
    }
}

fn string_literals(node: &SyntaxNode, operands: &[SyntaxElement]) -> bool {
    node.language().is_systemverilog()
        && !operands.is_empty()
        && operands.iter().all(is_string_literal)
}

/// A string literal, including one surrounded by grouping parentheses.
fn is_string_literal(operand: &SyntaxElement) -> bool {
    match operand {
        SyntaxElement::Token(token) => token.kind() == SyntaxKind::STRING,
        SyntaxElement::Node(node) => matches!(unparenthesized(node), Some(ast::Expr::Str(_))),
    }
}

/// Unsized integer literals are illegal concatenation operands. Unbased
/// literals have a self-determined width of one bit (IEEE 1800 §11.4.12).
pub(crate) fn is_unsized_literal(node: &SyntaxNode) -> bool {
    let Some(ast::Expr::Node(ast::ExprKind::Number(number))) = unparenthesized(node) else {
        return false;
    };
    number
        .syntax()
        .first_token()
        .is_none_or(|token| token.kind() != SyntaxKind::UNBASED)
        && !number.is_real()
        && !number.is_time_literal()
        && number.size().is_none()
}

/// The operands of a concatenation, of a replication or of `inside`: its
/// nodes and its string literals, which are tokens. The select the grammar
/// lets follow a concatenation or a replication is read apart, and is not
/// an operand (IEEE 1800-2017 Annex A.8.1).
pub(super) fn operands_of(node: &SyntaxNode) -> Vec<SyntaxElement> {
    operands(node)
        .into_iter()
        .filter(|operand| {
            !matches!(operand, SyntaxElement::Node(node) if node.kind() == SyntaxKind::SELECT)
        })
        .collect()
}

/// Whether `!`, `&&`, `||` or the condition of `?:` may read the truth of
/// the type.
fn truthful(ty: &DataType) -> bool {
    numeric(ty) || *ty == DataType::String
}

/// Evaluates a compound loop generate step such as `i += 1` or `i <<= 2`
/// (IEEE 1800-2017 §27.4). [`Evaluator::arithmetic`] sizes arithmetic and
/// bitwise results, and [`Evaluator::sized_by_left`] sizes shifts
/// (Table 11-21). Returns the value before assignment conversion, or
/// `None` after a diagnostic at `range` for invalid operands.
pub(crate) fn compound_step(
    diags: &mut Diagnostics,
    kind: SyntaxKind,
    lhs: &Value,
    rhs: &Value,
    range: TextRange,
) -> Option<Value> {
    let scope = crate::typing::MapScope::new();
    let mut evaluator = Evaluator::new(&scope, diags);
    let scalar = |value: &Value| match value {
        Value::Int(bits, sign) => Some(DataType::vector(bits.width(), *sign)),
        Value::Real(_) => Some(DataType::real()),
        _ => None,
    };
    let (Some(first), Some(second)) = (scalar(lhs), scalar(rhs)) else {
        return evaluator
            .error(
                range,
                format!("{} needs integral or real operands", kind.name()),
            )
            .value;
    };
    let (lhs, rhs) = (
        Operand::Value(&first, Some(lhs), range),
        Operand::Value(&second, Some(rhs), range),
    );
    match class_of(kind) {
        Some(Class::Arithmetic | Class::Bitwise) => {
            evaluator.arithmetic(kind, lhs, rhs, SELF, true)
        }
        Some(Class::Shift) => evaluator.sized_by_left(kind, lhs, rhs, SELF, true),
        _ => unreachable!("assignment operators use arithmetic, bitwise or shift operators"),
    }
    .value
}
