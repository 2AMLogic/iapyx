//! The constructs of IEEE 1800 that are not operators: calls, casts, the
//! `inside` operator and the streaming concatenation, and how each reports
//! what iapyx does not read yet.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::DataType;
use crate::typing::evaluator::{checked_width, Context, Evaluated, Evaluator, SELF};
use crate::typing::expr::{integral_bits, wildcard_eq, Index};
use crate::typing::scope::Binding;
use crate::typing::value::Value;

/// A one-bit result: the type of a comparison, a reduction or a logical
/// operator, unsigned and four-state.
pub(crate) fn flag(value: Option<Bit>) -> Evaluated {
    Evaluated::new(DataType::logic(), value.map(Value::from_bit))
}

/// The logical `or` of two bits, `x` when the first does not settle it.
pub(crate) fn bit_or(first: Bit, second: Bit) -> Bit {
    match (first, second) {
        (Bit::One, _) | (_, Bit::One) => Bit::One,
        (Bit::Zero, Bit::Zero) => Bit::Zero,
        _ => Bit::X,
    }
}

impl Evaluator<'_> {
    /// A call: of a system function, or of a function the scope knows.
    pub(crate) fn call(&mut self, call: &ast::Call, want: bool) -> Evaluated {
        let node = call.syntax();
        let Some(callee) = call.callee() else {
            return self.error(node.text_range(), "the call names nothing");
        };
        if callee.is_system() {
            let name = callee.name().unwrap_or_default().to_owned();
            let args = self.arguments(call);
            return self.system_function(&name, &args, node.text_range(), want);
        }
        let segments: Vec<String> = callee.segments().collect();
        let names: Vec<&str> = segments.iter().map(String::as_str).collect();
        if let Some(function) = self.scope.function(&names) {
            return self.call_function(call, &function, want);
        }
        match self.scope.lookup(&names) {
            Some(Binding::Value { ty, .. }) => self.error(
                node.text_range(),
                format!(
                    "`{}` is a value of type `{ty}`, not a function",
                    segments.join(".")
                ),
            ),
            Some(Binding::Type(ty)) => self.error(
                node.text_range(),
                format!("`{ty}` is a type: a cast is written `{ty}'(expression)`"),
            ),
            Some(Binding::Function(_)) => unreachable!("a function is called above"),
            None => {
                // A method call on a value, `s.len()`: the start of the
                // callee names a value, not a function.
                let prefix = (1..names.len()).rev().find_map(|len| {
                    self.scope
                        .lookup(&names[..len])
                        .filter(|binding| binding.ty().is_some())
                        .map(|_| names[..len].join("."))
                });
                match prefix {
                    Some(prefix) => {
                        self.unsupported(node.text_range(), format!("a method call on `{prefix}`"))
                    }
                    None => self.error(
                        node.text_range(),
                        format!(
                            "`{}` is not a function this scope knows",
                            segments.join(".")
                        ),
                    ),
                }
            }
        }
    }

    /// The arguments of a call, as written.
    pub(crate) fn arguments(&mut self, call: &ast::Call) -> Vec<ast::Arg> {
        call.args()
            .map(|args| args.args().collect())
            .unwrap_or_default()
    }

    /// Reads one argument of a call in a context.
    pub(crate) fn argument(&mut self, argument: &ast::Arg, ctx: Context, want: bool) -> Evaluated {
        match argument.expr() {
            Some(ast::Expr::Node(kind)) => self.eval(kind.syntax(), ctx, want),
            Some(ast::Expr::Str(token)) => self.string_literal(&token, ctx),
            Some(ast::Expr::Token(token)) => self.token(&token, ctx),
            None => self.unsupported(argument.syntax().text_range(), "an empty argument"),
        }
    }

    /// A cast `type'(expression)`: the operand is self-determined and its
    /// value is converted to the type (IEEE 1800-2017 §6.24; Table 11-21:
    /// `L(casting_type)`).
    pub(crate) fn cast(&mut self, cast: &ast::CastExpr, want: bool) -> Evaluated {
        let node = cast.syntax();
        let Some(expression) = cast.expression() else {
            return self.error(node.text_range(), "the cast has no operand");
        };
        let inner = ast::ParenExpr::cast(expression.clone())
            .and_then(|paren| paren.inner())
            .unwrap_or(expression);
        let typed = self.value_of_node(&inner, SELF, false);
        if typed.ty == DataType::Error {
            return Self::poison();
        }
        let cast_type = self.cast_type(node, &typed.ty);
        if cast_type == DataType::Error {
            return Self::poison();
        }
        if !cast_type.is_integral() && !cast_type.is_real() && cast_type != DataType::String {
            return self.error(
                node.text_range(),
                format!("a value cannot be cast to `{cast_type}`"),
            );
        }
        // The operand is self-determined, at the width of the cast's type: an
        // unbased literal fills it, as `32'('1)` is all ones.
        let at = Context {
            width: cast_type.bit_width(),
            sign: None,
            zero_replication: false,
        };
        let evaluated = self.value_of_node(&inner, at, want);
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        Evaluated::new(
            cast_type.clone(),
            evaluated.value.map(|value| value.convert_to(&cast_type)),
        )
    }

    /// `expression inside { ... }`: one bit, from a self-determined operand
    /// compared with every value and range of the list (IEEE 1800-2017
    /// §11.4.13).
    pub(crate) fn inside(&mut self, inside: &ast::InsideExpr, want: bool) -> Evaluated {
        let node = inside.syntax();
        let Some(operand) = inside.operand() else {
            return self.error(node.text_range(), "`inside` has no operand");
        };
        let evaluated = self.value_of_node(&operand, SELF, want);
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        if !evaluated.ty.is_integral() {
            return self.error(
                operand.text_range(),
                format!(
                    "the operand of `inside` shall be integral, and this is a {}",
                    evaluated.ty
                ),
            );
        }
        let bits = evaluated
            .value
            .as_ref()
            .filter(|_| want)
            .and_then(integral_bits);
        let sign = evaluated.ty.sign().unwrap_or_default();
        let at = Context {
            width: evaluated.ty.bit_width(),
            sign: Some(sign),
            zero_replication: false,
        };
        let mut result = Bit::Zero;
        for candidate in inside.values() {
            let bit = if candidate.kind() == SyntaxKind::VALUE_RANGE {
                let bounds: Vec<SyntaxNode> = ast::ValueRange::cast(candidate.clone())
                    .map(|range| range.bounds().collect())
                    .unwrap_or_default();
                match bounds.as_slice() {
                    [low, high] => {
                        let low = self.value_of_node(low, at, want);
                        let high = self.value_of_node(high, at, want);
                        if low.ty == DataType::Error || high.ty == DataType::Error {
                            return Self::poison();
                        }
                        let low = low.value.as_ref().and_then(integral_bits);
                        let high = high.value.as_ref().and_then(integral_bits);
                        match (&bits, low, high) {
                            (Some(bits), Some(low), Some(high))
                                if low.is_two_state() && high.is_two_state() =>
                            {
                                let low = bits.ge(&low, sign);
                                let high = bits.le(&high, sign);
                                match (low, high) {
                                    (Bit::Zero, _) | (_, Bit::Zero) => Bit::Zero,
                                    (Bit::One, Bit::One) => Bit::One,
                                    _ => Bit::X,
                                }
                            }
                            _ => Bit::X,
                        }
                    }
                    _ => {
                        return self.error(
                            candidate.text_range(),
                            "a range of `inside` is `[low:high]`",
                        );
                    }
                }
            } else {
                let candidate = self.value_of_node(&candidate, SELF, want);
                if candidate.ty == DataType::Error {
                    return Self::poison();
                }
                match (&bits, candidate.value.as_ref().and_then(integral_bits)) {
                    (Some(bits), Some(other)) => wildcard_eq(bits, &other),
                    _ => Bit::X,
                }
            };
            result = bit_or(result, bit);
        }
        flag(bits.map(|_| result))
    }

    /// A streaming concatenation `{<< [size] { ... }}` or `{>> [size] { ... }}`:
    /// every operand is self-determined and the width is their sum; `<<`
    /// reverses the order of the slices and `>>` keeps it (IEEE 1800-2017
    /// §11.4.14).
    pub(crate) fn streaming(&mut self, streaming: &ast::StreamConcat, want: bool) -> Evaluated {
        let node = streaming.syntax();
        let slice = match streaming.slice_size() {
            Some(size) => {
                let exprs: Vec<SyntaxNode> = ast::exprs(&size).collect();
                match exprs.first() {
                    Some(width) => match self.index(width) {
                        Index::Known { number, .. } if number > 0 && number <= u32::MAX as i128 => {
                            number as u32
                        }
                        Index::Known { number, .. } if number > 0 => {
                            return self.error(
                                size.text_range(),
                                format!(
                                    "the slice size of a streaming concatenation is {number}, which is too wide: the widest is {}",
                                    u32::MAX
                                ),
                            );
                        }
                        _ => {
                            return self.error(
                                size.text_range(),
                                "the slice size of a streaming concatenation shall be a positive constant",
                            );
                        }
                    },
                    None => {
                        return self.unsupported(
                            size.text_range(),
                            "a type as the slice size of a streaming concatenation",
                        );
                    }
                }
            }
            None => 1,
        };
        let mut stream = Vec4::zero(0);
        for expression in streaming.expressions() {
            if expression.kind() == SyntaxKind::WITH_CLAUSE {
                return self.unsupported(
                    expression.text_range(),
                    "a `with` clause of a streaming concatenation",
                );
            }
            let evaluated = self.value_of_node(&expression, SELF, want);
            if evaluated.ty == DataType::Error {
                return Self::poison();
            }
            let Some(width) = evaluated.ty.bit_width() else {
                return self.error(
                    expression.text_range(),
                    format!(
                        "an operand of a streaming concatenation shall be integral, and this is a {}",
                        evaluated.ty
                    ),
                );
            };
            let part = integral_bits(
                &evaluated
                    .value
                    .unwrap_or(Value::unknown(width, Sign::Unsigned)),
            )
            .unwrap_or_else(|| Vec4::unknown(width));
            stream = Vec4::concat(&[&stream, &part]);
        }
        let total = stream.width();
        let Ok(_) = checked_width(total, "the streaming concatenation") else {
            return self.error(node.text_range(), "the streaming concatenation is too wide");
        };
        // `>>` keeps the order of the slices, so the stream is the result. `<<`
        // takes slices from the right: the first is the least significant, and
        // the last, the most significant, is short when the width is not a
        // multiple of the slice size (IEEE 1800-2017 §11.4.14.1).
        let value = if streaming.operator() == Some(">>") {
            stream
        } else {
            let slices: Vec<Vec4> = (0..total.div_ceil(slice))
                .map(|index| {
                    let lsb = index * slice;
                    let msb = (lsb + slice - 1).min(total - 1);
                    stream.part_select(msb, lsb).expect("inside the stream")
                })
                .collect();
            let references: Vec<&Vec4> = slices.iter().collect();
            Vec4::concat(&references)
        };
        Evaluated::new(
            DataType::vector(total, Sign::Unsigned),
            want.then_some(Value::Int(value, Sign::Unsigned)),
        )
    }
}
