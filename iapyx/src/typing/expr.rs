//! The walk over an expression: every operator, by the rules of the module
//! [`crate::typing::evaluator`].

use iapyx_syntax::ast::{self, AstNode, ExprKind};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use iapyx_value::width::expression_sign;
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::{DataType, ElementType, Range, VectorType};
use crate::typing::evaluator::{checked_width, Context, Evaluated, Evaluator, Unwrapped, SELF};
use crate::typing::literal;
use crate::typing::scope::Binding;
use crate::typing::time::TimeUnit;
use crate::typing::value::Value;

/// How an operator reads its operands and what it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// `+ - * / %`: the operands take the context; a real operand makes a real.
    Arithmetic,
    /// `& | ^ ~^ ^~`: the operands take the context; a real is an error.
    Bitwise,
    /// `**`: the base takes the context, the exponent is self-determined.
    Power,
    /// `<< >> <<< >>>`: the value takes the context, the amount is self-determined.
    Shift,
    /// `< <= > >= == !=`: one bit; a real operand makes both real.
    Comparison,
    /// `=== !== ==? !=?`: one bit; the operands are integral.
    Equality,
    /// `&& || -> <->`: one bit; the operands are self-determined.
    Logical,
}

pub(crate) fn class_of(kind: SyntaxKind) -> Option<Class> {
    Some(match kind {
        SyntaxKind::PLUS
        | SyntaxKind::DASH
        | SyntaxKind::STAR
        | SyntaxKind::SLASH
        | SyntaxKind::PERCENT => Class::Arithmetic,
        SyntaxKind::AMP
        | SyntaxKind::PIPE
        | SyntaxKind::CARET
        | SyntaxKind::CARET_TILDE
        | SyntaxKind::TILDE_CARET => Class::Bitwise,
        SyntaxKind::POW => Class::Power,
        SyntaxKind::SHL | SyntaxKind::SHR | SyntaxKind::ASHL | SyntaxKind::ASHR => Class::Shift,
        SyntaxKind::LT
        | SyntaxKind::LE
        | SyntaxKind::GT
        | SyntaxKind::GE
        | SyntaxKind::EQ2
        | SyntaxKind::NE => Class::Comparison,
        SyntaxKind::EQ3 | SyntaxKind::NE3 | SyntaxKind::EQ_QUESTION | SyntaxKind::NE_QUESTION => {
            Class::Equality
        }
        SyntaxKind::AND2 | SyntaxKind::OR2 | SyntaxKind::ARROW | SyntaxKind::EQUIV => {
            Class::Logical
        }
        _ => return None,
    })
}

/// The signedness of an expression from its context-determined operands:
/// signed when every one is signed (IEEE 1364-2005 §5.5.1; IEEE 1800-2017
/// §11.6.3).
pub(crate) fn signs_together(first: Sign, second: Sign) -> Sign {
    expression_sign([first, second])
}

/// The bits of an operand: an integral value's, or a string's bytes.
pub(crate) fn integral_bits(value: &Value) -> Option<Vec4> {
    match value {
        Value::Int(bits, _) => Some(bits.clone()),
        Value::Str(text) => Some(Value::string_bits(text)),
        Value::Real(_) => None,
    }
}

/// The real of an operand: a real's, or an integral value's by its sign.
pub(crate) fn real_of(value: &Value) -> Option<f64> {
    value.as_real()
}

/// The truth of an operand (§5.1.4): `None` when an unknown bit decides it.
pub(crate) fn truth_of(value: &Value) -> Option<bool> {
    value.truth()
}

/// Wildcard equality `a ==? b`: an `x`, `z` or `?` bit of `b` matches any bit
/// of `a`; otherwise the bits compare, and an `x` or `z` bit of `a` against a
/// known bit of `b` leaves the result unknown (IEEE 1800-2017 §11.4.6).
pub(crate) fn wildcard_eq(a: &Vec4, b: &Vec4) -> Bit {
    let mut differs = false;
    let mut ambiguous = false;
    for i in 0..a.width().min(b.width()) {
        let (left, right) = (a.bit(i), b.bit(i));
        if right.is_unknown() || left == right {
            continue;
        }
        if left.is_unknown() {
            ambiguous = true;
        } else {
            differs = true;
        }
    }
    if differs {
        Bit::Zero
    } else if ambiguous {
        Bit::X
    } else {
        Bit::One
    }
}

/// An index a select reads: known, unknown, or not a constant.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Index {
    Known {
        number: i128,
        bits: Vec4,
        sign: Sign,
    },
    Unknown,
    Broken,
}

