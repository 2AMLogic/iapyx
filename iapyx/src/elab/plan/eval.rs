//! Constant expressions evaluated at elaboration: the value of a parameter,
//! of a range bound and of a generate condition (IEEE 1364-2005 §12.2.2,
//! §12.4; IEEE 1800 §6.20.2, §27.3, §27.4).
//!
//! Context-determined integral operands use the enclosing expression's width
//! and signedness (IEEE 1800 §11.8.2). Self-determined operands, including
//! concatenation elements and shift counts, keep their own type.
//!
//! What a name means is the typing layer's reading of it, in the scope the
//! expression is written in ([`Constants::name`]): a parameter, a loop
//! index or a type parameter gives its value, and a variable, a function or
//! a name the scope does not know is rejected where it stands. The scope
//! runs a call of a constant function with the arguments read here and the
//! names of the body read where the function was declared (IEEE 1364-2005
//! §10.3.5). A hierarchical name is an error where it stands: no constant
//! expression reads one (IEEE 1800-2017 §6.20.2, §11.2.1). Anything else the
//! tree may hold, a construct of a later stage, is reported where it stands
//! as not elaborated yet, and each gives [`Value::Error`].
//!
//! An operand of a concatenation or of a replication is read with the state
//! type of its expression, so that a select after the concatenation reads
//! `0` outside the vector when every operand is two-state, where a
//! four-state vector reads `x` (IEEE 1800-2017 §11.5.1, §6.11.2). An
//! operator over two-state operands is two-state, and so is a number
//! literal inside it when its value holds no unknown bit, but not as an
//! operand of a concatenation (§5.7). An unknown bit produced by an
//! evaluation makes the expression four-state; a conditional evaluates the
//! branch its condition selects when the condition is known, so the other
//! branch produces none (§11.4.11). The state of the type of an expression,
//! as the typing layer reads it, is read for the type a parameter with no
//! written type takes from its value (§6.20.2).
//!
//! A constant system function is read with the definition the typing layer
//! gives it (`crate::typing::system`): the mathematical functions, the
//! array query functions, the conversions between an integer and a real,
//! `$bits` and `$clog2`, and the bit-vector queries. An integral value
//! becomes a real by its bits, an `x` or a `z` bit reading 0, as the
//! references read it.
//!
//! The index of a string, `S[i]`, is read as the typing layer reads it, the
//! `int` argument of `getc` (IEEE 1800-2017 §6.16, Table 6-9; §6.16.3):
//! `crate::typing::getc_index` gives both layers one value.

use iapyx_syntax::ast::{Arg, AstNode, BinaryExpr, ConditionalExpr, Expr, UnaryExpr};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{
    Language, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, TextRange, TextSize,
};
use iapyx_value::{width, width::expression_sign, Bit, Sign, Vec4};

use super::param;
use super::value::Value;
use crate::typing::data_type::{ArrayDimension, DataType, Range};
use crate::typing::literal::digits;
use crate::typing::string_byte;
use crate::typing::system::{
    array_query as query_dimensions, bitstoreal, clog2_of, control_bit, count_matching_bits,
    is_array_query, math_arguments, math_value, rtoi, rtoi_integral, string_operand, ArrayQuery,
    BitQuery, Dimension, COUNTBITS_ARGUMENTS,
};
use crate::typing::{getc_index, Evaluator, GETC_INDEX_WIDTH};

/// The constant a name denotes in a scope, with what a select of it reads
/// of its declared type.
#[derive(Clone, Debug)]
pub struct Constant {
    pub value: Value,
    /// The declared packed bounds `[msb:lsb]`, when the type declares them.
    pub range: Option<(i128, i128)>,
    /// Whether the type is two-state, which an array says of its element:
    /// a select of it reads `0` where a four-state type reads `x` (IEEE
    /// 1800-2017 §11.5.1).
    pub two_state: bool,
    /// The dimensions the array query functions read of its declared type
    /// (IEEE 1800-2017 §20.7).
    pub dimensions: Dimensions,
}

/// The dimensions the array query functions read of a type (IEEE 1800-2017
/// §20.7): the unpacked ones first and the packed ones after, each as
/// declared, `[left:right]`, with the implicit bit range of an integer
/// type that declares none, `[31:0]` for `int`; and how many of them are
/// unpacked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dimensions {
    pub ranges: Vec<(i128, i128)>,
    pub unpacked: usize,
}

impl Dimensions {
    /// The dimensions of a data type an elaborated design holds.
    pub(crate) fn of_type(ty: &crate::design::Type) -> Self {
        let mut ranges: Vec<_> = ty
            .unpacked
            .iter()
            .chain(&ty.packed)
            .map(|dim| (i128::from(dim.left), i128::from(dim.right)))
            .collect();
        let unpacked = ty.unpacked.len();
        if ty.packed.is_empty() {
            ranges.extend(implicit_range(ty.element.bits()));
        }
        Self { ranges, unpacked }
    }

    /// The dimensions of a value whose declared type is not read here: an
    /// integral value has the implicit bit range of its width, an array its
    /// bounds and its element's dimensions after them, a data type its own,
    /// and a string the bytes of it as an unsigned constant, with one zero
    /// byte for an empty string (IEEE 1364-2005 §2.6.1).
    pub(crate) fn of_value(value: &Value) -> Self {
        match value {
            Value::Int(bits, _) => Self {
                ranges: implicit_range(Some(bits.width())),
                unpacked: 0,
            },
            Value::Str(bytes) => Self {
                ranges: implicit_range(Some(8 * bytes.len().max(1) as u32)),
                unpacked: 0,
            },
            Value::Array {
                left,
                right,
                elements,
            } => {
                let mut dimensions = Self {
                    ranges: vec![(*left, *right)],
                    unpacked: 1,
                };
                if let [first, ..] = elements.as_slice() {
                    let element = Self::of_value(first);
                    dimensions.ranges.extend(element.ranges);
                    dimensions.unpacked += element.unpacked;
                }
                dimensions
            }
            Value::Type(ty) => Self::of_type(ty),
            Value::Real(_) | Value::Error => Self::default(),
        }
    }
}

/// The bit range a value of `bits` bits takes when its type declares none:
/// `[bits-1:0]` for more than one bit, and none for a scalar.
pub(super) fn implicit_range(bits: Option<u32>) -> Vec<(i128, i128)> {
    bits.filter(|bits| *bits > 1)
        .map(|bits| (i128::from(bits) - 1, 0))
        .into_iter()
        .collect()
}

impl Constant {
    /// A constant of the type the typing layer gives it: a select reads the
    /// packed range the type declares and whether its element is two-state
    /// (IEEE 1800-2017 §11.5.1), and the array query functions its
    /// dimensions (§20.7).
    pub(super) fn of_type(ty: &DataType, value: Value) -> Self {
        Self {
            dimensions: dimensions_of(ty, &value),
            value,
            range: packed_range(ty),
            two_state: two_state(ty),
        }
    }
}

/// The packed range a type declares, `[msb:lsb]`, when it declares one: a
/// vector of a single dimension. An integer type keyword and a scalar
/// declare none.
fn packed_range(ty: &DataType) -> Option<(i128, i128)> {
    match ty {
        DataType::Vector(vector) => match vector.dims.as_slice() {
            [range] => Some((range.left, range.right)),
            _ => None,
        },
        _ => None,
    }
}

/// Whether the element of a type is two-state, through the unpacked
/// dimensions of an array: a select of it reads `0` where a four-state type
/// reads `x` (IEEE 1800-2017 §11.5.1).
fn two_state(ty: &DataType) -> bool {
    match ty {
        DataType::Array(array) => two_state(&array.element_type()),
        ty => ty.is_integral() && ty.is_two_state(),
    }
}

/// The dimensions the array query functions read of a constant's type (IEEE
/// 1800-2017 §20.7): the unpacked ones first and the packed ones after, as
/// declared, with the implicit bit range of a vector that declares none; a
/// type parameter's type and a string are read by the value.
fn dimensions_of(ty: &DataType, value: &Value) -> Dimensions {
    if let Value::Type(ty) = value {
        return Dimensions::of_type(ty);
    }
    match ty {
        DataType::Array(array) => {
            let [ArrayDimension::Fixed(range)] = array.dims.as_slice() else {
                return Dimensions::default();
            };
            let mut dimensions = Dimensions {
                ranges: vec![(range.left, range.right)],
                unpacked: 1,
            };
            let first = match value {
                Value::Array { elements, .. } => elements.first(),
                _ => None,
            };
            let inner = dimensions_of(&array.element, first.unwrap_or(value));
            dimensions.ranges.extend(inner.ranges);
            dimensions.unpacked += inner.unpacked;
            dimensions
        }
        DataType::Vector(vector) => Dimensions {
            ranges: match vector.dims.as_slice() {
                [range] => vec![(range.left, range.right)],
                _ => implicit_range(Some(vector.width())),
            },
            unpacked: 0,
        },
        _ => Dimensions::of_value(value),
    }
}

/// A call of a constant function, as the scope that runs it answers: the
/// value, and whether the function's return type is two-state when the call
/// read it. A call that reported something, or whose type the scope does not
/// read, gives `None`, and the call counts as four-state where it stands as
/// an operand.
#[derive(Clone, Debug, PartialEq)]
pub struct Called {
    pub value: Value,
    pub two_state: Option<bool>,
    /// The fixed dimensions of the declared return type, which the array
    /// query functions read (IEEE 1800-2017 §20.7); `None` when the call
    /// did not read the type or a dimension has no fixed bounds.
    pub dimensions: Option<Dimensions>,
}

/// What an expression may ask of the scope it is written in.
pub trait Constants {
    /// The constant a name denotes, read by the typing layer's evaluator in
    /// the scope the expression stands in: `path` is the name's path
    /// expression, and the read stops before `before`, a select of the path
    /// or the name a method call writes after its receiver. A name that
    /// names no value gives `None`; the scope reports it, unless the
    /// declaration it names carries its own diagnostic.
    fn name(&mut self, path: &SyntaxNode, before: Option<&SyntaxNode>) -> Option<Constant>;

    /// The value a parameter or a loop index of this scope denotes, when the
    /// name is one. Reports nothing, so a name that is not one may still be
    /// read another way: as the data type a type parameter names (IEEE 1800
    /// §6.20.3), or as the size of a size cast (§6.24.1).
    fn lookup(&mut self, name: &str) -> Option<Value> {
        let _ = name;
        None
    }

    /// Whether a bare name can be a value expression. A named type parameter
    /// is handled first. A width's constancy is checked at the use site.
    fn has_value_name(&self, name: &str) -> bool;

    /// The width of the type of the operand of `$bits`, read without its
    /// value, when the operand names a specparam, a net or a variable (IEEE
    /// 1800 §20.6.2). `None` for any other operand.
    fn operand_bits(
        &mut self,
        _node: &SyntaxNode,
    ) -> Option<Result<u32, iapyx_syntax::Diagnostic>> {
        None
    }

    /// A call of the function `name` in a constant expression, run on
    /// arguments read in this scope (IEEE 1364-2005 §10.3.5; IEEE 1800
    /// §13.4). `node` is the call. A scope that runs no constant functions
    /// reports the call and gives an error value of no read type.
    fn constant_function(
        &mut self,
        node: &SyntaxNode,
        _call: &iapyx_syntax::ast::Call,
        name: &str,
    ) -> Called {
        self.unsupported(
            node,
            &format!("a call to the function `{name}` in a constant expression"),
        );
        Called {
            value: Value::Error,
            two_state: None,
            dimensions: None,
        }
    }

    /// Checks the call in an untaken arm. The value supplies only the
    /// shape of the return type (width, sign and kind).
    fn constant_function_type(
        &mut self,
        node: &SyntaxNode,
        _call: &iapyx_syntax::ast::Call,
        name: &str,
    ) -> Called {
        self.unsupported(node, &format!("the return type of the function `{name}`"));
        Called {
            value: Value::Error,
            two_state: None,
            dimensions: None,
        }
    }

    /// Reports an error at `node`.
    fn report(&mut self, node: &SyntaxNode, message: String) {
        self.report_range(node.text_range(), message);
    }

    fn report_range(&mut self, range: TextRange, message: String);

    /// Reports an escape sequence a string literal writes that neither
    /// standard defines (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9.2):
    /// `literal` is the expression that holds it and `backslash` the range
    /// of its `\`.
    fn undefined_escape(&mut self, literal: &SyntaxNode, _backslash: TextRange, message: String) {
        self.report(literal, message);
    }

    fn unsupported_type(&mut self, node: &SyntaxNode, what: &str) {
        self.unsupported(node, what);
    }

    fn unsupported(&mut self, node: &SyntaxNode, what: &str) {
        self.report(
            node,
            format!("not supported yet in a constant expression: {what}"),
        );
    }
}

/// Value operands inherit the demand of their enclosing expression. A width,
/// range or replication count still needs a value to determine the type.
struct Preparation<'a, C> {
    scope: &'a mut C,
    want_value: bool,
}

impl<'a, C: Constants> Preparation<'a, C> {
    fn value(scope: &'a mut C) -> Self {
        Self {
            scope,
            want_value: true,
        }
    }

    fn arm(&mut self, selected: bool) -> Preparation<'_, C> {
        Preparation {
            scope: self.scope,
            want_value: self.want_value && selected,
        }
    }

    /// The value of `node` read on its own, in a context of `width` bits
    /// where it is given one: an unbased literal takes that width (IEEE
    /// 1800-2017 §5.7.1).
    fn operand_in(&mut self, node: &SyntaxNode, width: Option<u32>) -> Value {
        prepare(self, node).0.evaluate(width)
    }

    fn operand(&mut self, node: &SyntaxNode) -> Value {
        self.operand_in(node, None)
    }
}

/// Evaluates `node` as a constant expression.
pub fn eval(cx: &mut impl Constants, node: &SyntaxNode) -> Value {
    eval_with_width(cx, node, None)
}

/// A condition may have unknown bits. An invalid operand is an error at
/// the condition, so it cannot be mistaken for an X/Z result.
pub(super) fn eval_condition(
    cx: &mut impl Constants,
    node: &SyntaxNode,
) -> Result<Option<bool>, TextRange> {
    eval_condition_typed(&mut Preparation::value(cx), node).map(|(truth, _)| truth)
}

