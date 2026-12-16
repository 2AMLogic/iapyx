//! The constructs of IEEE 1800 that are not operators: calls, casts, the
//! `inside` operator, the streaming concatenation and the assignment
//! patterns, and how each reports what iapyx does not read yet.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::{ArrayDimension, DataType};
use crate::typing::evaluator::{checked_total, checked_width, Context, Evaluated, Evaluator, SELF};
use crate::typing::expr::{integral_bits, signs_together, wildcard_eq, Index};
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
        // Streaming an aggregate into another type is not read yet; it
        // would otherwise keep its aggregate value under the scalar type.
        if typed.ty.is_aggregate() {
            return self.unsupported(node.text_range(), "a cast of an unpacked array or struct");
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

    /// Integral set membership (IEEE 1800-2017 §11.4.13). Size the operands
    /// before evaluating them, including expressions inside a range.
    pub(crate) fn inside(&mut self, inside: &ast::InsideExpr, want: bool) -> Evaluated {
        let Some(operand) = inside.operand() else {
            return self.error(inside.syntax().text_range(), "`inside` has no operand");
        };
        let mut items = Vec::new();
        for item in inside.values() {
            if let Some(range) = ast::ValueRange::cast(item.clone()) {
                let mut bounds = range.bounds();
                let (Some(low), Some(high)) = (bounds.next(), bounds.next()) else {
                    return self.error(item.text_range(), "a range of `inside` is `[low:high]`");
                };
                items.push((low, Some(high)));
            } else {
                items.push((item, None));
            }
        }
        let mut width = 0;
        let mut sign = Sign::Signed;
        let members = items
            .iter()
            .flat_map(|(low, high)| std::iter::once(low).chain(high));
        for node in std::iter::once(&operand).chain(members) {
            let ty = self.value_of_node(node, SELF, false).ty;
            let Some(bits) = ty.bit_width() else {
                if ty == DataType::Error {
                    return Self::poison();
                }
                return self.error(
                    node.text_range(),
                    format!("an operand of `inside` shall be integral, and this is a {ty}"),
                );
            };
            width = width.max(bits);
            sign = signs_together(sign, ty.sign().unwrap_or_default());
        }
        if !want {
            return flag(None);
        }
        if let Err(message) = checked_width(width, "the comparison") {
            return self.error(inside.syntax().text_range(), message);
        }
        let at = Context {
            width: Some(width),
            sign: Some(sign),
            zero_replication: false,
        };
        let mut bits = |node: &SyntaxNode| {
            self.value_of_node(node, at, true)
                .value
                .as_ref()
                .and_then(integral_bits)
                .map(|bits| bits.resized(width, sign))
        };
        let Some(value) = bits(&operand) else {
            return Self::poison();
        };
        let mut result = Bit::Zero;
        for (low, high) in items {
            let Some(low) = bits(&low) else {
                return Self::poison();
            };
            let matched = if let Some(high) = high {
                let Some(high) = bits(&high) else {
                    return Self::poison();
                };
                match (value.ge(&low, sign), value.le(&high, sign)) {
                    (Bit::Zero, _) | (_, Bit::Zero) => Bit::Zero,
                    (Bit::One, Bit::One) => Bit::One,
                    _ => Bit::X,
                }
            } else {
                wildcard_eq(&value, &low)
            };
            result = bit_or(result, matched);
        }
        flag(Some(result))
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

    // ---- assignment patterns (IEEE 1800-2017 §10.9) ------------------------------

    /// An assignment pattern `'{ ... }`, typed by the target an
    /// assignment-like context gives it (IEEE 1800-2017 §10.9). A positional
    /// pattern gives a fixed-size unpacked array or an unpacked struct one
    /// value per element or member, in order, each converted to the type
    /// the declaration gives it. A pattern for a value of another type, and
    /// the other forms of pattern, are reported as unsupported where they
    /// are written.
    pub(crate) fn assign_pattern(
        &mut self,
        pattern: &ast::AssignPattern,
        target: Option<&DataType>,
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        let Some(target) = target.filter(|target| **target != DataType::Error) else {
            return self.unsupported(node.text_range(), "an assignment pattern");
        };
        match target {
            DataType::Array(array) => match array.dims.first() {
                Some(ArrayDimension::Fixed(range)) => {
                    let Some(count) = range.checked_len() else {
                        return self.error(node.text_range(), "the array has too many elements");
                    };
                    let element = array.element_type();
                    self.positional_pattern(
                        pattern,
                        target,
                        count,
                        std::iter::repeat(&element),
                        want,
                    )
                }
                Some(ArrayDimension::Dynamic) => self.unsupported(
                    node.text_range(),
                    "an assignment pattern for a dynamic array",
                ),
                Some(ArrayDimension::Queue { .. }) => {
                    self.unsupported(node.text_range(), "an assignment pattern for a queue")
                }
                Some(ArrayDimension::Any | ArrayDimension::Associative(_)) | None => self
                    .unsupported(
                        node.text_range(),
                        "an assignment pattern for an associative array",
                    ),
            },
            DataType::Struct(record) if record.union => {
                self.unsupported(node.text_range(), "an assignment pattern for a union")
            }
            DataType::Struct(record) if !record.packed => self.positional_pattern(
                pattern,
                target,
                record.members.len() as u128,
                record.members.iter().map(|member| &member.ty),
                want,
            ),
            other => self.unsupported(
                node.text_range(),
                format!("an assignment pattern for a value of type `{other}`"),
            ),
        }
    }

    fn positional_pattern<'a>(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        count: u128,
        parts: impl Iterator<Item = &'a DataType>,
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        let members = matches!(target, DataType::Struct(_));
        let items: Vec<ast::PatternItem> = pattern.items().collect();
        // A pattern of another form is reported before its count is read.
        for item in &items {
            if let Some(construct) = pattern_form(item) {
                return self.unsupported(item.syntax().text_range(), construct);
            }
        }
        if items.len() as u128 != count {
            let values = items.len();
            return self.error(
                node.text_range(),
                format!(
                    "the assignment pattern has {values} value{}, and `{target}` has {} {}",
                    if values == 1 { "" } else { "s" },
                    count,
                    if members { "members" } else { "elements" },
                ),
            );
        }
        if let Some(bits) = target.value_bits() {
            if let Err(message) = checked_total(bits, "the constant") {
                return self.error(node.text_range(), message);
            }
        }
        let mut values = Vec::new();
        for (item, part) in items.iter().zip(parts) {
            let value = self.pattern_value(item, part, want);
            if value.ty == DataType::Error {
                return value;
            }
            if let Some(value) = value.value {
                values.push(value);
            }
        }
        let values = want.then_some(values);
        Evaluated::new(
            target.clone(),
            if members {
                values.map(Value::Struct)
            } else {
                values.map(Value::Array)
            },
        )
    }

    /// One value of a positional assignment pattern, read in the type of
    /// the element or the member it is written for.
    fn pattern_value(&mut self, item: &ast::PatternItem, ty: &DataType, want: bool) -> Evaluated {
        let node = item.syntax();
        let Some(value) = item.value() else {
            return self.error(
                node.text_range(),
                "an element of an assignment pattern has no value",
            );
        };
        let ctx = Context::of_target(ty);
        let evaluated = match value {
            ast::Expr::Node(kind) => self.value_of_node(kind.syntax(), ctx, want),
            ast::Expr::Str(token) => self.string_literal(&token, ctx),
            ast::Expr::Token(token) => self.token(&token, ctx),
        };
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        // Check enum identity and real-to-string compatibility before
        // conversion erases the source type (§6.19.3, §6.16, §10.8).
        if (matches!(ty, DataType::Enum(_)) && evaluated.ty != *ty)
            || evaluated.incompatible_aggregate(ty, want)
            || (*ty == DataType::String && evaluated.ty.is_real())
        {
            return self.mismatch(node.text_range(), node.text(), &evaluated.ty, ty);
        }
        // A chandle, an event or a void takes only its own type, with or
        // without a value (IEEE 1800-2017 §6.14).
        if matches!(ty, DataType::Chandle | DataType::Event | DataType::Void)
            && !matches!(evaluated.ty, DataType::Named(_))
            && evaluated.ty != *ty
        {
            return self.mismatch(node.text_range(), node.text(), &evaluated.ty, ty);
        }
        if !want {
            return Evaluated::new(ty.clone(), None);
        }
        let Some(value) = evaluated.value else {
            return Self::poison();
        };
        let converted = value.convert_to(ty);
        if !converted.fits(ty) {
            return self.mismatch(node.text_range(), node.text(), &evaluated.ty, ty);
        }
        Evaluated::new(ty.clone(), Some(converted))
    }

    /// The error of a value that cannot take the type of the element of a
    /// pattern it is written for.
    fn mismatch(
        &mut self,
        range: TextRange,
        text: &str,
        value: &DataType,
        ty: &DataType,
    ) -> Evaluated {
        self.error(
            range,
            format!(
                "`{text}` is a value of type `{value}`, and this element of the assignment pattern has type `{ty}`"
            ),
        )
    }
}

/// The form of an element of an assignment pattern that is not a bare
/// value, when it is one: a key before a `:` or a `.name` on its own, a
/// `default`, a replication or a pattern of its own (IEEE 1800-2017 §10.9).
fn pattern_form(item: &ast::PatternItem) -> Option<&'static str> {
    let node = item.syntax();
    if node
        .children_with_tokens()
        .any(|element| matches!(element.kind(), SyntaxKind::COLON | SyntaxKind::DOT))
    {
        return Some(if item.is_default() {
            "a `default` value in an assignment pattern"
        } else {
            "an assignment pattern with keys"
        });
    }
    let value = item.value()?;
    let inner = value.node()?;
    match inner.kind() {
        SyntaxKind::ASSIGN_PATTERN => Some("a nested assignment pattern"),
        // A replicated concatenation has its own outer braces. The count
        // in a replicated pattern stands directly inside the pattern's braces.
        SyntaxKind::REPLICATION
            if !inner
                .children_with_tokens()
                .any(|child| child.kind() == SyntaxKind::LBRACE) =>
        {
            Some("a replication in an assignment pattern")
        }
        _ => None,
    }
}