/// What a select takes from its base, once its bounds are read.
pub(crate) enum Selection {
    /// `[index]`: one bit, the index when it is known.
    Bit(Option<u32>),
    /// `[msb:lsb]`.
    Part { msb: u32, lsb: u32 },
    /// `[base+:len]` or `[base-:len]`: the base's bits when they are known.
    Indexed {
        base: Option<Vec4>,
        sign: Sign,
        ascending: bool,
        len: u32,
    },
}

impl Selection {
    /// The bits the select has.
    fn width(&self) -> u32 {
        match self {
            Selection::Bit(_) => 1,
            Selection::Part { msb, lsb } => msb - lsb + 1,
            Selection::Indexed { len, .. } => *len,
        }
    }

    /// The bits selected from `base`.
    pub(crate) fn of(&self, base: &Vec4) -> Vec4 {
        let unknown = Vec4::unknown(self.width());
        match self {
            Selection::Bit(None) => Vec4::unknown(1),
            Selection::Bit(Some(index)) => Vec4::filled(
                1,
                if *index < base.width() {
                    base.bit(*index)
                } else {
                    Bit::X
                },
            ),
            Selection::Part { msb, lsb } => base.part_select(*msb, *lsb).unwrap_or(unknown),
            Selection::Indexed {
                base: Some(index),
                sign,
                ascending,
                len,
            } => base.part_select_indexed(index, *sign, *len, *ascending),
            Selection::Indexed { .. } => unknown,
        }
    }
}