/// [`eval_condition`], with the state of the condition's expression.
fn eval_condition_typed(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
) -> Result<(Option<bool>, State), TextRange> {
    let (value, state) = eval_typed(prepare(cx, node));
    match value {
        Value::Type(_) => cx.scope.report(
            node,
            "a type parameter cannot be used as a condition".to_owned(),
        ),
        Value::Array { .. } => cx.scope.report(
            node,
            "an unpacked array cannot be used as a condition".to_owned(),
        ),
        Value::Error => {}
        value => return Ok((value.truth(), state)),
    }
    Err(node.text_range())
}

pub(super) fn eval_with_width(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    width: Option<u32>,
) -> Value {
    prepare(&mut Preparation::value(cx), node).0.evaluate(width)
}

/// The value of a constant expression, with the state of its expression
/// once it is evaluated: an unknown bit the evaluation produces, even one a
/// later operator masks, is seen in `known`.
fn eval_typed((prepared, state): (Prepared, State)) -> (Value, State) {
    let mut known = state.known;
    let value = prepared.evaluate_with_state(None, &mut known);
    (value, State { known, ..state })
}

/// The value of a constant expression read on its own, with the state of
/// its expression: what a parameter with no written type reads of its
/// value (IEEE 1364-2005 §3.11; IEEE 1800-2017 §6.20.2).
pub(super) fn eval_with_state(cx: &mut impl Constants, node: &SyntaxNode) -> (Value, State) {
    eval_typed(prepare(&mut Preparation::value(cx), node))
}

/// Whether an integral value holds no `x` or `z`.
fn known(value: &Value) -> bool {
    matches!(value, Value::Int(bits, _) if bits.is_two_state())
}

/// The node an expression stands for: through the `EXPR` a parser may wrap
/// it in and through its parentheses.
pub(super) fn unwrapped(node: &SyntaxNode) -> SyntaxNode {
    let mut node = node.clone();
    while matches!(node.kind(), EXPR | PAREN_EXPR) {
        let Some(inner) = node.children().find(|child| child.kind() != ATTRIBUTE) else {
            break;
        };
        node = inner;
    }
    node
}

/// What is read of the state type of an expression, as the typing layer
/// reads it (IEEE 1800-2017 §6.11.2, §11.3.4, §5.7). An expression is
/// two-state where it stands as an operand of an operator or of a
/// concatenation when `operand` and `known` both hold, and the type of it
/// is two-state when `of_type` and `known` both hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct State {
    /// A two-state type gives the expression's type: a name, a cast to a
    /// data type or a call has the type it declares, an operator over
    /// operands of two-state types has a two-state type, and a number
    /// literal is of a four-state type whatever its digits (§5.7).
    of_type: bool,
    /// The expression gives a two-state type to the operator or to the
    /// concatenation it stands in: as `of_type`, and a number literal
    /// inside an operator also when its value holds no unknown bit, where
    /// one standing as an operand of a concatenation is four-state.
    operand: bool,
    /// Evaluation has produced no unknown bit in the expression, even one
    /// a later operator masks. The branch of a conditional that a known
    /// condition leaves is not evaluated (§11.4.11) and produces none.
    known: bool,
}

impl State {
    /// Nothing two-state is read of the expression: an error, a construct
    /// elaboration does not read, a real or a string.
    const FOUR_STATE: Self = Self {
        of_type: false,
        operand: false,
        known: false,
    };

    /// A two-state type of a known value.
    const TWO_STATE: Self = Self {
        of_type: true,
        operand: true,
        known: true,
    };

    /// The state of a name, of a select of one, of a cast to a data type
    /// or of a call: the state of its type, with the unknown bits of its
    /// value seen.
    fn of_type(two_state: bool, value: &Value) -> Self {
        Self {
            of_type: two_state,
            operand: two_state,
            known: known(value),
        }
    }

    /// The state of a number literal, whose type is four-state whatever its
    /// digits (§5.7): inside an operator it is two-state when its value
    /// holds no unknown bit, and as an operand of a concatenation never.
    fn literal(known: bool, concat_operand: bool) -> Self {
        Self {
            of_type: false,
            operand: !concat_operand && known,
            known,
        }
    }

    /// The state of an expression whose type has a two-state element when
    /// each operand is two-state as an operand, whether or not a number
    /// literal is among the operands' own operands: a flag, a comparison, a
    /// logical operator or a reduction, a conditional or a concatenation.
    fn of_operands(self) -> Self {
        Self {
            of_type: self.operand,
            ..self
        }
    }

    /// The state of an expression over two operands, each of its three
    /// readings held by both operands.
    fn both(self, other: Self) -> Self {
        Self {
            of_type: self.of_type && other.of_type,
            operand: self.operand && other.operand,
            known: self.known && other.known,
        }
    }

    /// Whether the expression is two-state where it stands as an operand.
    fn two_state(self) -> bool {
        self.operand && self.known
    }

    /// Whether a two-state type gives the expression's type.
    pub(super) fn of_two_state_type(self) -> bool {
        self.of_type
    }
}

/// The operands of an integral expression are prepared once so the result type
/// can flow back down through them before any width-dependent operation runs.
enum Prepared {
    Value(Value),
    StringLiteral(Vec<u8>),
    Integral(Integral),
}

struct Integral {
    width: u32,
    sign: Sign,
    kind: IntegralKind,
}

enum IntegralKind {
    Bits(Vec4),
    Fill(Bit),
    Unary(SyntaxKind, Box<Integral>),
    Binary(SyntaxKind, Box<(Integral, Integral)>),
    ShiftOrPower(SyntaxKind, Box<Integral>, Box<Integral>),
    Select(Bit, Box<(Integral, Integral)>),
}

impl Prepared {
    /// Convert a literal to the value it has in a string context.
    fn literal_as_string(self) -> Self {
        match self {
            Self::StringLiteral(bytes) => Self::Value(Value::string_from_bytes(bytes)),
            other => other,
        }
    }

    fn evaluate(self, width: Option<u32>) -> Value {
        self.evaluate_with_state(width, &mut false)
    }

    fn evaluate_with_state(self, width: Option<u32>, two_state: &mut bool) -> Value {
        match self.into_integral() {
            Ok(value) => {
                let width = value.width.max(width.unwrap_or(0));
                let sign = value.sign;
                Value::Int(value.bits(width, sign, two_state), sign)
            }
            Err(value) => {
                *two_state = false;
                value
            }
        }
    }

    fn into_integral(self) -> Result<Integral, Value> {
        let (bits, sign) = match self {
            Self::Integral(integral) => return Ok(integral),
            Self::StringLiteral(bytes) => (packed_string(&bytes), Sign::Unsigned),
            Self::Value(Value::Int(bits, sign)) => (bits, sign),
            Self::Value(other) => return Err(other),
        };
        Ok(Integral {
            width: bits.width(),
            sign,
            kind: IntegralKind::Bits(bits),
        })
    }
}

impl Integral {
    /// Track unknowns at the width each subexpression is evaluated at,
    /// including those masked before the final result.
    fn bits(self, width: u32, sign: Sign, two_state: &mut bool) -> Vec4 {
        let bits = match self.kind {
            IntegralKind::Bits(bits) => bits.resized(width, sign),
            IntegralKind::Fill(fill) => Vec4::filled(width, fill),
            IntegralKind::Unary(op, operand) => {
                let bits = operand.bits(width, sign, two_state);
                match op {
                    PLUS => bits,
                    DASH => bits.neg(width, sign),
                    TILDE => bits.not(width, sign),
                    _ => unreachable!("context-determined unary operator"),
                }
            }
            IntegralKind::Binary(op, operands) => {
                let (lhs, rhs) = *operands;
                integral_binary(
                    op,
                    &lhs.bits(width, sign, two_state),
                    &rhs.bits(width, sign, two_state),
                    width,
                    sign,
                    sign,
                )
                .expect("context-determined integral binary operator")
                .0
            }
            IntegralKind::ShiftOrPower(op, lhs, rhs) => {
                let rhs_sign = rhs.sign;
                let rhs_width = rhs.width;
                integral_binary(
                    op,
                    &lhs.bits(width, sign, two_state),
                    &rhs.bits(rhs_width, rhs_sign, two_state),
                    width,
                    sign,
                    rhs_sign,
                )
                .expect("shift or power")
                .0
            }
            IntegralKind::Select(condition, arms) => {
                let (then, otherwise) = *arms;
                match condition {
                    Bit::One | Bit::Zero => {
                        // Only the arm the condition selects is evaluated
                        // (IEEE 1800-2017 §11.4.11), so an unknown bit that
                        // only the other would produce is not seen.
                        if condition == Bit::One {
                            then.bits(width, sign, two_state)
                        } else {
                            otherwise.bits(width, sign, two_state)
                        }
                    }
                    _ => Vec4::select(
                        &Vec4::from_bits(&[condition]),
                        &then.bits(width, sign, two_state),
                        &otherwise.bits(width, sign, two_state),
                        width,
                        sign,
                    ),
                }
            }
        };
        *two_state = *two_state && bits.is_two_state();
        bits
    }
}

/// Prepares the operands of `node`, with the state of its expression.
fn prepare(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Prepared, State) {
    prepare_expr(cx, node, false)
}

/// Parentheses and min:typ:max preserve the context of the selected
/// expression. Operators prepare their own operands in expression context.
/// `concat_operand` reads a number literal as an operand of a
/// concatenation, of a four-state type (§5.7, §11.4.12).
fn prepare_expr(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    concat_operand: bool,
) -> (Prepared, State) {
    let (value, state) = match node.kind() {
        EXPR => match node
            .children_with_tokens()
            .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
        {
            Some(SyntaxElement::Node(inner)) => return prepare_expr(cx, &inner, concat_operand),
            Some(SyntaxElement::Token(token)) if token.kind() == STRING => {
                return (
                    Prepared::StringLiteral(read_string(cx.scope, node, &token)),
                    State::FOUR_STATE,
                );
            }
            Some(_) => (
                unsupported(cx.scope, node, "a lone token in a constant expression"),
                State::FOUR_STATE,
            ),
            None => (Value::Error, State::FOUR_STATE),
        },
        PAREN_EXPR | MIN_TYP_MAX => {
            match node.children().nth(usize::from(node.kind() == MIN_TYP_MAX)) {
                Some(inner) => return prepare_expr(cx, &inner, concat_operand),
                None => (Value::Error, State::FOUR_STATE),
            }
        }
        NUMBER
            if node
                .first_token()
                .is_some_and(|token| token.kind() == UNBASED) =>
        {
            let fill = match node.text().trim_end() {
                "'0" => Bit::Zero,
                "'1" => Bit::One,
                "'x" | "'X" => Bit::X,
                _ => Bit::Z,
            };
            return (
                Prepared::Integral(Integral {
                    width: 1,
                    sign: Sign::Unsigned,
                    kind: IntegralKind::Fill(fill),
                }),
                State::literal(matches!(fill, Bit::Zero | Bit::One), concat_operand),
            );
        }
        NUMBER => {
            let value = literal(cx.scope, node);
            let known = known(&value);
            (value, State::literal(known, concat_operand))
        }
        UNARY_EXPR => return unary(cx, node),
        BINARY_EXPR => return binary_expr(cx, node),
        CONDITIONAL_EXPR => return conditional(cx, node),
        _ => eval_leaf(cx, node),
    };
    (Prepared::Value(value), state)
}

fn eval_leaf(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    match node.kind() {
        PATH_EXPR => name(cx, node),
        CONCAT => concat(cx, node),
        REPLICATION => match replication(cx, node) {
            Ok(Some((bits, state))) => (Value::Int(bits, Sign::Unsigned), state),
            Ok(None) => (
                unsupported(
                    cx.scope,
                    node,
                    "a replication with a zero count outside a concatenation with other operands",
                ),
                State::FOUR_STATE,
            ),
            Err(value) => (value, State::FOUR_STATE),
        },
        _ => unread_leaf(cx, node),
    }
}

/// A leaf the evaluator reads by its value: a call and a cast come with the
/// state of the type they give, and a construct of a later stage or an error
/// counts as four-state.
fn unread_leaf(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    match node.kind() {
        CALL => call(cx, node),
        INSIDE_EXPR => unread(cx.scope, node, "an `inside` expression"),
        MATCHES_EXPR => unread(cx.scope, node, "a `matches` expression"),
        ASSIGN_PATTERN => unread(cx.scope, node, "an assignment pattern"),
        STREAM_CONCAT => unread(cx.scope, node, "a streaming concatenation"),
        CAST_EXPR => cast(cx, node),
        TYPE_EXPR => unread(cx.scope, node, "a `type(...)` expression"),
        NEW_EXPR => unread(cx.scope, node, "`new`"),
        TAGGED_EXPR => unread(cx.scope, node, "a tagged union expression"),
        POSTFIX_EXPR => unread(cx.scope, node, "an increment or a decrement"),
        DIST_EXPR | SEQUENCE_EXPR | PROPERTY_EXPR | PROPERTY_IF | PROPERTY_CASE | CYCLE_DELAY
        | FIRST_MATCH_EXPR | COND_PREDICATE => {
            unread(cx.scope, node, "an assertion or a constraint expression")
        }
        MACRO_ITEM => unread(cx.scope, node, "a text macro"),
        ERROR => (Value::Error, State::FOUR_STATE),
        _ => unread(cx.scope, node, "this expression"),
    }
}

/// A construct elaboration reports where it stands, of no state read.
fn unread(cx: &mut impl Constants, node: &SyntaxNode, what: &str) -> (Value, State) {
    (unsupported(cx, node, what), State::FOUR_STATE)
}

fn unsupported(cx: &mut impl Constants, node: &SyntaxNode, what: &str) -> Value {
    cx.unsupported(node, what);
    Value::Error
}

fn bit(bit: Bit) -> Value {
    Value::Int(Vec4::from_bits(&[bit]), Sign::Unsigned)
}

fn sign_of(signed: bool) -> Sign {
    if signed {
        Sign::Signed
    } else {
        Sign::Unsigned
    }
}

/// A number literal (IEEE 1364-2005 §2.5, §4.8; IEEE 1800 §5.7).
fn literal(cx: &mut impl Constants, node: &SyntaxNode) -> Value {
    let number = iapyx_syntax::ast::Number::from_syntax(node.clone());
    if number.is_time_literal() {
        return unsupported(cx, node, "a time literal");
    }
    if number.is_real() {
        let text: String = node.text().chars().filter(|&c| c != '_').collect();
        return text
            .parse::<f64>()
            .map_or_else(|_| unsupported(cx, node, "this real literal"), Value::Real);
    }
    if let Some(base) = number.base() {
        return based(cx, node, &number, base);
    }
    let text: String = node
        .first_token()
        .map(|token| token.text().to_owned())
        .unwrap_or_default()
        .chars()
        .filter(|c| *c != '_')
        .collect();
    match digits::decimal(&text, 4096) {
        Ok(bits) if bits.len() < 4096 => {
            let width = (bits.len() as u32 + 1).max(32);
            Value::Int(
                Vec4::from_bits(&bits).resized(width, Sign::Unsigned),
                Sign::Signed,
            )
        }
        _ => unsupported(
            cx,
            node,
            "an integer literal wider than 4096 bits or with an invalid digit",
        ),
    }
}