impl Evaluator<'_> {
    /// Types `node`, and evaluates it when `want` is set, in the `ctx` its
    /// context gives it. The depth is bounded: a deeper expression is
    /// reported, never allowed to overflow the stack.
    pub(crate) fn eval(&mut self, node: &SyntaxNode, ctx: Context, want: bool) -> Evaluated {
        let depth = self.spendings.depth.get();
        if depth >= self.options.max_depth {
            if self.spendings.depth_reported.replace(true) {
                return Self::poison();
            }
            return self.error(
                node.text_range(),
                format!(
                    "the expression nests deeper than {} levels",
                    self.options.max_depth
                ),
            );
        }
        self.spendings.depth.set(depth + 1);
        let result = match Evaluator::unwrap(node) {
            Unwrapped::Node(inner) => self.eval_node(&inner, ctx, want),
            Unwrapped::Token(token) => self.token(&token, ctx),
            Unwrapped::Empty(range) => self.error(range, "the expression is empty"),
        };
        self.spendings.depth.set(depth);
        result
    }

    fn eval_node(&mut self, node: &SyntaxNode, ctx: Context, want: bool) -> Evaluated {
        match ast::expr_kind(node.clone()) {
            Some(ExprKind::Number(number)) => self.number(&number, ctx),
            Some(ExprKind::Path(path)) if path.is_system() => {
                let name = path.name().unwrap_or_default().to_owned();
                self.system_function(&name, &[], path.syntax().text_range(), want)
            }
            Some(ExprKind::Path(path)) => self.path(&path, ctx, want),
            Some(ExprKind::Unary(unary)) => self.unary(&unary, ctx, want),
            Some(ExprKind::Binary(binary)) => self.binary(&binary, ctx, want),
            Some(ExprKind::Conditional(conditional)) => self.conditional(&conditional, ctx, want),
            Some(ExprKind::Concat(concat)) => {
                self.concat(concat.syntax(), ctx.zero_replication, want)
            }
            Some(ExprKind::Replication(replication)) => {
                self.replication(&replication, ctx.zero_replication, want)
            }
            Some(ExprKind::Call(call)) => self.call(&call, want),
            Some(ExprKind::Paren(paren)) => match paren.inner() {
                Some(inner) => self.eval(&inner, ctx, want),
                None => self.error(paren.syntax().text_range(), "the parentheses are empty"),
            },
            Some(ExprKind::MinTypMax(min_typ_max)) => self.min_typ_max(&min_typ_max, ctx, want),
            Some(ExprKind::Cast(cast)) => self.cast(&cast, want),
            Some(ExprKind::Inside(inside)) => self.inside(&inside, want),
            Some(ExprKind::Streaming(streaming)) => self.streaming(&streaming, want),
            Some(ExprKind::Macro(macro_item)) => self.unsupported(
                macro_item.syntax().text_range(),
                "a text macro in an expression",
            ),
            Some(other) => self.unsupported(
                other.syntax().text_range(),
                match other {
                    ExprKind::Pattern(_) => "an assignment pattern",
                    ExprKind::Matches(_) => "a `matches` expression",
                    ExprKind::Type(_) => "`type ( expression )` as an expression",
                    ExprKind::New(_) => "`new`",
                    ExprKind::Tagged(_) => "a tagged union expression",
                    ExprKind::Postfix(_) => "an increment or a decrement in an expression",
                    ExprKind::Dist(_) => "a `dist` expression",
                    ExprKind::Cycle(_) | ExprKind::FirstMatch(_) | ExprKind::Sequence(_) => {
                        "a sequence expression"
                    }
                    ExprKind::Property(_) | ExprKind::PropertyConditional(_) => {
                        "a property expression"
                    }
                    ExprKind::Predicate(_) => "a conditional predicate with `&&&`",
                    _ => "this expression",
                },
            ),
            None => self.unsupported(node.text_range(), "this expression"),
        }
    }

    /// An evaluated expression that may only be a value: a type used as one
    /// is an error.
    pub(crate) fn only_value(&mut self, evaluated: Evaluated, range: TextRange) -> Evaluated {
        if evaluated.is_type {
            self.error(range, format!("`{}` is a type, not a value", evaluated.ty))
        } else {
            evaluated
        }
    }

    /// Reads a node as a value: a type used where a value is needed is an
    /// error.
    pub(crate) fn value_of_node(
        &mut self,
        node: &SyntaxNode,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let evaluated = self.eval(node, ctx, want);
        self.only_value(evaluated, node.text_range())
    }

    /// Reads an operand: a node, or a string literal, which is a token.
    pub(crate) fn eval_element(
        &mut self,
        element: &SyntaxElement,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        match element {
            SyntaxElement::Node(node) => self.eval(node, ctx, want),
            SyntaxElement::Token(token) if token.kind() == SyntaxKind::STRING => {
                self.string_literal(token, ctx)
            }
            SyntaxElement::Token(token) => self.token(token, ctx),
        }
    }

    /// Reads an operand as a value: a type used where a value is needed is
    /// an error.
    pub(crate) fn value_of_element(
        &mut self,
        element: &SyntaxElement,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let evaluated = self.eval_element(element, ctx, want);
        self.only_value(evaluated, element.text_range())
    }

    /// The self-determined type of an operand, or [`DataType::Error`] after
    /// its own diagnostic.
    pub(crate) fn element_type(&mut self, element: &SyntaxElement) -> DataType {
        self.value_of_element(element, SELF, false).ty
    }

    /// An error with no diagnostic: a child already reported.
    pub(crate) fn poison() -> Evaluated {
        Evaluated::error()
    }

    /// Reads a constant index expression on its own.
    pub(crate) fn index(&mut self, node: &SyntaxNode) -> Index {
        self.index_element(&SyntaxElement::Node(node.clone()))
    }

    /// Reads a constant index expression on its own, from an operand.
    pub(crate) fn index_element(&mut self, node: &SyntaxElement) -> Index {
        self.index_element_for(node, true)
    }

    /// Reads an index that is only typed, not evaluated, when `want` is not
    /// set: a bit-select of a variable by a variable is typed without a value.
    pub(crate) fn index_for(&mut self, node: &SyntaxNode, want: bool) -> Index {
        self.index_element_for(&SyntaxElement::Node(node.clone()), want)
    }

    fn index_element_for(&mut self, node: &SyntaxElement, want: bool) -> Index {
        let evaluated = self.eval_element(node, SELF, want);
        if evaluated.ty == DataType::Error {
            return Index::Broken;
        }
        if !evaluated.ty.is_integral() {
            self.diags.error(
                node.text_range(),
                format!("`{}` is not an integer", evaluated.ty),
            );
            return Index::Broken;
        }
        let Some(value) = evaluated.value else {
            return if want { Index::Broken } else { Index::Unknown };
        };
        let Value::Int(bits, sign) = value else {
            return Index::Broken;
        };
        if !bits.is_two_state() {
            return Index::Unknown;
        }
        match bits.to_u128() {
            Some(number) => Index::Known {
                number: match sign {
                    Sign::Signed => {
                        let width = bits.width();
                        if width < 128 && number >> (width - 1) & 1 == 1 {
                            number as i128 - (1i128 << width)
                        } else {
                            number as i128
                        }
                    }
                    Sign::Unsigned => number as i128,
                },
                bits,
                sign,
            },
            None => {
                self.diags
                    .error(node.text_range(), "the number is too large for an index");
                Index::Broken
            }
        }
    }

    // ---- leaves ---------------------------------------------------------------

    pub(crate) fn token(&mut self, token: &SyntaxToken, ctx: Context) -> Evaluated {
        if token.kind() == SyntaxKind::STRING {
            return self.string_literal(token, ctx);
        }
        self.unsupported(
            token.text_range(),
            match token.kind() {
                SyntaxKind::KW_null => "`null`",
                SyntaxKind::DOLLAR => "`$` as an expression",
                _ => "this expression",
            },
        )
    }

    /// An integral leaf of `own_width` bits and `own_sign` read in `ctx`:
    /// extended to the context's width by the context's sign, or by its own
    /// when the context names none (§5.4.1, §5.4.2).
    fn integral(&mut self, bits: Vec4, own_width: u32, own_sign: Sign, ctx: Context) -> Evaluated {
        Evaluated::new(
            DataType::Vector(VectorType::of_width(own_width, own_sign)),
            Some(integral_leaf(bits, own_width, own_sign, ctx)),
        )
    }

    fn number(&mut self, number: &ast::Number, ctx: Context) -> Evaluated {
        let node = number.syntax();
        if node
            .first_token()
            .is_some_and(|token| token.kind() == SyntaxKind::UNBASED)
        {
            return self.unbased(node, ctx);
        }
        if number.is_time_literal() {
            return self.time_literal(number);
        }
        if number.is_real() {
            let text = node.first_token_text().unwrap_or_default();
            return match literal::real(text) {
                Some(real) => Evaluated::new(DataType::real(), Some(Value::Real(real))),
                None => self.error(node.text_range(), format!("`{text}` is not a real number")),
            };
        }
        let read = if number.is_based() {
            let base = number.base().unwrap_or_default();
            let signed = base.to_ascii_lowercase().contains('s');
            // The base token spells `'<s?><d|b|o|h>`: the `s` marks a signed literal.
            let radix = match base
                .chars()
                .find(|c| c.is_ascii_alphabetic() && !matches!(c, 's' | 'S'))
                .map(|c| c.to_ascii_lowercase())
            {
                Some('b') => 2,
                Some('o') => 8,
                Some('d') => 10,
                Some('h') => 16,
                _ => {
                    return self.error(node.text_range(), format!("`{base}` is not a number base"))
                }
            };
            let size = match number.size() {
                Some(text) => match text.parse::<u32>() {
                    Ok(size) => Some(size),
                    Err(_) => {
                        return self
                            .error(node.text_range(), format!("`{text}` is not a number size"));
                    }
                },
                None => None,
            };
            literal::based(size, radix, signed, number.digits().unwrap_or_default())
        } else {
            literal::decimal(node.first_token_text().unwrap_or_default())
        };
        match read {
            Ok(literal) => self.integral(literal.value, literal.width, literal.sign, ctx),
            Err(error) => self.error(node.text_range(), error.message()),
        }
    }

    /// An unbased unsized literal `'0`, `'1`, `'x` or `'z`: one bit by
    /// itself, and as wide as its context when it has one, every bit the
    /// literal's (IEEE 1800-2017 §5.7.1; Table 11-21).
    fn unbased(&mut self, node: &SyntaxNode, ctx: Context) -> Evaluated {
        let text = node.first_token_text().unwrap_or_default();
        let Some(bit) = text
            .chars()
            .next_back()
            .map(|c| c.to_ascii_lowercase())
            .and_then(iapyx_value::Bit::from_char)
        else {
            return self.error(
                node.text_range(),
                format!("`{text}` is not an unbased literal"),
            );
        };
        let width = ctx.width.unwrap_or(1).max(1);
        Evaluated::new(
            DataType::logic(),
            Some(Value::Int(Vec4::filled(width, bit), Sign::Unsigned)),
        )
    }

    /// A time literal `10ns`: a realtime, in the unit of the scope's scale of
    /// time and rounded to its precision (IEEE 1800-2017 §5.8).
    fn time_literal(&mut self, number: &ast::Number) -> Evaluated {
        let node = number.syntax();
        let Some(unit_text) = number.time_unit() else {
            return self.error(node.text_range(), "the time literal has no unit");
        };
        let Some(unit) = TimeUnit::from_name(unit_text) else {
            return self.error(
                node.text_range(),
                format!("`{unit_text}` is not a unit of time"),
            );
        };
        let text = node.first_token_text().unwrap_or_default();
        let Some(amount) = literal::real(text) else {
            return self.error(node.text_range(), format!("`{text}` is not a number"));
        };
        // A time literal is a realtime value in the unit of the scope, rounded
        // to its precision (IEEE 1800-2017 §5.8): `time` and integer targets
        // round it again when they take it.
        let value = self.time_scale().in_unit(amount, unit);
        Evaluated::new(DataType::realtime(), Some(Value::Real(value)))
    }

    pub(crate) fn string_literal(&mut self, token: &SyntaxToken, ctx: Context) -> Evaluated {
        let text = literal::string(token.text());
        let Ok(width) = checked_width(8 * text.len() as u32, "a string literal") else {
            return self.error(token.text_range(), "a string literal is too long");
        };
        let value = integral_leaf(Value::string_bits(&text), width, Sign::Unsigned, ctx);
        Evaluated::new(
            DataType::Vector(VectorType::of_width(width, Sign::Unsigned)),
            Some(value),
        )
    }

    /// A path: a name with its scope, its member selects and its bit, part
    /// and index selects.
    fn path(&mut self, path: &ast::PathExpr, ctx: Context, want: bool) -> Evaluated {
        let node = path.syntax();
        let segments: Vec<String> = path.segments().collect();
        let names: Vec<&str> = segments.iter().map(String::as_str).collect();
        let mut found = None;
        for len in (1..=names.len()).rev() {
            if let Some(binding) = self.scope.lookup(&names[..len]) {
                found = Some((len, binding));
                break;
            }
        }
        let Some((len, binding)) = found else {
            // A name in another scope, `top.u1.p` or `pkg::T`, is for name
            // resolution to find; the flat scopes here do not read it.
            return if self.scope.is_constant_function() {
                self.error(
                    node.text_range(),
                    "a constant function shall not read a hierarchical name",
                )
            } else if segments.len() > 1 {
                self.unsupported(node.text_range(), "a name in another scope")
            } else {
                self.error(
                    node.text_range(),
                    format!("`{}` is not a name this scope knows", segments[0]),
                )
            };
        };
        let is_type_binding = matches!(binding, Binding::Type(_));
        let (mut ty, mut value) = match binding {
            Binding::Type(ty) if len == names.len() => {
                return Evaluated {
                    ty,
                    value: None,
                    is_type: true,
                };
            }
            Binding::Type(ty) => {
                let [member] = &names[len..] else {
                    return self.error(
                        node.text_range(),
                        format!("`{}` is a type and has no members", ty),
                    );
                };
                let DataType::Enum(enumeration) = &ty else {
                    return self.error(
                        node.text_range(),
                        format!("the type `{ty}` has no member `{member}`"),
                    );
                };
                let Some(name) = enumeration.names.iter().find(|name| name.name == *member) else {
                    return self.error(
                        node.text_range(),
                        format!("`{member}` is not a name of the enum `{ty}`"),
                    );
                };
                let Some(number) = name.value else {
                    return self.error(
                        node.text_range(),
                        format!("the value of `{member}` is not known"),
                    );
                };
                let value = Value::Int(
                    Vec4::from_u128(enumeration.width(), number as u128),
                    enumeration.sign(),
                );
                (ty, Some(value))
            }
            Binding::Value { ty, value } => {
                if value.is_none() && want {
                    return self.error(
                        node.text_range(),
                        format!(
                            "`{}` is a variable: a constant expression may only read parameters, \
                             localparams, specparams, genvars and the members of enums",
                            names[..len].join(".")
                        ),
                    );
                }
                (ty, value)
            }
            Binding::Function(function) => {
                let name = function.name().unwrap_or_default().to_owned();
                return self.error(
                    node.text_range(),
                    format!("`{name}` names a function: call it with parentheses"),
                );
            }
        };
        // A type's member, as `state_t::A`, was read above; what follows
        // selects from it.
        let rest = if is_type_binding { len + 1 } else { len };
        for segment in &names[rest.min(names.len())..] {
            let Some(member) = ty.member(segment) else {
                // The methods of a string, an enum, a real or an array are
                // not read yet; a name after a value of such a type is one.
                return match ty {
                    DataType::String
                    | DataType::Enum(_)
                    | DataType::Real(_)
                    | DataType::Array(_)
                    | DataType::Chandle
                    | DataType::Event => self.unsupported(
                        member_range(node, segment),
                        format!("a method of a value of type `{ty}`"),
                    ),
                    _ => self.error(
                        node.text_range(),
                        format!("`{ty}` has no member `{segment}`"),
                    ),
                };
            };
            let member_type = member.ty.clone();
            let (offset, width) = (member.offset, member.ty.bit_width().unwrap_or(0));
            value = match value.take() {
                Some(Value::Int(bits, _)) if member_type.bit_width().is_some() => Some(Value::Int(
                    bits.part_select(offset + width - 1, offset)
                        .unwrap_or_else(|| Vec4::unknown(width)),
                    member_type.sign().unwrap_or(Sign::Unsigned),
                )),
                _ => None,
            };
            ty = member_type;
        }
        for select in path.selects() {
            let selected = self.select(&ty, value.clone(), &select, want);
            if selected.ty == DataType::Error {
                return selected;
            }
            ty = selected.ty;
            value = selected.value;
        }
        self.leaf(ty, value, ctx)
    }

    /// A leaf read in its context: an integral value is extended to the
    /// context's width by the context's sign, and a string becomes its bits
    /// when the context is integral.
    fn leaf(&mut self, ty: DataType, value: Option<Value>, ctx: Context) -> Evaluated {
        if ty == DataType::Error {
            return Self::poison();
        }
        let value = value.map(|value| match &value {
            Value::Int(bits, own) if ctx.width.is_some() => {
                let sign = ctx.sign.unwrap_or(*own);
                Value::Int(
                    bits.resized(ctx.width.unwrap_or(0).max(bits.width()), sign),
                    sign,
                )
            }
            Value::Str(text) if ctx.width.is_some() => integral_leaf(
                Value::string_bits(text),
                text.len() as u32 * 8,
                Sign::Unsigned,
                ctx,
            ),
            Value::Real(_) | Value::Str(_) => value,
            Value::Int(_, _) => value,
        });
        Evaluated::new(ty, value)
    }

    /// One select of a path: `[i]`, `[msb:lsb]`, `[base+:width]` or
    /// `[base-:width]` (IEEE 1364-2005 §5.2.1; IEEE 1800-2017 §11.5.1).
    fn select(
        &mut self,
        ty: &DataType,
        value: Option<Value>,
        select: &SyntaxNode,
        want: bool,
    ) -> Evaluated {
        match self.selection(ty, select, want) {
            Ok((selection, width)) => {
                let selected =
                    value
                        .filter(|value| matches!(value, Value::Int(_, _)))
                        .map(|value| {
                            Value::Int(
                                selection.of(value.bits().expect("an integral value")),
                                Sign::Unsigned,
                            )
                        });
                Evaluated::new(Self::selected_type(ty, width), selected)
            }
            Err(selected) => selected,
        }
    }

    /// What a select of a value of type `ty` takes: the selection, and the
    /// width it has. `Err` carries what an element of an array selects, or
    /// the error a select reports.
    pub(crate) fn selection(
        &mut self,
        ty: &DataType,
        select: &SyntaxNode,
        want: bool,
    ) -> Result<(Selection, u32), Evaluated> {
        let exprs: Vec<SyntaxNode> = ast::exprs(select).collect();
        let operator = select
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| {
                matches!(
                    token.kind(),
                    SyntaxKind::PLUS_COLON | SyntaxKind::DASH_COLON
                )
            })
            .map(|token| token.kind());
        if let Some(array) = ty.array() {
            if exprs.len() != 1 || operator.is_some() {
                return Err(self.error(
                    select.text_range(),
                    "an element of an array is selected by one index",
                ));
            }
            self.index_for(&exprs[0], want);
            if want {
                self.unsupported(select.text_range(), "an element of an array constant");
            }
            return Err(Evaluated::new(array.element_type(), None));
        }
        if ty.bit_width().is_none() {
            return Err(self.error(select.text_range(), format!("`{ty}` has no bits to select")));
        }
        let layout = PackedLayout::of(ty);
        let total = ty.bit_width().unwrap_or(0);
        // A select of an element past the end reads `x`: a window of the
        // element's width that no stored bit reaches.
        let past_end = |bits: u32| Selection::Part {
            msb: total.saturating_add(bits - 1),
            lsb: total,
        };
        let selection = match (exprs.as_slice(), operator) {
            ([index], None) => match self.index_for(index, want) {
                Index::Known { number, .. } if layout.is_plain() => {
                    Selection::Bit(u32::try_from(number).ok())
                }
                Index::Known { number, .. } => layout.window(number, number, total),
                Index::Unknown if layout.is_plain() => Selection::Bit(None),
                Index::Unknown => past_end(layout.element_width),
                Index::Broken => return Err(Self::poison()),
            },
            ([msb, lsb], None) => match (self.index(msb), self.index(lsb)) {
                (Index::Known { number: msb, .. }, Index::Known { number: lsb, .. }) => {
                    // The bounds run in the direction the dimension was declared.
                    let wrong_way = if layout.range.is_ascending() {
                        msb > lsb
                    } else {
                        msb < lsb
                    };
                    if wrong_way {
                        return Err(self.error(
                            select.text_range(),
                            "the left bound of a part-select is on the wrong side of its right bound for the declared direction",
                        ));
                    }
                    if msb.abs() > i64::MAX as i128 || lsb.abs() > i64::MAX as i128 {
                        return Err(self.error(
                            select.text_range(),
                            "the bound of a part-select is too large",
                        ));
                    }
                    if layout.is_plain() {
                        Selection::Part {
                            msb: msb as u32,
                            lsb: lsb as u32,
                        }
                    } else {
                        layout.window(msb, lsb, total)
                    }
                }
                (first, second) if first == Index::Broken || second == Index::Broken => {
                    return Err(Self::poison())
                }
                _ => {
                    return Err(self.error(
                        select.text_range(),
                        "the bounds of a part-select shall be constant",
                    ));
                }
            },
            ([base, len], Some(kind)) => {
                let width = match self.index(len) {
                    Index::Known { number, .. } if number > 0 => number as u32,
                    Index::Known { .. } => {
                        return Err(self.error(
                            select.text_range(),
                            "the width of an indexed part-select shall be positive",
                        ));
                    }
                    Index::Unknown => {
                        return Err(self.error(
                            select.text_range(),
                            "the width of an indexed part-select shall be constant",
                        ));
                    }
                    Index::Broken => return Err(Self::poison()),
                };
                let ascending = kind == SyntaxKind::PLUS_COLON;
                let known = if !want {
                    None
                } else {
                    match self.index(base) {
                        Index::Known {
                            bits, sign, number, ..
                        } => Some((bits, sign, Some(number))),
                        Index::Unknown => Some((Vec4::unknown(32), Sign::Unsigned, None)),
                        Index::Broken => return Err(Self::poison()),
                    }
                };
                if layout.is_plain() {
                    Selection::Indexed {
                        base: known.as_ref().map(|(bits, _, _)| bits.clone()),
                        sign: known.map_or(Sign::Unsigned, |(_, sign, _)| sign),
                        ascending,
                        len: width,
                    }
                } else {
                    // The elements are `len` of them from the base, up or down.
                    let elements = i128::from(width);
                    match known.and_then(|(_, _, number)| number) {
                        Some(base) if ascending => layout.window(base, base + elements - 1, total),
                        Some(base) => layout.window(base, base - elements + 1, total),
                        None => past_end(width.saturating_mul(layout.element_width)),
                    }
                }
            }
            _ => {
                return Err(self.error(
                    select.text_range(),
                    "a select is `[index]`, `[msb:lsb]`, `[base+:width]` or `[base-:width]`",
                ));
            }
        };
        let elements = match &selection {
            Selection::Indexed { len, .. } => *len,
            other => other.width(),
        };
        let Ok(width) = checked_width(elements, "the select") else {
            return Err(self.error(select.text_range(), "the select is too wide"));
        };
        Ok((selection, width))
    }

    /// The type of `width` bits selected from a value of type `ty`: whole
    /// elements of its first packed dimension, with the dimensions after it
    /// kept, unsigned (IEEE 1800-2017 §7.4.3, §11.5.1).
    pub(crate) fn selected_type(ty: &DataType, width: u32) -> DataType {
        let layout = PackedLayout::of(ty);
        let count = width / layout.element_width.max(1);
        let mut dims = Vec::new();
        if count > 1 {
            dims.push(Range::new(i128::from(count) - 1, 0));
        }
        dims.extend(layout.rest);
        DataType::Vector(VectorType {
            element: layout.element,
            sign: Sign::Unsigned,
            dims,
        })
    }
}