/// A based number, sized or not (IEEE 1364-2005 §2.5.1).
fn based(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    number: &iapyx_syntax::ast::Number,
    base: &str,
) -> Value {
    let signed = base.contains(['s', 'S']);
    let radix: u32 = match base.chars().rev().find(char::is_ascii_alphabetic) {
        Some('d') | Some('D') => 10,
        Some('h') | Some('H') => 16,
        Some('o') | Some('O') => 8,
        _ => 2,
    };
    let text: String = number
        .digits()
        .unwrap_or_default()
        .chars()
        .filter(|c| *c != '_' && !c.is_whitespace())
        .collect();
    let declared: Option<u32> = number.size().and_then(|size| {
        size.chars()
            .filter(|c| *c != '_')
            .collect::<String>()
            .parse()
            .ok()
    });
    if matches!(declared, Some(0)) {
        return unsupported(cx, node, "a based number of zero bits");
    }
    if matches!(declared, Some(size) if size > 4096) {
        return unsupported(cx, node, "a based number wider than 4096 bits");
    }
    let mut invalid = false;
    let bits = digits::based(&text, radix, declared.unwrap_or(4096), |_| invalid = true);
    if invalid {
        return unsupported(
            cx,
            node,
            if radix == 10 {
                "this based decimal literal"
            } else {
                "this based number"
            },
        );
    }
    if bits.is_empty() {
        return unsupported(cx, node, "a based number without digits");
    }
    if radix == 10 && declared.is_none() && bits.len() > 4096 {
        return unsupported(cx, node, "a based decimal literal wider than 4096 bits");
    }
    let width = declared.unwrap_or_else(|| (bits.len() as u32).max(32));
    Value::Int(digits::fit(&bits, width), sign_of(signed))
}

/// The rule a hierarchical name breaks in a constant expression (IEEE
/// 1800-2017 §6.20.2, §11.2.1).
const HIERARCHICAL_NAME: &str =
    "is a hierarchical name: a constant expression reads none (IEEE 1800-2017 §6.20.2, §11.2.1)";

/// A path with more than one name. No
/// constant expression reads a hierarchical name: a value parameter takes
/// none (IEEE 1800-2017 §6.20.2), the operands of a constant expression are
/// the ones §11.2.1 lists, and elaboration computes parameter values before
/// it resolves hierarchical names (§23.10.4). So a hierarchical name is an
/// error at the name. The first name of the path tells it from a member
/// select (§23.7): a first name that is a value of the scope makes the path
/// a member select of that value or a method call on it.
fn joined_name(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    names: &[SyntaxNode],
    call: Option<&iapyx_syntax::ast::Call>,
) -> (Value, State) {
    let receiver = names
        .first()
        .and_then(SyntaxNode::first_token_text)
        .filter(|name| cx.has_value_name(&super::simple_name(name)));
    if let (Some(_), [_, method]) = (receiver, names) {
        // Only a simple receiver and a dot introduce this method. Selects
        // and scope qualification have their own semantics.
        if node.language().is_systemverilog()
            && method
                .first_token_text()
                .map(crate::typing::scope::identifier_key)
                == Some("len")
            && node
                .children_with_tokens()
                .filter(|e| !e.is_trivia())
                .map(|e| e.kind())
                .eq([PATH_NAME, DOT, PATH_NAME])
        {
            return string_length(cx, node, method, call);
        }
    }

    let text: String = node.text().split_whitespace().collect();
    let value = if receiver.is_some() {
        let member = if call.is_some() {
            "a method call"
        } else {
            "a member select of a constant"
        };
        unsupported(cx, node, &format!("{member} (`{text}`)"))
    } else if node.children_with_tokens().any(|child| child.kind() == DOT) {
        invalid(cx, node, &format!("`{text}` {HIERARCHICAL_NAME}"))
    } else {
        unsupported(
            cx,
            node,
            &format!("a name qualified with a scope (`{text}`)"),
        )
    };
    (value, State::FOUR_STATE)
}

/// The number of bytes in a string as a signed, two-state `int` (IEEE
/// 1800-2017 §6.16.1). Annex A.8.2 permits the empty list to be omitted.
fn string_length(
    cx: &mut impl Constants,
    path: &SyntaxNode,
    method: &SyntaxNode,
    call: Option<&iapyx_syntax::ast::Call>,
) -> (Value, State) {
    if let Some(call) = call {
        if let Some(clause) = call.syntax().child_node(WITH_CLAUSE) {
            return (
                invalid(cx, &clause, "`len` does not accept a `with` clause"),
                State::FOUR_STATE,
            );
        }
        if let Err(error) = arguments_of(cx, call, "len", 0) {
            return (error, State::FOUR_STATE);
        }
    }
    match cx.name(path, Some(method)).map(|constant| constant.value) {
        Some(Value::Str(bytes)) => (Value::int32(bytes.len() as i128), State::TWO_STATE),
        None => (Value::Error, State::FOUR_STATE),
        Some(_) => (
            invalid(cx, path, "`len` requires a string"),
            State::FOUR_STATE,
        ),
    }
}

/// A name, with the selects after it: a simple identifier with an optional
/// constant part select (IEEE 1364-2005 §5.2), or an element of an unpacked
/// array parameter (IEEE 1800 §6.7). The constant the name denotes is the
/// typing layer's reading of it in the scope the expression stands in
/// ([`Constants::name`]), and a select reads in the declared type of that
/// constant. A system name is the typing layer's to reject; a path of
/// several names elaboration rejects by its own rules ([`joined_name`]).
fn name(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    if node
        .first_token()
        .is_some_and(|token| token.kind() == SYSTEM_IDENT)
    {
        // A system task or a system function no constant expression reads.
        cx.scope.name(node, None);
        return (Value::Error, State::FOUR_STATE);
    }
    let names: Vec<SyntaxNode> = node.child_nodes(PATH_NAME).collect();
    if names.len() != 1 {
        return joined_name(cx.scope, node, &names, None);
    }
    let before = node.child_node(SELECT);
    let Some(Constant {
        value,
        range,
        two_state,
        ..
    }) = cx.scope.name(node, before.as_ref())
    else {
        return (Value::Error, State::FOUR_STATE);
    };
    let selects: Vec<SyntaxNode> = node.child_nodes(SELECT).collect();
    let selected = if let Value::Array { .. } = value {
        element_select(cx, &value, two_state, &selects)
    } else {
        match selects.as_slice() {
            [] => value,
            [select] => match &value {
                Value::Int(bits, _) => part_select(cx, bits, range, two_state, select),
                Value::Str(bytes) => {
                    // A character of a string is a two-state byte.
                    return (string_index(cx, bytes, select), State::TWO_STATE);
                }
                _ => unsupported(
                    cx.scope,
                    select,
                    "a select of a value that is not an integer",
                ),
            },
            _ => unsupported(cx.scope, node, "a multi-dimensional select of a constant"),
        }
    };
    let state = State::of_type(two_state, &selected);
    (selected, state)
}

/// `[index]` after an array parameter, one select per dimension. An index
/// that is not a known integer inside the dimension gives the element's
/// default value, as a read out of range does.
fn element_select(
    cx: &mut Preparation<'_, impl Constants>,
    array: &Value,
    two_state: bool,
    selects: &[SyntaxNode],
) -> Value {
    let mut current = array;
    for select in selects {
        let Value::Array {
            left,
            right,
            elements,
        } = current
        else {
            return unsupported(cx.scope, select, "a select of a value that is not an array");
        };
        let bounds: Vec<SyntaxNode> = iapyx_syntax::ast::exprs(select).collect();
        let [index] = bounds.as_slice() else {
            return unsupported(cx.scope, select, "a part select of an array parameter");
        };
        let index = cx.operand(index);
        if matches!(index, Value::Error) {
            return Value::Error;
        }
        let inside = index.to_i128().and_then(|index| {
            let offset = if left >= right {
                left.checked_sub(index)
            } else {
                index.checked_sub(*left)
            }?;
            usize::try_from(offset)
                .ok()
                .filter(|&offset| offset < elements.len())
        });
        // A type-only read needs an element of the declared shape even
        // when the index's value is not available yet.
        let Some(offset) = inside.or_else(|| (!cx.want_value && !elements.is_empty()).then_some(0))
        else {
            return default_element(cx.scope, select, elements.first(), two_state);
        };
        current = &elements[offset];
    }
    current.clone()
}

/// The value an index that is out of range or not known gives for an
/// element: the default of its type, which is `0` for a two-state element
/// and unknown for a four-state one, as a bit select out of range reads
/// (IEEE 1800-2017 §11.5.1, Table 6-7).
fn default_element(
    cx: &mut impl Constants,
    select: &SyntaxNode,
    element: Option<&Value>,
    two_state: bool,
) -> Value {
    match element {
        Some(Value::Int(bits, sign)) => {
            Value::Int(Vec4::filled(bits.width(), fill(two_state)), *sign)
        }
        Some(Value::Real(_)) => Value::Real(f64::NAN),
        Some(Value::Str(_)) => Value::Str(Vec::new()),
        _ => unsupported(
            cx,
            select,
            "an element of an array parameter read out of range",
        ),
    }
}

/// The bit a select of a two-state constant reads where one of a four-state
/// constant reads `x`: outside the declared range and at an index with an
/// `x` or a `z` (IEEE 1800-2017 §11.5.1).
fn fill(two_state: bool) -> Bit {
    if two_state {
        Bit::Zero
    } else {
        Bit::X
    }
}

const MAX_SELECT_WIDTH: u32 = 1 << 22;

/// `[msb:lsb]`, `[index]`, `[base+:width]` or `[base-:width]` of an integral
/// constant (IEEE 1364-2005 §5.2.1).
fn part_select(
    cx: &mut Preparation<'_, impl Constants>,
    bits: &Vec4,
    range: Option<(i128, i128)>,
    two_state: bool,
    select: &SyntaxNode,
) -> Value {
    let indexed = select
        .children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find_map(|token| match token.kind() {
            PLUS_COLON => Some(true),
            DASH_COLON => Some(false),
            _ => None,
        });
    let Some(ascending) = indexed else {
        return fixed_select(cx, bits, range, two_state, select);
    };
    let bounds: Vec<SyntaxNode> = iapyx_syntax::ast::exprs(select).collect();
    let [base, width] = bounds.as_slice() else {
        return unsupported(cx.scope, select, "an indexed part select of a constant");
    };
    indexed_select(cx, bits, range, two_state, select, (base, width), ascending)
}

/// A string subscript reads one byte, starting at its leftmost character:
/// the signed `byte` that `getc` returns, through the reading the typing
/// layer gives it (IEEE 1800-2017 §6.16, Table 6-9; §6.16.3; §6.11.1). An
/// unknown or out-of-bounds index reads zero (§6.16.3).
fn string_index(
    cx: &mut Preparation<'_, impl Constants>,
    bytes: &[u8],
    select: &SyntaxNode,
) -> Value {
    let mut bounds = iapyx_syntax::ast::exprs(select);
    let (Some(index), None) = (bounds.next(), bounds.next()) else {
        return invalid(
            cx.scope,
            select,
            "a string subscript shall select one character",
        );
    };
    // The index is the `int` argument of `getc` (IEEE 1800-2017 §6.16,
    // Table 6-9; §6.16.3), as the typing layer reads it: an unbased literal
    // is as wide as that `int` (§5.7.1), and `getc_index` cuts it to 32
    // signed bits, where a bit that is not known reads 0.
    let unbased = Evaluator::is_unbased_in_context(&index);
    let value = cx.operand_in(&index, unbased.then_some(GETC_INDEX_WIDTH));
    match value {
        Value::Int(bits, sign) => {
            let (bits, sign) = string_byte(bytes, getc_index(&bits, sign));
            Value::Int(bits, sign)
        }
        Value::Error => Value::Error,
        _ => invalid(cx.scope, &index, "a string index shall be an integer"),
    }
}

/// `[msb:lsb]` or `[index]` of an integral constant.
fn fixed_select(
    cx: &mut Preparation<'_, impl Constants>,
    bits: &Vec4,
    range: Option<(i128, i128)>,
    two_state: bool,
    select: &SyntaxNode,
) -> Value {
    let bounds: Vec<SyntaxNode> = iapyx_syntax::ast::exprs(select).collect();
    let first = bounds.first().map(|bound| {
        if bounds.len() == 1 {
            cx.operand(bound)
        } else {
            eval(cx.scope, bound)
        }
    });
    let second = bounds.get(1).map(|bound| eval(cx.scope, bound));
    if [&first, &second]
        .into_iter()
        .flatten()
        .any(|value| matches!(value, Value::Error))
    {
        return Value::Error;
    }
    // A bit select whose index has an `x` or `z` bit reads the default of
    // the base's bits (IEEE 1800-2017 §11.5.1); only a range needs known
    // bounds.
    if let (Some(Value::Int(index, _)), None) = (first.as_ref(), second.as_ref()) {
        if !index.is_two_state() {
            return Value::Int(Vec4::filled(1, fill(two_state)), Sign::Unsigned);
        }
    }
    let as_bound = |value: Option<&Value>| match value {
        Some(value @ Value::Int(_, _)) => value.to_i128(),
        _ => None,
    };
    let (Some(left), Some(right)) = (
        as_bound(first.as_ref()),
        as_bound(second.as_ref().or(first.as_ref())),
    ) else {
        return unsupported(
            cx.scope,
            select,
            "a select whose bound is not a known constant integer",
        );
    };
    select_range(cx.scope, bits, range, two_state, select, left, right)
}

/// `[base+:width]` and `[base-:width]`: the `width` indices from `base`
/// upward or downward, which are the bits of the part select that names
/// them in the declared direction (IEEE 1364-2005 §5.2.1). The width shall
/// be a positive constant integer. A base with an `x` or a `z` names no
/// bit, so every position reads the default of the base's bits, as a bit
/// select reads for such an index (IEEE 1800-2017 §11.5.1).
fn indexed_select(
    cx: &mut Preparation<'_, impl Constants>,
    bits: &Vec4,
    range: Option<(i128, i128)>,
    two_state: bool,
    select: &SyntaxNode,
    operands: (&SyntaxNode, &SyntaxNode),
    ascending: bool,
) -> Value {
    let (base, width_expr) = operands;
    let width = eval(cx.scope, width_expr);
    let width = match &width {
        Value::Int(bits, sign) if bits.gt(&Vec4::zero(1), *sign) == Bit::One => {
            integer_operand(&width)
        }
        Value::Error => return Value::Error,
        _ => return invalid(
            cx.scope,
            width_expr,
            "the width of an indexed part select shall be a positive constant integer (IEEE 1800 §11.5.1)",
        ),
    };
    let Some(width) = width.filter(|&width| width <= i128::from(MAX_SELECT_WIDTH)) else {
        return unsupported(cx.scope, select, "a select wider than 2^22 bits");
    };
    let width = width as u32;
    let index = cx.operand(base);
    let Value::Int(_, _) = index else {
        return if matches!(index, Value::Error) {
            Value::Error
        } else {
            invalid(
                cx.scope,
                base,
                "the base of an indexed part select shall be a constant integer (IEEE 1800 §11.5.1)",
            )
        };
    };
    // A base that is unknown, or too large to name a bit of the constant,
    // gives the default of the base's bits at every position.
    let Some(start) = integer_operand(&index) else {
        return Value::Int(Vec4::filled(width, fill(two_state)), Sign::Unsigned);
    };
    // Work in bit offsets and carry the explicit width. A saturated offset is
    // too far outside the vector for any position of a supported select to reach it.
    let (decl_left, decl_right) = range.unwrap_or((i128::from(bits.width()) - 1, 0));
    let (offset, increasing) = if decl_left >= decl_right {
        (start.saturating_sub(decl_right), ascending)
    } else {
        (decl_right.saturating_sub(start), !ascending)
    };
    let low = if increasing {
        offset
    } else {
        offset.saturating_sub(i128::from(width) - 1)
    };
    select_bits(bits, low, width, fill(two_state))
}

/// The unsigned bytes of a string literal, with one zero byte for an empty
/// literal (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9).
fn packed_string(bytes: &[u8]) -> Vec4 {
    if bytes.is_empty() {
        Vec4::zero(8)
    } else {
        crate::typing::Value::byte_string_bits(bytes)
    }
}

/// A wide operand fits when its upper bits are all zero or sign extension.
fn integer_operand(value: &Value) -> Option<i128> {
    match value {
        Value::Int(bits, sign) if bits.width() > 128 => {
            let narrow = bits.resized(128, *sign);
            if narrow.resized(bits.width(), *sign) != *bits {
                return None;
            }
            Value::Int(narrow, *sign).to_i128()
        }
        _ => value.to_i128(),
    }
}

/// Reports an error of the design at `node`.
fn invalid(cx: &mut impl Constants, node: &SyntaxNode, message: &str) -> Value {
    cx.report(node, message.to_owned());
    Value::Error
}

/// The bits of the indices from `right` to `left`, bounds written in the
/// declared direction of the constant's range.
fn select_range(
    cx: &mut impl Constants,
    bits: &Vec4,
    range: Option<(i128, i128)>,
    two_state: bool,
    select: &SyntaxNode,
    left: i128,
    right: i128,
) -> Value {
    let (decl_left, decl_right) = range.unwrap_or((i128::from(bits.width()) - 1, 0));
    if (decl_left >= decl_right && left < right) || (decl_left < decl_right && left > right) {
        return unsupported(cx, select, "a reversed select of a constant");
    }
    let span = left.abs_diff(right);
    if span >= u128::from(MAX_SELECT_WIDTH) {
        return unsupported(cx, select, "a select wider than 2^22 bits");
    }
    let low = if decl_left >= decl_right {
        right.saturating_sub(decl_right)
    } else {
        decl_right.saturating_sub(right)
    };
    select_bits(bits, low, span as u32 + 1, fill(two_state))
}

/// Read a fixed number of bits starting at the lowest offset, with padding
/// outside the vector (IEEE 1800-2017 §11.5.1).
fn select_bits(bits: &Vec4, low: i128, width: u32, padding: Bit) -> Value {
    let high = low.saturating_add(i128::from(width) - 1);
    let top = i128::from(bits.width()) - 1;
    let (in_low, in_high) = (low.max(0), high.min(top));
    let selected = if in_low > in_high {
        Vec4::filled(width, padding)
    } else {
        let parts = [
            Vec4::filled((high - in_high) as u32, padding),
            bits.part_select(in_high as u32, in_low as u32)
                .expect("ordered, bounded offsets"),
            Vec4::filled((in_low - low) as u32, padding),
        ];
        Vec4::concat(&parts.iter().collect::<Vec<_>>())
    };
    Value::Int(selected, Sign::Unsigned)
}

/// A unary operator gives its operand's type to the result, so the result is
/// two-state when the operand is. A reduction or a logical negation is a
/// flag, of a two-state type when the operand is two-state and no unknown
/// bit was produced in it.
fn unary(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Prepared, State) {
    let unary = UnaryExpr::from_syntax(node.clone());
    if let (Some(op), Some(operand)) = (operator(node), unary.operand()) {
        let (operand, state) = prepare(cx, &operand);
        if matches!(op, PLUS | DASH | TILDE) {
            match operand.into_integral() {
                Ok(operand) => {
                    return (
                        Prepared::Integral(Integral {
                            width: operand.width,
                            sign: operand.sign,
                            kind: IntegralKind::Unary(op, Box::new(operand)),
                        }),
                        state,
                    );
                }
                Err(value) => {
                    return (
                        Prepared::Value(unary_value(cx.scope, node, op, value)),
                        State::FOUR_STATE,
                    )
                }
            }
        }
        let mut known = state.known;
        let operand = operand.evaluate_with_state(None, &mut known);
        return (
            Prepared::Value(unary_value(cx.scope, node, op, operand)),
            State {
                known,
                ..state.of_operands()
            },
        );
    }
    (Prepared::Value(Value::Error), State::FOUR_STATE)
}

fn unary_value(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    op: SyntaxKind,
    operand: Value,
) -> Value {
    match operand {
        Value::Error => Value::Error,
        Value::Real(real) => match op {
            PLUS => Value::Real(real),
            DASH => Value::Real(-real),
            _ => unsupported(cx, node, "this operator on a real operand"),
        },
        Value::Str(_) => unsupported(cx, node, "this operator on a string"),
        Value::Int(bits, _) => match op {
            BANG => bit(bits.logical_not()),
            AMP => bit(bits.reduce_and()),
            TILDE_AMP => bit(bits.reduce_nand()),
            PIPE => bit(bits.reduce_or()),
            TILDE_PIPE => bit(bits.reduce_nor()),
            CARET => bit(bits.reduce_xor()),
            TILDE_CARET | CARET_TILDE => bit(bits.reduce_xnor()),
            _ => unsupported(cx, node, "this unary operator"),
        },
        // An array or a type parameter.
        Value::Type(_) | Value::Array { .. } => {
            unsupported(cx, node, "this operator on an array or a type parameter")
        }
    }
}

fn operator(node: &SyntaxNode) -> Option<SyntaxKind> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|token| !token.is_trivia())
        .map(|token| token.kind())
}

/// `a -> b` and `a <-> b`, one bit (IEEE 1800 §11.4.7).
fn implication(a: &Vec4, b: &Vec4, equivalent: bool) -> Bit {
    let one_bit = |bit: Bit| Vec4::from_bits(&[bit]);
    if !equivalent {
        return one_bit(a.logical_not()).logical_or(b);
    }
    let both = one_bit(a.logical_and(b));
    let neither = one_bit(one_bit(a.logical_or(b)).logical_not());
    both.logical_or(&neither)
}

/// A binary operator gives a two-state type to its result when each operand
/// has one; a comparison, a logical operator and an implication are flags,
/// of a two-state type when each operand is two-state as an operand.
fn binary_expr(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Prepared, State) {
    let binary = BinaryExpr::from_syntax(node.clone());
    let (Some(op), Some(lhs), Some(rhs)) = (operator(node), binary.lhs(), binary.rhs()) else {
        return (
            Prepared::Value(unsupported(
                cx.scope,
                node,
                "an incomplete binary expression",
            )),
            State::FOUR_STATE,
        );
    };
    let (lhs, lhs_state) = prepare(cx, &lhs);
    let (rhs, rhs_state) = prepare(cx, &rhs);
    let mut state = lhs_state.both(rhs_state);
    let prepared = binary_operands(cx.scope, node, op, lhs, rhs, &mut state);
    (prepared, state)
}

fn binary_operands(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    op: SyntaxKind,
    lhs: Prepared,
    rhs: Prepared,
    state: &mut State,
) -> Prepared {
    let ordinary = matches!(
        op,
        PLUS | DASH | STAR | SLASH | PERCENT | AMP | PIPE | CARET | TILDE_CARET | CARET_TILDE
    );
    let lhs_determined = matches!(op, POW | SHL | ASHL | SHR | ASHR);
    let comparison = matches!(op, EQ2 | NE | EQ3 | NE3 | LT | LE | GT | GE);
    if ordinary || lhs_determined || comparison {
        match (lhs.into_integral(), rhs.into_integral()) {
            (Ok(lhs), Ok(rhs)) if lhs_determined => Prepared::Integral(Integral {
                width: lhs.width,
                sign: lhs.sign,
                kind: IntegralKind::ShiftOrPower(op, Box::new(lhs), Box::new(rhs)),
            }),
            (Ok(lhs), Ok(rhs)) => {
                let width = width::binary(lhs.width, rhs.width);
                let sign = expression_sign([lhs.sign, rhs.sign]);
                if comparison {
                    let lhs = Value::Int(lhs.bits(width, sign, &mut state.known), sign);
                    let rhs = Value::Int(rhs.bits(width, sign, &mut state.known), sign);
                    *state = state.of_operands();
                    return Prepared::Value(binary_value(cx, node, op, lhs, rhs));
                }
                Prepared::Integral(Integral {
                    width,
                    sign,
                    kind: IntegralKind::Binary(op, Box::new((lhs, rhs))),
                })
            }
            (lhs, rhs) => {
                // At least one operand is non-integral.
                *state = State::FOUR_STATE;
                let to_value = |operand| match operand {
                    Ok(integral) => Prepared::Integral(integral).evaluate(None),
                    Err(value) => value,
                };
                Prepared::Value(binary_value(cx, node, op, to_value(lhs), to_value(rhs)))
            }
        }
    } else {
        let value = binary_value(
            cx,
            node,
            op,
            lhs.evaluate_with_state(None, &mut state.known),
            rhs.evaluate_with_state(None, &mut state.known),
        );
        *state = state.of_operands();
        Prepared::Value(value)
    }
}

pub(super) fn compound_assignment(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    op: SyntaxKind,
    lhs: Value,
    rhs: Value,
) -> Value {
    let Some(op) = op.compound_assignment_operator() else {
        return unsupported(cx, node, "this loop generate step");
    };
    binary_value(cx, node, op, lhs, rhs)
}

fn binary_value(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    op: SyntaxKind,
    lhs: Value,
    rhs: Value,
) -> Value {
    if matches!(lhs, Value::Error) || matches!(rhs, Value::Error) {
        return Value::Error;
    }
    if lhs.is_aggregate() || rhs.is_aggregate() {
        return unsupported(
            cx,
            node,
            "an array or a type parameter as an operand of this operator",
        );
    }
    if matches!(lhs, Value::Str(_)) || matches!(rhs, Value::Str(_)) {
        return unsupported(cx, node, "a string operand of this operator");
    }
    if matches!(lhs, Value::Real(_)) || matches!(rhs, Value::Real(_)) {
        let a = real_of(&lhs).unwrap_or(0.0);
        let b = real_of(&rhs).unwrap_or(0.0);
        return match op {
            PLUS => Value::Real(a + b),
            DASH => Value::Real(a - b),
            STAR => Value::Real(a * b),
            SLASH => Value::Real(a / b),
            PERCENT => Value::Real(a % b),
            POW => Value::Real(a.powf(b)),
            EQ2 => real_comparison(a == b),
            NE => real_comparison(a != b),
            LT => real_comparison(a < b),
            LE => real_comparison(a <= b),
            GT => real_comparison(a > b),
            GE => real_comparison(a >= b),
            AND2 => real_comparison(a != 0.0 && b != 0.0),
            OR2 => real_comparison(a != 0.0 || b != 0.0),
            ARROW => real_comparison(a == 0.0 || b != 0.0),
            EQUIV => real_comparison((a == 0.0) == (b == 0.0)),
            _ => unsupported(cx, node, "this operator on real operands"),
        };
    }
    let (Value::Int(a, a_sign), Value::Int(b, b_sign)) = (&lhs, &rhs) else {
        return Value::Error;
    };
    let sign = expression_sign([*a_sign, *b_sign]);
    let w = width::binary(a.width(), b.width());
    match op {
        EQ2 => bit(a.eq(b, sign)),
        NE => bit(a.ne(b, sign)),
        EQ3 => bit(a.case_eq(b, sign)),
        NE3 => bit(a.case_ne(b, sign)),
        LT => bit(a.lt(b, sign)),
        LE => bit(a.le(b, sign)),
        GT => bit(a.gt(b, sign)),
        GE => bit(a.ge(b, sign)),
        AND2 => bit(a.logical_and(b)),
        OR2 => bit(a.logical_or(b)),
        ARROW => bit(implication(a, b, false)),
        EQUIV => bit(implication(a, b, true)),
        POW | SHL | ASHL | SHR | ASHR => integral_binary(op, a, b, a.width(), *a_sign, *b_sign)
            .map_or(Value::Error, |(bits, sign)| Value::Int(bits, sign)),
        _ => integral_binary(op, a, b, w, sign, sign).map_or_else(
            || unsupported(cx, node, "this binary operator"),
            |(bits, sign)| Value::Int(bits, sign),
        ),
    }
}

fn integral_binary(
    op: SyntaxKind,
    a: &Vec4,
    b: &Vec4,
    width: u32,
    sign: Sign,
    rhs_sign: Sign,
) -> Option<(Vec4, Sign)> {
    let bits = match op {
        PLUS => a.add(b, width, sign),
        DASH => a.sub(b, width, sign),
        STAR => a.mul(b, width, sign),
        SLASH => a.div(b, width, sign),
        PERCENT => a.rem(b, width, sign),
        POW => a.pow(b, width, sign, rhs_sign),
        AMP => a.and(b, width, sign),
        PIPE => a.or(b, width, sign),
        CARET => a.xor(b, width, sign),
        TILDE_CARET | CARET_TILDE => a.xnor(b, width, sign),
        SHL | ASHL => a.shl(b, width, sign),
        SHR => a.shr(b, width, sign),
        ASHR => a.shr_arithmetic(b, width, sign),
        _ => return None,
    };
    Some((bits, sign))
}