/// How the first packed dimension of an integral type is laid out in its
/// bits: the declared range, the element of one index, and what follows.
pub(crate) struct PackedLayout {
    range: Range,
    element: ElementType,
    rest: Vec<Range>,
    /// The bits one index of the first dimension selects.
    element_width: u32,
}

impl PackedLayout {
    pub(crate) fn of(ty: &DataType) -> Self {
        if let DataType::Vector(vector) = ty {
            if let Some((range, rest)) = vector.dims.split_first() {
                let inner = rest.iter().fold(vector.element.width(), |bits, dim| {
                    bits.saturating_mul(dim.width())
                });
                return Self {
                    range: *range,
                    element: vector.element,
                    rest: rest.to_vec(),
                    element_width: inner,
                };
            }
        }
        // A scalar, an integer atom, a packed struct or an enum is a vector
        // of bits `[width-1:0]`.
        Self {
            range: Range::new(i128::from(ty.bit_width().unwrap_or(1).max(1)) - 1, 0),
            element: ElementType::Logic,
            rest: Vec::new(),
            element_width: 1,
        }
    }

    /// Whether an index is the bit position: `[n-1:0]` of single bits.
    fn is_plain(&self) -> bool {
        self.element_width == 1 && self.range.right == 0 && !self.range.is_ascending()
    }