fn real_comparison(truth: bool) -> Value {
    bit(if truth { Bit::One } else { Bit::Zero })
}

/// `c ? a : b` (IEEE 1364-2005 §5.1.9; IEEE 1800-2017 §11.4.11): the result
/// is as wide as the wider branch, signed when both branches are, and an
/// ambiguous condition merges the branches bit by bit. The result is
/// two-state when the condition and each branch are. Only the branch a known
/// condition selects is evaluated, so an unknown bit that only the
/// evaluation of the other would produce is not seen; the other is still
/// read, for its diagnostics and for the width and the signedness of the
/// result.
fn conditional(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Prepared, State) {
    let conditional = ConditionalExpr::from_syntax(node.clone());
    let (Some(condition), Some(then), Some(otherwise)) = (
        conditional.condition(),
        conditional.then_expr(),
        conditional.else_expr(),
    ) else {
        return (
            Prepared::Value(unsupported(
                cx.scope,
                node,
                "an incomplete conditional expression",
            )),
            State::FOUR_STATE,
        );
    };
    let truth = eval_condition_typed(cx, &condition);
    let choose_then = matches!(truth, Ok((None | Some(true), _)));
    let choose_else = matches!(truth, Ok((None | Some(false), _)));
    let (then, then_state) = prepare(&mut cx.arm(choose_then), &then);
    let (otherwise, otherwise_state) = prepare(&mut cx.arm(choose_else), &otherwise);
    let Ok((truth, condition)) = truth else {
        return (Prepared::Value(Value::Error), State::FOUR_STATE);
    };
    let arms = then_state.both(otherwise_state);
    let selected = match truth {
        Some(true) => then_state,
        Some(false) => otherwise_state,
        None => arms,
    };
    (
        conditional_branches(cx.scope, node, truth, then, otherwise, cx.want_value),
        State {
            known: condition.known && selected.known,
            ..condition.both(arms).of_operands()
        },
    )
}

fn conditional_branches(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    truth: Option<bool>,
    then: Prepared,
    otherwise: Prepared,
    want_value: bool,
) -> Prepared {
    // A string arm sets the result type (IEEE 1800 §6.16). Convert the
    // other arm only if it can contribute to the value of the conditional.
    let (then, otherwise) = match (then, otherwise) {
        (s @ Prepared::Value(Value::Str(_)), other) if want_value && truth != Some(true) => {
            (s, string_arm(cx, node, other))
        }
        (other, s @ Prepared::Value(Value::Str(_))) if want_value && truth != Some(false) => {
            (string_arm(cx, node, other), s)
        }
        arms => arms,
    };
    let then = then.into_integral();
    let otherwise = otherwise.into_integral();
    if matches!(then, Err(Value::Error)) || matches!(otherwise, Err(Value::Error)) {
        return Prepared::Value(Value::Error);
    }
    let value = match (then, otherwise) {
        (Ok(then), Ok(otherwise)) => {
            let width = width::conditional(then.width, otherwise.width);
            let sign = expression_sign([then.sign, otherwise.sign]);
            let condition = match truth {
                Some(true) => Bit::One,
                Some(false) => Bit::Zero,
                None => Bit::X,
            };
            return Prepared::Integral(Integral {
                width,
                sign,
                kind: IntegralKind::Select(condition, Box::new((then, otherwise))),
            });
        }
        (then, otherwise) => {
            let to_value = |operand| match operand {
                Ok(integral) => Prepared::Integral(integral).evaluate(None),
                Err(value) => value,
            };
            let then = to_value(then);
            let otherwise = to_value(otherwise);
            if then.is_aggregate() || otherwise.is_aggregate() {
                return Prepared::Value(unsupported(
                    cx,
                    node,
                    "an array or a type parameter as a branch of a conditional expression",
                ));
            }
            let real = matches!(then, Value::Real(_)) || matches!(otherwise, Value::Real(_));
            if !want_value
                && !real
                && (matches!(then, Value::Str(_)) || matches!(otherwise, Value::Str(_)))
            {
                return Prepared::Value(Value::Str(Vec::new()));
            }
            let selected = match truth {
                Some(true) => then,
                Some(false) => otherwise,
                None if real => Value::Real(0.0),
                None if then == otherwise => then,
                None => unsupported(
                    cx,
                    node,
                    "a conditional whose branches differ under an ambiguous condition",
                ),
            };
            if real {
                real_of(&selected).map_or_else(
                    || {
                        unsupported(
                            cx,
                            node,
                            "a real conditional with a non-numeric branch value",
                        )
                    },
                    Value::Real,
                )
            } else {
                selected
            }
        }
    };
    Prepared::Value(value)
}

/// The arm of a conditional beside a string arm, as a string when integral.
fn string_arm(cx: &mut impl Constants, node: &SyntaxNode, arm: Prepared) -> Prepared {
    match arm.literal_as_string() {
        Prepared::Value(value @ Value::Str(_)) => Prepared::Value(value),
        other => match other.evaluate(None) {
            value @ Value::Int(..) => Prepared::Value(param::to_string(
                cx,
                value,
                node,
                "a conditional string branch",
            )),
            value => Prepared::Value(value),
        },
    }
}

/// An operand of a concatenation or of a replication: its value, and the
/// state of its expression, two-state where it stands when a two-state type
/// gives it and its evaluation produced no unknown bit (IEEE 1800-2017
/// §6.11.2). The type is
/// that of the operand's expression: a name or a select of a constant has
/// the declared type; an operator, a conditional, a nested concatenation or
/// a replication has a two-state type when each of its operands has one; a
/// cast has the type it casts to and a call the type of its result, where
/// the evaluator reads it. An unknown bit produced during evaluation makes
/// the operand four-state even if a later operation masks it. A number
/// literal standing as the operand, including as the typical expression in
/// min:typ:max, is four-state whatever its digits (§5.7). An operand whose
/// type is not read, a call the scope reports, counts as four-state.
fn read_operand(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    eval_typed(prepare_expr(cx, node, true))
}

/// The operands between the braces of `node`, a concatenation or the list
/// a replication repeats: their bits, and whether every operand is of a
/// two-state type. IEEE 1800-2017 §11.4.12 joins the bits and §11.8.1 makes
/// the vector unsigned. §11.3.4 describes result values. iapyx interprets
/// the vector as two-state when every operand has a two-state type, so even
/// a known value from a four-state operand makes the vector four-state.
/// A replication with a count of zero has no bits
/// and is ignored (§11.4.12.1; IEEE 1364-2005 §5.4): it is legal only with
/// an operand of a positive size beside it, and it leaves the state type of
/// the vector to the operands that remain. `list` names the construct the
/// operands stand in, for a diagnostic.
fn operands(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    list: &str,
) -> Result<(Vec<Vec4>, State), Value> {
    let mut parts: Vec<Vec4> = Vec::new();
    let mut state = State::TWO_STATE;
    let mut zero_count: Option<SyntaxNode> = None;
    for operand in iapyx_syntax::ast::exprs(node) {
        let repeated = unwrapped(&operand);
        if repeated.kind() == REPLICATION {
            match replication(cx, &repeated) {
                Ok(Some((bits, repeated))) => {
                    parts.push(bits);
                    state = state.both(repeated);
                    continue;
                }
                Ok(None) => {
                    zero_count.get_or_insert(repeated);
                    continue;
                }
                Err(value) => return Err(value),
            }
        }
        let (value, operand_state) = read_operand(cx, &operand);
        state = state.both(operand_state);
        match value {
            Value::Int(bits, _) => parts.push(bits),
            // Both references read a string operand as its characters (IEEE
            // 1800-2017 §6.16, §11.4.12), a form elaboration has yet to read;
            // the typing evaluator defers to the same words.
            Value::Str(_) => {
                return Err(unsupported(
                    cx.scope,
                    &operand,
                    &format!("a string operand in {list}"),
                ))
            }
            Value::Real(_) => {
                return Err(unsupported(
                    cx.scope,
                    &operand,
                    &format!("a real operand in {list}"),
                ))
            }
            Value::Error => return Err(Value::Error),
            _ => {
                return Err(unsupported(
                    cx.scope,
                    &operand,
                    &format!("an array or a type parameter operand in {list}"),
                ))
            }
        }
    }
    if parts.iter().all(|part| part.width() == 0) {
        if let Some(repeated) = zero_count {
            return Err(unsupported(
                cx.scope,
                &repeated,
                "a replication with a zero count outside a concatenation with other operands",
            ));
        }
    }
    Ok((parts, state.of_operands()))
}

/// IEEE 1800-2017 §11.4.12 joins the operands into one vector, read as
/// [`operands`] reads them, and the single select after it is applied.
fn concat(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    let (parts, state) = match operands(cx, node, "a concatenation") {
        Ok(read) => read,
        Err(value) => return (value, State::FOUR_STATE),
    };
    let Some(total) = width::concat(&parts.iter().map(Vec4::width).collect::<Vec<_>>()) else {
        return (
            unsupported(cx.scope, node, "a concatenation wider than 2^32 bits"),
            State::FOUR_STATE,
        );
    };
    if total > 1 << 22 {
        return (
            unsupported(cx.scope, node, "a concatenation wider than 2^22 bits"),
            State::FOUR_STATE,
        );
    }
    let references: Vec<&Vec4> = parts.iter().collect();
    match selected(cx, Vec4::concat(&references), state.two_state(), node) {
        Ok(bits) => (Value::Int(bits, Sign::Unsigned), state),
        Err(value) => (value, State::FOUR_STATE),
    }
}

/// Apply the single select allowed after a concatenation or replication
/// (IEEE 1800-2017 Annex A.8.1, A.8.4). §11.5.1 specifies `0` or `x` for
/// an invalid bit-select according to the vector's type. For a part-select,
/// iapyx represents the specified out-of-range `x` as `0` in a two-state
/// result (§6.11.2).
fn selected(
    cx: &mut Preparation<'_, impl Constants>,
    bits: Vec4,
    two_state: bool,
    node: &SyntaxNode,
) -> Result<Vec4, Value> {
    let mut selects = node.child_nodes(SELECT);
    let Some(select) = selects.next() else {
        return Ok(bits);
    };
    let selected = match part_select(cx, &bits, None, two_state, &select) {
        Value::Int(selected, _) => selected,
        value => return Err(value),
    };
    match selects.next() {
        None => Ok(selected),
        Some(second) => Err(unsupported(
            cx.scope,
            &second,
            "a second select of a concatenation or a replication",
        )),
    }
}

/// `{n{...}}`: `Ok(None)` for a count of zero, which is legal inside a
/// concatenation only, beside an operand of a positive size (IEEE
/// 1800-2017 §11.4.12.1). The operands are read at any count, so one that
/// is not integral is reported at a count of zero too. The bits come with
/// whether every operand is of a two-state type, as a concatenation gives
/// them.
fn replication(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
) -> Result<Option<(Vec4, State)>, Value> {
    let count = node
        .children()
        .next()
        .map(|count| eval(cx.scope, &count))
        .unwrap_or(Value::Error);
    let Value::Int(count_bits, _) = &count else {
        return Err(match count {
            Value::Error => Value::Error,
            _ => unsupported(
                cx.scope,
                node,
                "a replication whose count is not a constant integer",
            ),
        });
    };
    let positive_count = count_bits
        .to_u128()
        .and_then(|count| u32::try_from(count).ok())
        .filter(|count| *count > 0);
    if positive_count.is_none() {
        if !count_bits.is_zero() {
            return Err(unsupported(
                cx.scope,
                node,
                "a replication whose count is not a known nonnegative integer",
            ));
        }
        if node.child_node(SELECT).is_some() {
            return Err(unsupported(
                cx.scope,
                node,
                "a select of a replication with a zero count",
            ));
        }
    }
    let Some(inner) = node.child_node(CONCAT) else {
        return Err(Value::Error);
    };
    let (parts, state) = operands(cx, &inner, "a replication")?;
    let Some(count) = positive_count else {
        return Ok(None);
    };
    let unit = width::concat(&parts.iter().map(Vec4::width).collect::<Vec<_>>());
    let total = unit.and_then(|unit| width::replication(unit, count));
    match total {
        Some(total) if total <= 1 << 22 => {
            let references: Vec<&Vec4> = parts.iter().collect();
            selected(
                cx,
                Vec4::concat(&references).replicate(count),
                state.two_state(),
                node,
            )
            .map(|bits| Some((bits, state)))
        }
        Some(_) => Err(unsupported(
            cx.scope,
            node,
            "a replication wider than 2^22 bits",
        )),
        None => Err(unsupported(
            cx.scope,
            node,
            "a replication whose width overflows",
        )),
    }
}

/// A cast (IEEE 1800-2017 §6.24.1), with the state of the type it casts to:
/// two-state for `bit`, `byte`, `shortint`, `int` and `longint` and for a
/// type parameter of a two-state type, four-state for the other integer
/// types. A cast to `signed` or `unsigned` keeps the state its operand
/// would give a concatenation, so a bare number literal is four-state
/// whatever its digits (§5.7).
fn cast(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    let cast = iapyx_syntax::ast::CastExpr::from_syntax(node.clone());
    let mut elements = cast
        .syntax()
        .children_with_tokens()
        .filter(|element| !element.is_trivia());
    let type_text = elements
        .by_ref()
        .take_while(|element| element.kind() != APOSTROPHE)
        .map(|element| match element {
            SyntaxElement::Token(token) => token.text().to_owned(),
            SyntaxElement::Node(inner) => inner.text().to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    // The operand is the parenthesized expression after the apostrophe,
    // which is not the first one when the size is parenthesized, `(W+1)'(x)`.
    let Some(inner) = elements.find_map(|element| match element {
        SyntaxElement::Node(paren) if paren.kind() == PAREN_EXPR => paren.children().next(),
        _ => None,
    }) else {
        return (Value::Error, State::FOUR_STATE);
    };
    let type_name = type_text.trim();
    // A type parameter's name casts to its type (IEEE 1800 §6.24.1).
    let named = match cx.scope.lookup(type_name) {
        Some(Value::Type(ty)) => Some(ty),
        _ => None,
    };
    // An integer type keyword casts to the type of the element it names; a
    // cast is an IEEE 1800 construct, so the keyword is read with the
    // SystemVerilog keywords. A real or a string keyword casts its own way
    // below.
    let integer = SyntaxKind::from_keyword_in(type_name, Language::SystemVerilog)
        .and_then(crate::elab::element_of)
        .and_then(|element| param::ResolvedType::of_integer(element, None));
    let width = named
        .as_ref()
        .and_then(|ty| ty.width())
        .map(|bits| u32::try_from(bits).unwrap_or(u32::MAX))
        .or_else(|| integer.as_ref().and_then(param::ResolvedType::width));
    // A size cast, `N'(x)`, is neither a named type nor a keyword. Its size
    // is read first: one that is not a positive constant integer is an
    // error at the size, and the operand is not read.
    let size = if named.is_none() && integer.is_none() {
        cast_size(cx.scope, node)
    } else {
        None
    };
    let size = match size {
        Some(size) => match cast_width(cx.scope, &size) {
            Some(width) => Some(width),
            None => return (Value::Error, State::FOUR_STATE),
        },
        None => None,
    };
    let (operand, operand_state) = prepare_expr(cx, &inner, true);
    if let Some(ty) = named {
        // Convert a literal to the named type just as in a parameter assignment.
        let value = operand.evaluate(width);
        let resolved = param::ResolvedType::cast_type(cx.scope, node, &ty);
        let value = param::convert(cx.scope, value, &resolved, node);
        return (value.clone(), State::of_type(resolved.two_state(), &value));
    }
    // A size cast has the signedness of its operand and, as the typing
    // layer reads it, a four-state type.
    if let Some(width) = size {
        let value = size_cast(cx.scope, &inner, operand, width);
        return (value.clone(), State::of_type(false, &value));
    }
    // A signing cast keeps the type and the state of its operand.
    let signing = matches!(type_name, "signed" | "unsigned");
    let mut signed_state = operand_state;
    let value = operand
        .literal_as_string()
        .evaluate_with_state(width, &mut signed_state.known);
    let signed_state = State {
        operand: signed_state.operand && signing,
        ..signed_state
    };
    match (type_name, value, integer) {
        (_, Value::Error, _) => (Value::Error, State::FOUR_STATE),
        ("signed", Value::Int(bits, _), _) => (Value::Int(bits, Sign::Signed), signed_state),
        ("unsigned", Value::Int(bits, _), _) => (Value::Int(bits, Sign::Unsigned), signed_state),
        // An integer type keyword coerces a number: resized, and rounded
        // when it is real (IEEE 1364-2005 §4.8.2, §5.4.1).
        (_, value @ (Value::Int(_, _) | Value::Real(_)), Some(integer)) => {
            let value = param::convert(cx.scope, value, &integer, node);
            (value.clone(), State::of_type(integer.two_state(), &value))
        }
        // A cast to `real` reads its operand as a real parameter does: an
        // integral value by its known bits, a real as it is, and a string
        // as the unsigned constant it stands for (IEEE 1364-2005 §2.6.1,
        // §4.8.2; IEEE 1800 §6.24.1). An operand of another kind is an
        // error at the operand.
        ("real", value, _) => (
            real_of(&value).map_or_else(
                || {
                    invalid(
                        cx.scope,
                        &inner,
                        &format!(
                            "the operand of a cast to `real` shall be an integral value, a real or a \
                             string (IEEE 1800 §6.24.1), and this is {}",
                            kind(&value)
                        ),
                    )
                },
                Value::Real,
            ),
            State::FOUR_STATE,
        ),
        ("string", value, _) => (
            param::to_string(cx.scope, value, node, "a string cast"),
            State::FOUR_STATE,
        ),
        _ => (unsupported(cx.scope, node, "this cast"), State::FOUR_STATE),
    }
}

/// The size a cast writes before its apostrophe, `N'(x)` (IEEE 1800
/// §6.24.1): the one expression that stands there when it names a value
/// and not a type.
fn cast_size(cx: &impl Constants, node: &SyntaxNode) -> Option<SyntaxNode> {
    let before: Vec<SyntaxElement> = node
        .children_with_tokens()
        .take_while(|element| element.kind() != APOSTROPHE)
        .filter(|element| !element.is_trivia())
        .collect();
    let [SyntaxElement::Node(size)] = before.as_slice() else {
        return None;
    };
    if !iapyx_syntax::ast::is_expr(size) {
        return None;
    }
    // Leave a name without a value declaration to the type-cast path.
    if param::single_name(size).is_some_and(|name| !cx.has_value_name(&name)) {
        return None;
    }
    Some(size.clone())
}

const CAST_SIZE: &str =
    "the size of a size cast shall be a positive constant integer (IEEE 1800 §6.24.1)";

/// The bits a size cast gives: a positive constant integer, as wide as the
/// widest select or concatenation the evaluator reads. `None` once an error
/// is reported at the size.
fn cast_width(cx: &mut impl Constants, size: &SyntaxNode) -> Option<u32> {
    let value = eval(cx, size);
    match &value {
        Value::Error => return None,
        Value::Int(bits, sign) if bits.gt(&Vec4::zero(1), *sign) == Bit::One => {}
        _ => {
            invalid(cx, size, CAST_SIZE);
            return None;
        }
    }
    match integer_operand(&value) {
        Some(width) if width <= i128::from(MAX_SELECT_WIDTH) => Some(width as u32),
        _ => {
            unsupported(cx, size, "a size cast wider than 2^22 bits");
            None
        }
    }
}

/// `N'(x)`: the `N` bits of `x`, with the signedness of `x` (IEEE 1800
/// §6.24.1). `x` is read as the right side of an assignment to `N` bits is
/// (IEEE 1364-2005 §5.5.2): at least `N` bits wide, and never narrower
/// than its own width. The result takes its low `N` bits. A real is
/// rounded to the nearest integer, away from zero at a half, and is
/// signed (IEEE 1364-2005 §4.8.2). A string literal is its bytes as an
/// unsigned value (IEEE 1364-2005 §2.6.1; IEEE 1800 §5.9).
fn size_cast(cx: &mut impl Constants, inner: &SyntaxNode, operand: Prepared, width: u32) -> Value {
    match operand {
        Prepared::StringLiteral(bytes) => Value::Int(
            packed_string(&bytes).resized(width, Sign::Unsigned),
            Sign::Unsigned,
        ),
        Prepared::Value(Value::Real(real)) => {
            Value::Int(Vec4::from_real(width, real, false), Sign::Signed)
        }
        Prepared::Value(value @ (Value::Str(_) | Value::Type(_) | Value::Array { .. })) => invalid(
            cx,
            inner,
            &format!(
                "the operand of a size cast shall be an integral value (IEEE 1800 §6.24.1), and this is {}",
                kind(&value)
            ),
        ),
        operand => match operand.evaluate(Some(width)) {
            Value::Int(bits, sign) => Value::Int(bits.resized(width, sign), sign),
            value => value,
        },
    }
}

/// What a value of a kind a construct cannot read is, for its diagnostic.
fn kind(value: &Value) -> &'static str {
    match value {
        Value::Real(_) => "a real",
        Value::Str(_) => "a string",
        Value::Type(_) => "a type",
        Value::Array { .. } => "an unpacked array",
        Value::Int(..) | Value::Error => "an integer",
    }
}

/// The token of the string literal an argument is, alone or in its
/// parentheses; `None` for any other argument, a parameter of the string
/// type among them.
/// The bytes of the string literal `token`, which `node` holds. The one
/// reader of a literal (IEEE 1364-2005 §2.6; IEEE 1800-2017 §5.9.2); each
/// escape it does not define is the scope's to report, once an occurrence.
fn read_string(scope: &mut impl Constants, node: &SyntaxNode, token: &SyntaxToken) -> Vec<u8> {
    let range = token.text_range();
    let read = iapyx_syntax::string::unescape(token.text());
    for undefined in &read.undefined {
        scope.undefined_escape(
            node,
            TextRange {
                start: range.start + TextSize::from(undefined.offset),
                end: range.end,
            },
            undefined.message(),
        );
    }
    read.bytes
}

fn string_literal(argument: &Expr) -> Option<SyntaxToken> {
    fn alone(node: &SyntaxNode) -> Option<SyntaxToken> {
        match node.kind() {
            PAREN_EXPR => alone(&node.children().next()?),
            EXPR => match node
                .children_with_tokens()
                .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
            {
                Some(SyntaxElement::Token(token)) if token.kind() == STRING => Some(token),
                Some(SyntaxElement::Node(inner)) => alone(&inner),
                _ => None,
            },
            _ => None,
        }
    }
    match argument {
        Expr::Str(token) => Some(token.clone()),
        Expr::Node(kind) => alone(kind.syntax()),
        Expr::Token(_) => None,
    }
}

/// The unsigned constant a string literal stands for where `$bits` or
/// `$clog2` reads it: eight bits a character, and the one NUL character
/// for a literal of zero characters (IEEE 1364-2005 §2.6.1; IEEE 1800-2017
/// §5.9). The bytes are read by `crate::typing::integral_bits`, the
/// conversion the typing layer reads a string operand with.
fn string_constant(mut bytes: Vec<u8>) -> Value {
    if bytes.is_empty() {
        bytes.push(0);
    }
    let bits = crate::typing::integral_bits(&crate::typing::Value::Str(bytes))
        .expect("the bits of a string");
    Value::Int(bits, Sign::Unsigned)
}

/// An elaborated array has fixed bounds, and its converted elements
/// preserve their declared type. It is a bit-stream value only when every
/// element (including those of nested arrays) is integral.
fn is_fixed_bit_stream(value: &Value) -> bool {
    match value {
        Value::Int(..) => true,
        Value::Array { elements, .. } => elements.iter().all(is_fixed_bit_stream),
        _ => false,
    }
}

fn bit_query(
    cx: &mut Preparation<'_, impl Constants>,
    call: &iapyx_syntax::ast::Call,
    name: &str,
    query: BitQuery,
) -> Value {
    let argument = call.args().and_then(|list| {
        // A comma also counts when one of its arguments is omitted.
        if list
            .syntax()
            .children_with_tokens()
            .any(|item| item.kind() == COMMA)
        {
            return None;
        }
        list.args().next()
    });
    let Some(argument) = argument else {
        return invalid(
            cx.scope,
            call.syntax(),
            &format!("`{name}` takes one argument"),
        );
    };
    if argument.name().is_some() {
        return unsupported(
            cx.scope,
            argument.syntax(),
            &format!("a named argument to `{name}`"),
        );
    }
    let expression = argument.expr();
    let (at, value) = match &expression {
        Some(Expr::Node(kind)) => (kind.syntax(), cx.operand(kind.syntax())),
        Some(Expr::Str(token)) => (
            argument.syntax(),
            Value::Int(
                packed_string(&read_string(cx.scope, argument.syntax(), token)),
                Sign::Unsigned,
            ),
        ),
        _ => {
            return invalid(
                cx.scope,
                argument.syntax(),
                &format!("`{name}` requires a bit-stream expression"),
            )
        }
    };
    match value {
        Value::Int(bits, _) => {
            let (bits, sign) = query.evaluate(&bits);
            Value::Int(bits, sign)
        }
        Value::Error => Value::Error,
        Value::Array { .. } if is_fixed_bit_stream(&value) => {
            unsupported(cx.scope, at, &format!("`{name}` of an unpacked value"))
        }
        // A string operand is an error of the design at the operand, as the
        // typing evaluator reports it.
        Value::Str(_) => invalid(cx.scope, at, &string_operand(name.trim_start_matches('$'))),
        Value::Real(_) | Value::Type(_) | Value::Array { .. } => invalid(
            cx.scope,
            at,
            &format!("`{name}` requires a bit-stream expression"),
        ),
    }
}

/// `$countbits(V, '0, '1, ...)`: the number of bits of `V` whose value is
/// one of the control bits, an `int` (IEEE 1800-2017 §20.9). The value is
/// read as [`bit_query`] reads it, and each control by its least
/// significant bit.
fn count_bits(cx: &mut Preparation<'_, impl Constants>, call: &iapyx_syntax::ast::Call) -> Value {
    const CONTROL: &str = "`$countbits` requires a control bit: '0, '1, 'x or 'z";
    let Some(list) = call.args() else {
        return invalid(cx.scope, call.syntax(), COUNTBITS_ARGUMENTS);
    };
    let arguments: Vec<_> = list.args().collect();
    let Some((value, controls)) = arguments.split_first() else {
        return invalid(cx.scope, call.syntax(), COUNTBITS_ARGUMENTS);
    };
    if controls.is_empty() {
        return invalid(cx.scope, call.syntax(), COUNTBITS_ARGUMENTS);
    }
    // The comma of `(V, '1,)` is an omitted argument the list holds as a
    // token alone.
    if list.has_trailing_comma() || arguments.iter().any(iapyx_syntax::ast::Arg::is_empty) {
        return invalid(
            cx.scope,
            call.syntax(),
            "`$countbits` takes no empty argument",
        );
    }
    for argument in &arguments {
        if argument.name().is_some() {
            return unsupported(
                cx.scope,
                argument.syntax(),
                "a named argument to `$countbits`",
            );
        }
    }
    let expression = value.expr();
    let (at, value) = match &expression {
        Some(Expr::Node(kind)) => (kind.syntax(), cx.operand(kind.syntax())),
        Some(Expr::Str(token)) => (
            value.syntax(),
            Value::Int(
                packed_string(&read_string(cx.scope, value.syntax(), token)),
                Sign::Unsigned,
            ),
        ),
        _ => {
            return invalid(
                cx.scope,
                value.syntax(),
                "`$countbits` requires a bit-stream expression",
            )
        }
    };
    let bits = match value {
        Value::Int(bits, _) => bits,
        Value::Error => return Value::Error,
        Value::Array { .. } if is_fixed_bit_stream(&value) => {
            return unsupported(cx.scope, at, "`$countbits` of an unpacked value");
        }
        Value::Str(_) => return invalid(cx.scope, at, &string_operand("countbits")),
        Value::Real(_) | Value::Type(_) | Value::Array { .. } => {
            return invalid(
                cx.scope,
                at,
                "`$countbits` requires a bit-stream expression",
            );
        }
    };
    let mut wanted = Vec::with_capacity(controls.len());
    for control in controls {
        // A string literal is a packed constant, read by its low bit
        // whether or not it is parenthesized.
        let expression = control.expr();
        let (at, value) = match &expression {
            Some(Expr::Node(kind)) => (kind.syntax(), cx.operand(kind.syntax())),
            Some(Expr::Str(token)) => (
                control.syntax(),
                Value::Int(
                    packed_string(&read_string(cx.scope, control.syntax(), token)),
                    Sign::Unsigned,
                ),
            ),
            _ => return invalid(cx.scope, control.syntax(), CONTROL),
        };
        match value {
            Value::Int(bits, _) => match control_bit(&bits) {
                Some(bit) => wanted.push(bit),
                None => return invalid(cx.scope, at, CONTROL),
            },
            Value::Error => return Value::Error,
            _ => return invalid(cx.scope, at, CONTROL),
        }
    }
    Value::Int(
        Vec4::from_u64(32, u64::from(count_matching_bits(&bits, &wanted))),
        Sign::Signed,
    )
}

/// `$signed(x)` and `$unsigned(x)`: the bits of `x`, read at the width of
/// `x` and with that signedness (IEEE 1364-2005 §5.5.2; IEEE 1800-2017
/// §11.7). A string literal is the unsigned constant it stands for (IEEE
/// 1364-2005 §2.6.1).
///
/// The result has the type of `x` with that signedness (IEEE 1800-2017
/// §11.7), so it is two-state when `x` has a two-state type and holds no `x`
/// or `z`.
fn sign_function(
    cx: &mut Preparation<'_, impl Constants>,
    callee: &iapyx_syntax::ast::PathExpr,
    call: &iapyx_syntax::ast::Call,
    name: &str,
) -> (Value, State) {
    let mut argument_type_is_two_state = false;
    let value = sign_value(cx, callee, call, name, &mut argument_type_is_two_state);
    let state = State::of_type(argument_type_is_two_state, &value);
    (value, state)
}

fn sign_value(
    cx: &mut Preparation<'_, impl Constants>,
    callee: &iapyx_syntax::ast::PathExpr,
    call: &iapyx_syntax::ast::Call,
    name: &str,
    argument_type_is_two_state: &mut bool,
) -> Value {
    // A system function is called by a bare identifier and takes no `with`
    // clause.
    let written = callee.syntax();
    if written
        .descendant_tokens()
        .filter(|token| !token.is_trivia())
        .nth(1)
        .is_some()
    {
        return invalid(
            cx.scope,
            written,
            &format!("`{name}` requires a bare system function identifier"),
        );
    }
    if let Some(clause) = call.syntax().child_node(WITH_CLAUSE) {
        return invalid(
            cx.scope,
            &clause,
            &format!("`{name}` does not accept a `with` clause"),
        );
    }
    let sign = if name == "$signed" {
        Sign::Signed
    } else {
        Sign::Unsigned
    };
    let argument = call.args().and_then(|list| {
        let trailing = list.has_trailing_comma();
        let mut arguments = list.args();
        match (arguments.next(), arguments.next(), trailing) {
            (Some(argument), None, false) if !argument.is_empty() => Some(argument),
            _ => None,
        }
    });
    let Some(argument) = argument else {
        return invalid(
            cx.scope,
            call.syntax(),
            &format!("`{name}` takes one argument"),
        );
    };
    if argument.name().is_some() {
        return invalid(
            cx.scope,
            argument.syntax(),
            &format!("`{name}` takes no named argument"),
        );
    }
    let Some(expression) = argument.expr() else {
        return invalid(
            cx.scope,
            argument.syntax(),
            &format!("`{name}` requires an integral argument"),
        );
    };
    let literal = string_literal(&expression);
    let (at, value) = match expression.node() {
        Some(node) => {
            let (value, state) = eval_typed(prepare_expr(cx, node, true));
            *argument_type_is_two_state = state.of_type;
            (node.clone(), value)
        }
        None => match &literal {
            Some(token) => (
                call.syntax().clone(),
                Value::Int(
                    packed_string(&read_string(cx.scope, call.syntax(), token)),
                    Sign::Unsigned,
                ),
            ),
            None => {
                return unsupported(
                    cx.scope,
                    call.syntax(),
                    "a lone token in a constant expression",
                )
            }
        },
    };
    match value {
        Value::Int(bits, _) => Value::Int(bits, sign),
        // A string literal in its parentheses reaches here as the string.
        Value::Str(bytes) if literal.is_some() => Value::Int(packed_string(&bytes), sign),
        Value::Error => Value::Error,
        // A string parameter, a real, a type parameter or an unpacked array.
        value => invalid(
            cx.scope,
            &at,
            &format!(
                "`{name}` requires an integral argument, and this is {}",
                kind(&value)
            ),
        ),
    }
}

/// A call, with the state of the type its result has where the evaluator
/// reads it: a system function has the type the typing layer gives it, and
/// a call of a constant function the state of the function's return type
/// when the scope read it. A result that holds an unknown bit counts as
/// four-state, as any operand does.
fn call(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    let call = iapyx_syntax::ast::Call::from_syntax(node.clone());
    let Some(callee) = call.callee() else {
        return (Value::Error, State::FOUR_STATE);
    };
    let Some(name) = callee.name() else {
        return (Value::Error, State::FOUR_STATE);
    };
    if !callee.is_system() {
        let names: Vec<_> = callee.syntax().child_nodes(PATH_NAME).collect();
        if names.len() != 1 {
            return joined_name(cx.scope, callee.syntax(), &names, Some(&call));
        }
        let Called {
            value, two_state, ..
        } = if cx.want_value {
            cx.scope.constant_function(node, &call, name)
        } else {
            cx.scope.constant_function_type(node, &call, name)
        };
        return (
            value.clone(),
            State::of_type(two_state.unwrap_or(false), &value),
        );
    }
    if matches!(name, "$signed" | "$unsigned") {
        return sign_function(cx, &callee, &call, name);
    }
    let value = system_call(cx, node, &call, &callee, name);
    let two_state = name
        .strip_prefix('$')
        .and_then(crate::typing::system::constant_result_type)
        .is_some_and(|ty| ty.is_two_state());
    (value.clone(), State::of_type(two_state, &value))
}

/// A call of a system function in a constant expression: `$bits`, `$clog2`
/// (IEEE 1800-2017 §20.6, §20.8), the bit-vector queries (§20.9), the
/// mathematical functions (§20.8), the array query functions (§20.7) and
/// `$itor`, `$rtoi`, `$bitstoreal` and `$realtobits` (§20.4). Any other is
/// reported where it stands.
fn system_call(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    call: &iapyx_syntax::ast::Call,
    callee: &iapyx_syntax::ast::PathExpr,
    name: &str,
) -> Value {
    let query = name.strip_prefix('$').and_then(BitQuery::from_name);
    if query.is_some() || name == "$countbits" {
        if let Err(diagnostic) = BitQuery::validate_call(callee, Some(call), name) {
            cx.scope.report_range(diagnostic.range, diagnostic.message);
            return Value::Error;
        }
        return match query {
            Some(query) => bit_query(cx, call, name, query),
            None => count_bits(cx, call),
        };
    }
    let bare = &name[1..];
    let math = math_arguments(bare);
    if math.is_some() || matches!(bare, "itor" | "rtoi" | "bitstoreal" | "realtobits") {
        if let Err(diagnostic) = BitQuery::validate_bare(callee, Some(call), name) {
            cx.scope.report_range(diagnostic.range, diagnostic.message);
            return Value::Error;
        }
    }
    if let Some(expected) = math {
        return math_function(cx, call, name, expected);
    }
    if is_array_query(bare) {
        return array_query(cx, node, call, callee, name);
    }
    if matches!(bare, "itor" | "rtoi" | "bitstoreal" | "realtobits") {
        return conversion(cx, call, name);
    }
    let arguments = match arguments_of(cx.scope, call, name, 1) {
        Ok(arguments) => arguments,
        Err(value) => return value,
    };
    let [argument] = arguments.as_slice() else {
        unreachable!("one argument")
    };
    // A data type written as the one argument gives `$bits` the bits of
    // the type (IEEE 1800 §20.6.2).
    if let Some(written) = argument.syntax().child_node(DATA_TYPE) {
        if let Err(diagnostic) = BitQuery::validate_bare(callee, Some(call), name) {
            cx.scope.report_range(diagnostic.range, diagnostic.message);
            return Value::Error;
        }
        return match param::data_type(cx.scope, &written) {
            Value::Type(ty) if name == "$bits" => bits_of_type(cx.scope, &written, &ty),
            Value::Error => Value::Error,
            _ => unsupported(cx.scope, node, &format!("`{name}` of a data type")),
        };
    }
    let Some(argument) = argument.expr() else {
        return unsupported(cx.scope, node, &format!("`{name}` needs an expression"));
    };
    // The argument's node, where an error in its value is reported, and its
    // value. A node is evaluated as before. A string literal is a lone
    // token, the string it writes; any other lone token is reported.
    let literal = string_literal(&argument);
    let (argument, value) = match argument.node() {
        Some(argument) => {
            if name == "$bits" {
                if let Some(bits) = cx.scope.operand_bits(argument) {
                    return match bits {
                        Ok(width) => Value::integer(i128::from(width)),
                        Err(diagnostic) => {
                            cx.scope.report_range(diagnostic.range, diagnostic.message);
                            Value::Error
                        }
                    };
                }
            }
            (argument, cx.operand(argument))
        }
        None => match &literal {
            Some(token) => (node, Value::Str(read_string(cx.scope, node, token))),
            None => return unsupported(cx.scope, node, "a lone token in a constant expression"),
        },
    };
    // `$bits` and `$clog2` read a string literal as the unsigned constant
    // it stands for (see `string_constant`); that constant is always
    // integral, so nothing is reported at it and the call stands for it. A
    // parameter of the string type is not a literal and is reported below,
    // as before.
    let value = match value {
        Value::Str(bytes) if literal.is_some() && matches!(name, "$bits" | "$clog2") => {
            string_constant(bytes)
        }
        value => value,
    };
    match value {
        Value::Error => Value::Error,
        _ if name == "$clog2" => match value {
            Value::Int(bits, _) => match clog2_of(&bits) {
                Some(logarithm) => Value::integer(logarithm),
                None => Value::Int(Vec4::unknown(32), Sign::Signed),
            },
            // A real is rounded to an integer first, and the bits of that
            // integer are counted at any magnitude, not through a 128-bit
            // integer: a finite real rounds to less than 2^1024. A real
            // above -0.5 rounds to a nonnegative integer.
            Value::Real(real) if real.is_finite() && real > -0.5 => {
                match clog2_of(&Vec4::from_real(1024, real, false)) {
                    Some(logarithm) => Value::integer(logarithm),
                    None => Value::Int(Vec4::unknown(32), Sign::Signed),
                }
            }
            // The standard sets no value for a negative argument (IEEE
            // 1364-2005 §17.11): 0. A NaN or an infinity names no integer
            // to count: `x`, as Icarus Verilog 13.0 prints it; Verilator
            // 5.054 prints 0.
            Value::Real(real) if real.is_finite() => Value::integer(0),
            Value::Real(_) => Value::Int(Vec4::unknown(32), Sign::Signed),
            _ => unsupported(cx.scope, argument, "`$clog2` of a nonnumeric value"),
        },
        _ if name == "$bits" => match value {
            Value::Int(bits, _) => Value::integer(i128::from(bits.width())),
            // Of a data type, the bits that represent it; the argument
            // shall be of a bit-stream type (IEEE 1800 §20.6.2).
            Value::Type(ty) => bits_of_type(cx.scope, argument, &ty),
            _ => unsupported(
                cx.scope,
                argument,
                "`$bits` of an expression whose type is not known yet",
            ),
        },
        _ => unsupported(cx.scope, node, &format!("the system function `{name}`")),
    }
}

/// `$bits` of a data type: the bits that represent it. The type shall be
/// of a bit-stream type (IEEE 1800 §20.6.2).
fn bits_of_type(cx: &mut impl Constants, at: &SyntaxNode, ty: &crate::design::Type) -> Value {
    match ty.width() {
        Some(bits) => Value::integer(i128::from(bits)),
        None => {
            cx.report(
                at,
                "`$bits` of a type that is not a bit-stream type".to_owned(),
            );
            Value::Error
        }
    }
}

/// What an argument is when a system function needs a number, in the words
/// of the typing layer.
const NUMERIC: &str = "needs an integral or a real argument";
const INTEGRAL: &str = "needs an integral argument";

/// The arguments of a call that takes exactly `count` of them, none named
/// and none omitted; an error of the design at the call, or at the named
/// argument, otherwise.
fn arguments_of(
    cx: &mut impl Constants,
    call: &iapyx_syntax::ast::Call,
    name: &str,
    count: usize,
) -> Result<Vec<Arg>, Value> {
    let takes = || {
        let count = match count {
            0 => "no arguments".to_owned(),
            1 => "one argument".to_owned(),
            2 => "two arguments".to_owned(),
            count => format!("{count} arguments"),
        };
        format!("`{name}` takes {count}")
    };
    let Some(list) = call.args() else {
        return Err(invalid(cx, call.syntax(), &takes()));
    };
    let arguments: Vec<Arg> = list.args().collect();
    if list.has_trailing_comma() || arguments.len() != count || arguments.iter().any(Arg::is_empty)
    {
        return Err(invalid(cx, call.syntax(), &takes()));
    }
    if let Some(named) = arguments.iter().find(|argument| argument.name().is_some()) {
        return Err(invalid(
            cx,
            named.syntax(),
            &format!("`{name}` takes no named argument"),
        ));
    }
    Ok(arguments)
}

/// The node an argument's expression stands for and its value: a string
/// literal stands alone, as the string it writes. `None` for an argument
/// that is no expression, a data type among them.
fn argument_value(
    cx: &mut Preparation<'_, impl Constants>,
    argument: &Arg,
) -> Option<(SyntaxNode, Value)> {
    let expression = argument.expr()?;
    match expression.node() {
        Some(node) => Some((node.clone(), cx.operand(node))),
        None => match expression.string() {
            Some(token) => Some((
                argument.syntax().clone(),
                Value::Str(read_string(cx.scope, argument.syntax(), token)),
            )),
            None => Some((
                argument.syntax().clone(),
                unsupported(
                    cx.scope,
                    argument.syntax(),
                    "a lone token in a constant expression",
                ),
            )),
        },
    }
}

/// The real an integral value reads as where a constant expression makes
/// it one: by its sign, an `x` or a `z` bit of it reading 0, as Icarus
/// Verilog 13.0 and Verilator 5.054 read it (`$ln(8'hx1)` is the logarithm
/// of 1, and `8'hx1 + 0.5` is 1.5). A real parameter and a cast to `real`
/// read an integral value the same way.
fn real_of_bits(bits: &Vec4, sign: Sign) -> f64 {
    if bits.is_two_state() {
        crate::typing::value::real_of_bits(bits, sign)
    } else {
        crate::typing::value::real_of_bits(&crate::typing::value::collapse_unknown(bits), sign)
    }
}

/// The real a value reads as where a constant expression makes it one: an
/// integral value as [`real_of_bits`] reads it, as a system function, a
/// real operator and a real conditional do; a real as it is; and a string
/// by its bytes, the unsigned constant it stands for (IEEE 1364-2005
/// §2.6.1), rounded once from the whole magnitude. A real parameter and a
/// cast to `real` use this same conversion. `None` for a value that is no
/// number.
pub(super) fn real_of(value: &Value) -> Option<f64> {
    match value {
        Value::Int(bits, sign) => Some(real_of_bits(bits, *sign)),
        Value::Real(real) => Some(*real),
        Value::Str(bytes) => Some(real_of_bits(&packed_string(bytes), Sign::Unsigned)),
        Value::Type(_) | Value::Array { .. } | Value::Error => None,
    }
}

/// A mathematical function: the real it gives of its arguments, each read
/// as a real (IEEE 1364-2005 §17.11; IEEE 1800-2017 §20.8). It takes
/// `expected` arguments, one or two.
fn math_function(
    cx: &mut Preparation<'_, impl Constants>,
    call: &iapyx_syntax::ast::Call,
    name: &str,
    expected: usize,
) -> Value {
    let arguments = match arguments_of(cx.scope, call, name, expected) {
        Ok(arguments) => arguments,
        Err(value) => return value,
    };
    let mut numbers = [0.0f64; 2];
    for (number, argument) in numbers.iter_mut().zip(&arguments) {
        let Some((at, value)) = argument_value(cx, argument) else {
            return invalid(
                cx.scope,
                argument.syntax(),
                &format!("`{name}` {NUMERIC}, and this is a type"),
            );
        };
        match real_of(&value) {
            Some(real) => *number = real,
            None if matches!(value, Value::Error) => return Value::Error,
            None => {
                return invalid(
                    cx.scope,
                    &at,
                    &format!("`{name}` {NUMERIC}, and this is {}", kind(&value)),
                )
            }
        }
    }
    Value::Real(math_value(&name[1..], numbers[0], numbers[1]))
}

/// `$itor`, `$rtoi`, `$realtobits` and `$bitstoreal` (IEEE 1364-2005
/// §17.4; IEEE 1800-2017 §20.4), each of one argument. `$itor` gives a
/// real of an integral value, and of a real argument the integer it rounds
/// to, away from zero at a half (§4.8.2), as Icarus Verilog 13.0 reads it.
/// `$rtoi` truncates a real toward zero into a 32-bit `integer`. It extends
/// a narrower integral argument according to its signedness and keeps the
/// low 32 bits of a wider one. `$realtobits` gives the 64 bits of the real
/// its argument reads as, and `$bitstoreal` the real of the low 64 bits of
/// an integral argument.
fn conversion(
    cx: &mut Preparation<'_, impl Constants>,
    call: &iapyx_syntax::ast::Call,
    name: &str,
) -> Value {
    let arguments = match arguments_of(cx.scope, call, name, 1) {
        Ok(arguments) => arguments,
        Err(value) => return value,
    };
    let [argument] = arguments.as_slice() else {
        unreachable!("one argument")
    };
    let bare = &name[1..];
    let need = if bare == "bitstoreal" {
        INTEGRAL
    } else {
        NUMERIC
    };
    let Some((at, value)) = argument_value(cx, argument) else {
        return invalid(
            cx.scope,
            argument.syntax(),
            &format!("`{name}` {need}, and this is a type"),
        );
    };
    let bits_of =
        |real: f64| Value::Int(Vec4::from_u128(64, real.to_bits() as u128), Sign::Unsigned);
    match value {
        Value::Error => Value::Error,
        Value::Real(real) => match bare {
            "itor" => Value::Real(real.round()),
            "rtoi" => Value::Int(rtoi(real), Sign::Signed),
            "realtobits" => bits_of(real),
            _ => invalid(
                cx.scope,
                &at,
                &format!("`{name}` {INTEGRAL}, and this is a real"),
            ),
        },
        Value::Int(bits, sign) => match bare {
            "itor" => Value::Real(real_of_bits(&bits, sign)),
            "rtoi" => Value::Int(rtoi_integral(&bits, sign), Sign::Signed),
            "realtobits" => bits_of(real_of_bits(&bits, sign)),
            _ => Value::Real(bitstoreal(&bits)),
        },
        Value::Str(bytes) => {
            let constant = packed_string(&bytes);
            match bare {
                "itor" => Value::Real(real_of_bits(&constant, Sign::Unsigned)),
                "rtoi" => Value::Int(rtoi_integral(&constant, Sign::Unsigned), Sign::Signed),
                "realtobits" => bits_of(real_of_bits(&constant, Sign::Unsigned)),
                _ => Value::Real(bitstoreal(&constant)),
            }
        }
        other => invalid(
            cx.scope,
            &at,
            &format!("`{name}` {need}, and this is {}", kind(&other)),
        ),
    }
}

/// `$size`, `$left`, `$right`, `$high`, `$low`, `$increment`, `$dimensions`
/// and `$unpacked_dimensions`: a dimension of the declared type of the
/// first argument, an `int` (IEEE 1800-2017 §20.7). The argument is read by
/// its declared type when it is a parameter's name, by the type itself
/// when it is a data type or a type parameter, and by its value otherwise.
/// Dimension 1
/// is the outermost, and a second argument names another dimension; it
/// shall be a positive constant within the type's dimensions, which
/// Verilator 5.054 answers as it does dimension 1.
fn array_query(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    call: &iapyx_syntax::ast::Call,
    callee: &iapyx_syntax::ast::PathExpr,
    name: &str,
) -> Value {
    let bare = &name[1..];
    if let Err(diagnostic) = BitQuery::validate_call(callee, Some(call), name) {
        cx.scope.report_range(diagnostic.range, diagnostic.message);
        return Value::Error;
    }
    let takes = || format!("`{name}` takes one or two arguments");
    let Some(list) = call.args() else {
        return invalid(cx.scope, node, &takes());
    };
    let arguments: Vec<Arg> = list.args().collect();
    let [value, rest @ ..] = arguments.as_slice() else {
        return invalid(cx.scope, node, &takes());
    };
    if rest.len() > 1 || list.has_trailing_comma() || arguments.iter().any(Arg::is_empty) {
        return invalid(cx.scope, node, &takes());
    }
    if let Some(named) = arguments.iter().find(|argument| argument.name().is_some()) {
        return invalid(
            cx.scope,
            named.syntax(),
            &format!("`{name}` takes no named argument"),
        );
    }
    if !rest.is_empty() && matches!(bare, "dimensions" | "unpacked_dimensions") {
        return invalid(
            cx.scope,
            node,
            &format!("`{name}` takes one argument, no dimension number"),
        );
    }
    let Some(found) = queried_dimensions(cx, value) else {
        return Value::Error;
    };
    let dimensions: Vec<Dimension> = found
        .ranges
        .iter()
        .map(|&(left, right)| Dimension::Fixed(Range::new(left, right)))
        .collect();
    let number = match rest {
        [] => None,
        [argument] => {
            let Some((at, number)) = argument_value(cx, argument) else {
                return invalid(
                    cx.scope,
                    argument.syntax(),
                    "the dimension shall be a positive constant",
                );
            };
            // In an untaken arm, an integral argument that reads a
            // function's result may be only the shape of that value. The
            // query's type does not depend on which dimension it reads, and
            // any other dimension is checked as in a taken arm.
            if !cx.want_value
                && matches!(number, Value::Int(..))
                && std::iter::once(at.clone())
                    .chain(at.descendants())
                    .any(|inner| {
                        inner.kind() == CALL
                            && iapyx_syntax::ast::Call::from_syntax(inner)
                                .callee()
                                .is_some_and(|callee| !callee.is_system())
                    })
            {
                return Value::int32(0);
            }
            match number.to_i128() {
                Some(number) if number >= 1 => match usize::try_from(number) {
                    Ok(number) => Some(number),
                    Err(_) => {
                        return invalid(cx.scope, &at, "the dimension shall be a positive constant")
                    }
                },
                _ => return invalid(cx.scope, &at, "the dimension shall be a positive constant"),
            }
        }
        _ => unreachable!("at most two arguments"),
    };
    match query_dimensions(bare, &dimensions, found.unpacked, number) {
        ArrayQuery::Value(value) => Value::int32(value),
        ArrayQuery::NotConstant => invalid(
            cx.scope,
            value.syntax(),
            &format!("the size of a dimension asked of `{name}` is not constant"),
        ),
        ArrayQuery::Fewer { count } => invalid(
            cx.scope,
            value.syntax(),
            &format!(
                "`{name}` asks for dimension {} of {}",
                number.unwrap_or(1),
                match count {
                    0 => "a value with no dimension".to_owned(),
                    1 => "a value with 1 dimension".to_owned(),
                    count => format!("a value with {count} dimensions"),
                }
            ),
        ),
    }
}

/// The dimensions an array query reads of its first argument (IEEE
/// 1800-2017 §20.7): a data type's own, a name's declared type, and the
/// shape of another expression. A string's dimensions depend on its
/// value; fixed-size function results need only their return type.
fn queried_dimensions(
    cx: &mut Preparation<'_, impl Constants>,
    argument: &Arg,
) -> Option<Dimensions> {
    if let Some(written) = argument.syntax().child_node(DATA_TYPE) {
        return match param::data_type(cx.scope, &written) {
            Value::Type(ty) => Some(Dimensions::of_type(&ty)),
            _ => None,
        };
    }
    if let Some(literal) = argument.expr().as_ref().and_then(string_literal) {
        return Some(Dimensions::of_value(&string_constant(read_string(
            cx.scope,
            argument.syntax(),
            &literal,
        ))));
    }
    let (node, mut value) = argument_value(&mut cx.arm(false), argument)?;
    if cx.want_value && string_leaf(&value).is_some() {
        value = cx.operand(&node);
    }
    if matches!(value, Value::Error) {
        return None;
    }
    let declared = declared_dimensions(cx.scope, &node)
        .or_else(|| call_dimensions(cx, &node))
        .or_else(|| cast_dimensions(cx, &node));
    let dimensions = match declared {
        Some(mut dimensions) => {
            // A select of an array of strings reads the width of the
            // string it selects, not that of the first one the array
            // holds; the declared bounds of a fixed-size element stay.
            if let Some(string) = string_leaf(&value) {
                dimensions.ranges.truncate(dimensions.unpacked);
                dimensions
                    .ranges
                    .extend(Dimensions::of_value(string).ranges);
            }
            dimensions
        }
        None => Dimensions::of_value(&value),
    };
    Some(dimensions)
}

/// The declared dimensions of the return type of a call of a function, read
/// without running its body; `None` for any other expression.
fn call_dimensions(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
) -> Option<Dimensions> {
    let node = unwrapped(node);
    if node.kind() != CALL {
        return None;
    }
    let call = iapyx_syntax::ast::Call::from_syntax(node.clone());
    let callee = call.callee()?;
    if callee.is_system() || callee.segments().count() != 1 {
        return None;
    }
    let name = callee.name()?;
    // A call that reported an error gave `Value::Error` and never reaches
    // here, so reading its type again reports nothing a second time.
    cx.scope
        .constant_function_type(&node, &call, name)
        .dimensions
}

/// The dimensions of the type a cast to a named type gives its operand.
fn cast_dimensions(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
) -> Option<Dimensions> {
    let node = unwrapped(node);
    if node.kind() != CAST_EXPR {
        return None;
    }
    let type_text: String = node
        .children_with_tokens()
        .filter(|element| !element.is_trivia())
        .take_while(|element| element.kind() != APOSTROPHE)
        .map(|element| match element {
            SyntaxElement::Token(token) => token.text().to_owned(),
            SyntaxElement::Node(inner) => inner.text().to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    match cx.scope.lookup(type_text.trim()) {
        Some(Value::Type(ty)) => Some(Dimensions::of_type(&ty)),
        _ => None,
    }
}

/// The string a value holds, through the first elements of its arrays.
fn string_leaf(value: &Value) -> Option<&Value> {
    match value {
        Value::Str(_) => Some(value),
        Value::Array { elements, .. } => elements.first().and_then(string_leaf),
        _ => None,
    }
}

/// The declared dimensions of a name the expression stands for through its
/// parentheses, less the unpacked dimensions its selects consume; `None`
/// when it is not such a name or a select reaches into a packed part.
fn declared_dimensions(cx: &mut impl Constants, node: &SyntaxNode) -> Option<Dimensions> {
    let node = unwrapped(node);
    if node.kind() != PATH_EXPR {
        return None;
    }
    let mut names = node.child_nodes(PATH_NAME);
    if names.next().is_none() || names.next().is_some() {
        return None;
    }
    let selects = node.child_nodes(SELECT).count();
    let constant = cx.name(&node, node.child_node(SELECT).as_ref())?;
    if selects == 0 {
        return Some(constant.dimensions);
    }
    let mut dimensions = constant.dimensions;
    if !matches!(constant.value, Value::Array { .. }) || selects > dimensions.unpacked {
        return None;
    }
    dimensions.ranges.drain(..selects);
    dimensions.unpacked -= selects;
    Some(dimensions)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a constant expression reports, and nothing else.
    #[derive(Default)]
    struct Reports(Vec<String>);

    impl Constants for Reports {
        fn name(&mut self, _path: &SyntaxNode, _before: Option<&SyntaxNode>) -> Option<Constant> {
            None
        }

        fn has_value_name(&self, _name: &str) -> bool {
            false
        }

        fn report_range(&mut self, _range: iapyx_syntax::TextRange, message: String) {
            self.0.push(message);
        }
    }

    /// The lexer ends a decimal number's digits before a character that is
    /// not one of them, so a digit string that mixes another character with
    /// an `x` reaches the evaluator only when a number of another base is
    /// read as decimal: here the digits of `8'hax`, with the base `'d`.
    #[test]
    fn a_decimal_digit_string_that_mixes_another_character_with_an_x_is_rejected() {
        let node = iapyx_syntax::parse_systemverilog("module top; localparam P = 8'hax; endmodule")
            .syntax()
            .descendant(NUMBER)
            .expect("a number literal");
        let number = iapyx_syntax::ast::Number::from_syntax(node.clone());
        let mut cx = Reports::default();
        assert_eq!(based(&mut cx, &node, &number, "'d"), Value::Error);
        assert_eq!(
            cx.0,
            ["not supported yet in a constant expression: this based decimal literal"]
        );
    }
}