    /// The window of bits that the elements indexed `first` to `last` take,
    /// in the declared range: the position of an index is its distance from
    /// the right bound, counted from the least significant end of a
    /// descending range and from the most significant end of an ascending
    /// one. A window outside the value reads `x`.
    fn window(&self, first: i128, last: i128, total: u32) -> Selection {
        let slot = |index: i128| {
            let position = if self.range.is_ascending() {
                self.range.right - index
            } else {
                index - self.range.right
            };
            (0..i128::from(self.range.width()))
                .contains(&position)
                .then_some(position)
        };
        let bits = (first.abs_diff(last) as u32 + 1).saturating_mul(self.element_width);
        let width = i128::from(self.element_width);
        match (slot(first), slot(last)) {
            (Some(a), Some(b)) => {
                let (low, high) = (a.min(b), a.max(b));
                Selection::Part {
                    msb: ((high + 1) * width - 1) as u32,
                    lsb: (low * width) as u32,
                }
            }
            _ => Selection::Part {
                msb: total.saturating_add(bits - 1),
                lsb: total,
            },
        }
    }
}

impl Selection {
    /// Stores `value` in what the selection takes of `base`: the bits the
    /// selection names take the value's, bit for bit, least significant
    /// first; a position outside the base is lost (§5.2.1, §4.2.? of IEEE
    /// 1364-2005 on part-select assignment).
    pub(crate) fn store(&self, base: &mut Vec4, value: &Vec4) {
        let (lsb, len) = match self {
            Selection::Bit(Some(index)) => (*index, 1),
            Selection::Bit(None) => return,
            Selection::Part { msb, lsb } => (*lsb, msb - lsb + 1),
            Selection::Indexed {
                base: Some(index),
                sign,
                ascending,
                len,
            } => {
                if !index.is_two_state() {
                    return;
                }
                let negative = *sign == Sign::Signed
                    && index.width() > 0
                    && index.bit(index.width() - 1) == Bit::One;
                let magnitude = if negative {
                    index.neg(index.width(), Sign::Unsigned)
                } else {
                    index.clone()
                };
                let Ok(offset) = magnitude.to_u128().ok_or(()) else {
                    return;
                };
                let lsb = if negative {
                    if !*ascending || offset >= *len as u128 {
                        return;
                    }
                    0
                } else if *ascending {
                    offset
                } else {
                    match offset
                        .checked_add(1)
                        .and_then(|top| top.checked_sub(*len as u128))
                    {
                        Some(lsb) => lsb,
                        None => return,
                    }
                };
                (u32::try_from(lsb).unwrap_or(u32::MAX), *len)
            }
            Selection::Indexed { .. } => return,
        };
        for bit in 0..len.min(value.width()) {
            if lsb.saturating_add(bit) < base.width() {
                base.set_bit(lsb + bit, value.bit(bit));
            }
        }
    }
}

/// An integral value read in a context.
fn integral_leaf(bits: Vec4, own_width: u32, own_sign: Sign, ctx: Context) -> Value {
    let width = ctx.width.unwrap_or(own_width).max(own_width);
    let sign = ctx.sign.unwrap_or(own_sign);
    Value::Int(bits.resized(width, sign), sign)
}

/// The operands of an expression node: every child that is a node or a
/// string literal. An operator's node holds its operands, its operator
/// token and its punctuation; these are the operands alone.
pub(crate) fn operands(node: &SyntaxNode) -> Vec<SyntaxElement> {
    node.children_with_tokens()
        .filter(|element| match element {
            SyntaxElement::Node(node) => node.kind() != SyntaxKind::ATTRIBUTE,
            SyntaxElement::Token(token) => token.kind() == SyntaxKind::STRING,
        })
        .collect()
}

/// The range of the segment `segment` of a path, for a diagnostic about it:
/// the whole path when the segment is not found in it.
fn member_range(node: &SyntaxNode, segment: &str) -> TextRange {
    node.descendants()
        .find(|inner| inner.kind() == SyntaxKind::PATH_NAME && inner.text() == segment)
        .map_or_else(|| node.text_range(), |inner| inner.text_range())
}
