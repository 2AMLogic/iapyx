//! The constructs of IEEE 1800 that are not operators: calls, casts, the
//! `inside` operator, the streaming concatenation and the assignment
//! patterns, and how each reports what iapyx does not read yet.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::{ArrayDimension, DataType, Range, StructType};
use crate::typing::evaluator::{
    checked_total, checked_width, Context, Evaluated, Evaluator, Unwrapped, SELF,
};
use crate::typing::expr::{integral_bits, signs_together, wildcard_eq, Index};
use crate::typing::literal::MAX_WIDTH;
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
    /// value per element or member, in order, and a keyed pattern a
    /// fixed-size unpacked array the value of each `index: value` entry at
    /// the element the index names and the value of a `default` entry
    /// everywhere else, or an unpacked struct the value of each `member:
    /// value` entry at the member it names, of each `type: value` entry at
    /// every member of the type no name key names, and of a `default`
    /// entry at every other member; each value is converted to the type the
    /// declaration gives it. A pattern for a value of another type, and the
    /// other forms of pattern, are reported as unsupported where they are
    /// written.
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
        // The checks of the form and the path that reads the entries share
        // one list of them.
        let items: Vec<ast::PatternItem> = pattern.items().collect();
        match target {
            DataType::Array(array) => match array.dims.first() {
                Some(ArrayDimension::Fixed(range)) => {
                    let Some(count) = range.checked_len() else {
                        return self.error(node.text_range(), "the array has too many elements");
                    };
                    let element = array.element_type();
                    match self.keyed_form(&items, false) {
                        Err(reported) => reported,
                        Ok(true) => {
                            self.keyed_pattern(pattern, target, *range, &element, &items, want)
                        }
                        Ok(false) => self.positional_pattern(
                            pattern,
                            target,
                            count,
                            std::iter::repeat(&element),
                            &items,
                            want,
                        ),
                    }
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
            DataType::Struct(record) if !record.packed => match self.keyed_form(&items, true) {
                Err(reported) => reported,
                Ok(true) => self.member_pattern(pattern, target, record, &items, want),
                Ok(false) => self.positional_pattern(
                    pattern,
                    target,
                    record.members.len() as u128,
                    record.members.iter().map(|member| &member.ty),
                    &items,
                    want,
                ),
            },
            other => self.unsupported(
                node.text_range(),
                format!("an assignment pattern for a value of type `{other}`"),
            ),
        }
    }

    /// Whether the pattern of `items` is keyed throughout (`Ok(true)`),
    /// positional throughout (`Ok(false)`), or of a form that is not read
    /// (IEEE 1800-2017 §10.9): a pattern takes one form or the other. A
    /// data type as a key is a keyed entry where `types` is set, as for an
    /// unpacked struct, and is a form that is not read elsewhere. `Err` is
    /// what was reported.
    fn keyed_form(&mut self, items: &[ast::PatternItem], types: bool) -> Result<bool, Evaluated> {
        let keyed = items
            .first()
            .is_some_and(|item| !matches!(key_of(item), Key::Positional));
        for item in items {
            let construct = match key_of(item) {
                Key::Type if !types => "a type as the key of an assignment pattern",
                Key::Positional if keyed => MIXED,
                Key::Default | Key::Expression(_) | Key::Type if !keyed => MIXED,
                Key::Default | Key::Expression(_) | Key::Type => continue,
                Key::Positional => continue,
            };
            return Err(self.unsupported(item.syntax().text_range(), construct));
        }
        Ok(keyed)
    }

    /// The first value of the entries that is of a form that is not read,
    /// a pattern of its own or a replication, reported as unsupported where
    /// it is written (IEEE 1800-2017 §10.9).
    fn unread_value(&mut self, items: &[ast::PatternItem]) -> Option<Evaluated> {
        let (construct, at) = items.iter().find_map(|item| value_form(item))?;
        Some(self.unsupported(at, construct))
    }

    /// A keyed assignment pattern for a fixed-size unpacked array (IEEE
    /// 1800-2017 §10.9): an `index: value` entry gives its value to the
    /// element the index names in the declared range, and a `default:
    /// value` entry to every element no entry names. Each value is read in
    /// the element type, as a positional pattern reads it. A key shall be a
    /// constant, known index inside the range; an index shall be named once
    /// and a `default` written once. An entry that breaks a rule is an error
    /// at the entry, and elements that no entry and no `default` give a
    /// value are an error at the pattern.
    fn keyed_pattern(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        range: Range,
        element: &DataType,
        items: &[ast::PatternItem],
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        // Every element is held, so the count is bounded as the bits of a
        // constant are.
        let count = range
            .checked_len()
            .and_then(|count| usize::try_from(count).ok())
            .filter(|count| *count <= MAX_WIDTH as usize);
        let Some(count) = count else {
            return self.error(node.text_range(), "the array has too many elements");
        };
        // A value of another form is reported before an entry is read.
        if let Some(reported) = self.unread_value(items) {
            return reported;
        }
        let declared_bits = target.value_bits();
        let mut bits = declared_bits.unwrap_or(0);
        if let Err(message) = checked_total(bits, "the constant") {
            return self.error(node.text_range(), message);
        }
        // The declared width already reserves one byte for each string.
        let included_bytes = usize::from(declared_bits.is_some());
        // Only a value asks for the elements to be held.
        let mut elements: Vec<Option<Value>> = if want { vec![None; count] } else { Vec::new() };
        let mut named = vec![false; count];
        let mut default = None;
        for item in items {
            match key_of(item) {
                Key::Default => {
                    if default.replace(item).is_some() {
                        return self.error(
                            item.syntax().text_range(),
                            "the assignment pattern has a `default` entry already",
                        );
                    }
                }
                Key::Expression(key) => {
                    let number = match self.pattern_key(&key) {
                        Index::Known { number } => number,
                        Index::Unknown => {
                            return self.error(
                                key.text_range(),
                                format!(
                                    "the index `{}` of an entry of an assignment pattern has an `x` or a `z`",
                                    key.text()
                                ),
                            )
                        }
                        Index::Broken => return Self::poison(),
                    };
                    let Some(position) = range.position(number) else {
                        return self.error(
                            key.text_range(),
                            format!(
                                "the index `{number}` is outside `{range}`, the declared range of `{target}`"
                            ),
                        );
                    };
                    if named[position] {
                        return self.error(
                            key.text_range(),
                            format!(
                                "two entries of the assignment pattern give a value to element `{number}` of `{target}`"
                            ),
                        );
                    }
                    let evaluated = self.pattern_value(item, element, want);
                    if evaluated.ty == DataType::Error {
                        return evaluated;
                    }
                    named[position] = true;
                    if let Some(value) = evaluated.value {
                        bits += value.additional_string_bits(included_bytes);
                        if let Err(message) = checked_total(bits, "the constant") {
                            return self.error(node.text_range(), message);
                        }
                        elements[position] = Some(value);
                    }
                }
                Key::Positional | Key::Type => unreachable!("the form of the pattern was read"),
            }
        }
        let missing: Vec<usize> = named
            .iter()
            .enumerate()
            .filter_map(|(position, named)| (!*named).then_some(position))
            .collect();
        if let Some(item) = default {
            let evaluated = self.pattern_value(item, element, want && !missing.is_empty());
            if evaluated.ty == DataType::Error {
                return evaluated;
            }
            if let Some(value) = evaluated.value {
                bits += value.additional_string_bits(included_bytes) * missing.len() as u128;
                if let Err(message) = checked_total(bits, "the constant") {
                    return self.error(node.text_range(), message);
                }
                for position in missing {
                    elements[position] = Some(value.clone());
                }
            }
        } else if !missing.is_empty() {
            return self.error(node.text_range(), missing_message(&missing, range, target));
        }
        let values = want.then(|| {
            Value::Array(
                elements
                    .into_iter()
                    .map(|element| element.expect("every element has a value"))
                    .collect(),
            )
        });
        Evaluated::new(target.clone(), values)
    }

    /// A keyed assignment pattern for an unpacked struct (IEEE 1800-2017
    /// §10.9): a `member: value` entry gives its value to the member its
    /// key names, a `type: value` entry to every member of the type that no
    /// name key names, and a `default: value` entry to every member no
    /// other entry gives a value. Each value is read in the type of the
    /// member it is written for, as a positional pattern reads it; the
    /// members one entry gives a value to read it from one reading of it,
    /// and an entry no member takes a value from is not read. A name key
    /// shall be the name of a member, or else the name of a type the scope
    /// knows, which keys the members of that type; a member shall be named
    /// once, a type written once as a key and a `default` written once. An
    /// entry that breaks a rule is an error at the entry, at its key or at
    /// its value, and members that no entry and no `default` give a value
    /// are an error at the pattern.
    fn member_pattern(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        record: &StructType,
        items: &[ast::PatternItem],
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        // A value of another form is reported before an entry is read.
        if let Some(reported) = self.unread_value(items) {
            return reported;
        }
        let declared_bits = target.value_bits();
        let mut bits = declared_bits.unwrap_or(0);
        if let Err(message) = checked_total(bits, "the constant") {
            return self.error(node.text_range(), message);
        }
        // The declared width already reserves one byte for each string.
        let included_bytes = usize::from(declared_bits.is_some());
        // Only a value asks for the members to be held.
        let count = record.members.len();
        let mut members: Vec<Option<Value>> = if want { vec![None; count] } else { Vec::new() };
        let mut named = vec![false; count];
        let mut default = None;
        // The entries keyed by a data type, in the order they are written.
        // Each gives its value to the members of its type that no name key
        // names, so each is read once every name key has been read.
        let mut typed: Vec<(DataType, &ast::PatternItem)> = Vec::new();
        for item in items {
            match key_of(item) {
                Key::Default => {
                    if default.replace(item).is_some() {
                        return self.error(
                            item.syntax().text_range(),
                            "the assignment pattern has a `default` entry already",
                        );
                    }
                }
                Key::Type => {
                    let range = type_key_range(item);
                    let ty = self.type_key(item.syntax(), range);
                    if ty == DataType::Error {
                        return Self::poison();
                    }
                    if let Err(reported) = self.type_entry(item, ty, range, &mut typed) {
                        return reported;
                    }
                }
                Key::Expression(key) => {
                    if let Some(index) = member_index(record, &key) {
                        if named[index] {
                            return self.error(
                                key.text_range(),
                                format!(
                                    "two entries of the assignment pattern give a value to member `{}` of `{target}`",
                                    record.members[index].name
                                ),
                            );
                        }
                        let evaluated = self.pattern_value(item, &record.members[index].ty, want);
                        if evaluated.ty == DataType::Error {
                            return evaluated;
                        }
                        named[index] = true;
                        if let Some(value) = evaluated.value {
                            bits += value.additional_string_bits(included_bytes);
                            if let Err(message) = checked_total(bits, "the constant") {
                                return self.error(node.text_range(), message);
                            }
                            members[index] = Some(value);
                        }
                        continue;
                    }
                    // A name that is no member's keys a type when the scope
                    // binds one of it; any other key names no member.
                    let ty = match bare_name(&key)
                        .as_deref()
                        .and_then(|name| self.scope.lookup(&[name]))
                    {
                        Some(Binding::Type(ty)) => ty,
                        _ => {
                            return self.error(
                                key.text_range(),
                                format!("`{}` does not name a member of `{target}`", key.text()),
                            );
                        }
                    };
                    if let Err(reported) =
                        self.type_entry(item, ty.clone(), key.text_range(), &mut typed)
                    {
                        return reported;
                    }
                }
                Key::Positional => unreachable!("the form of the pattern was read"),
            }
        }
        // The members of a type that no name key names take the value of
        // the entry keyed by it, from one reading of it in that type; an
        // entry no member takes a value from is not read. The bytes of
        // every string are counted before any is copied.
        let mut given = named.clone();
        for (ty, item) in &typed {
            let of_type: Vec<usize> = (0..count)
                .filter(|&index| !named[index] && record.members[index].ty == *ty)
                .collect();
            if of_type.is_empty() {
                continue;
            }
            let evaluated = self.pattern_value(item, ty, want);
            if evaluated.ty == DataType::Error {
                return evaluated;
            }
            for &index in &of_type {
                given[index] = true;
            }
            if let Some(value) = evaluated.value {
                bits += value.additional_string_bits(included_bytes) * of_type.len() as u128;
                if let Err(message) = checked_total(bits, "the constant") {
                    return self.error(node.text_range(), message);
                }
                for index in of_type {
                    members[index] = Some(value.clone());
                }
            }
        }
        let missing: Vec<usize> = given
            .iter()
            .enumerate()
            .filter_map(|(index, given)| (!*given).then_some(index))
            .collect();
        if let Some(item) = default {
            // Members of one type read the default once, and each of them
            // takes its value; the bytes of every string are counted before
            // any is copied.
            let mut groups: Vec<(&DataType, Vec<usize>)> = Vec::new();
            for index in missing {
                let ty = &record.members[index].ty;
                match groups.iter_mut().find(|(seen, _)| *seen == ty) {
                    Some((_, indices)) => indices.push(index),
                    None => groups.push((ty, vec![index])),
                }
            }
            let mut given = Vec::new();
            for (ty, indices) in &groups {
                let evaluated = self.pattern_value(item, ty, want);
                if evaluated.ty == DataType::Error {
                    return evaluated;
                }
                if let Some(value) = evaluated.value {
                    bits += value.additional_string_bits(included_bytes) * indices.len() as u128;
                    given.push((indices, value));
                }
            }
            if let Err(message) = checked_total(bits, "the constant") {
                return self.error(node.text_range(), message);
            }
            for (indices, value) in given {
                for index in indices {
                    members[*index] = Some(value.clone());
                }
            }
        } else if !missing.is_empty() {
            return self.error(node.text_range(), missing_members(&missing, record, target));
        }
        let values = want.then(|| {
            Value::Struct(
                members
                    .into_iter()
                    .map(|member| member.expect("every member has a value"))
                    .collect(),
            )
        });
        Evaluated::new(target.clone(), values)
    }

    /// Collects the entry `item` of an assignment pattern, keyed by the
    /// data type `ty` (IEEE 1800-2017 §10.9). A type is written as a key
    /// once, whatever way it is written, as itself or through a typedef; a
    /// second entry keyed by it is an error at `range`, its key.
    fn type_entry<'a>(
        &mut self,
        item: &'a ast::PatternItem,
        ty: DataType,
        range: TextRange,
        typed: &mut Vec<(DataType, &'a ast::PatternItem)>,
    ) -> Result<(), Evaluated> {
        if typed.iter().any(|(seen, _)| *seen == ty) {
            return Err(self.error(
                range,
                format!("the assignment pattern has a key of type `{ty}` already"),
            ));
        }
        typed.push((ty, item));
        Ok(())
    }

    fn positional_pattern<'a>(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        count: u128,
        parts: impl Iterator<Item = &'a DataType>,
        items: &[ast::PatternItem],
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        let members = matches!(target, DataType::Struct(_));
        // A value of another form is reported before the count is read.
        if let Some(reported) = self.unread_value(items) {
            return reported;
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

    /// One value of an assignment pattern, positional or keyed, read in
    /// the type of the element or the member it is written for.
    fn pattern_value(&mut self, item: &ast::PatternItem, ty: &DataType, want: bool) -> Evaluated {
        let node = item.syntax();
        let Some(value) = item.value() else {
            return self.error(
                node.text_range(),
                "an element of an assignment pattern has no value",
            );
        };
        // A value that cannot take its type is reported at the value alone,
        // not at a key written before it.
        let (range, text) = match &value {
            ast::Expr::Node(kind) => (kind.syntax().text_range(), kind.syntax().text()),
            ast::Expr::Str(token) | ast::Expr::Token(token) => (token.text_range(), token.text()),
        };
        let ctx = Context::of_target(ty);
        let evaluated = match &value {
            ast::Expr::Node(kind) => self.value_of_node(kind.syntax(), ctx, want),
            ast::Expr::Str(token) => self.string_literal(token, ctx),
            ast::Expr::Token(token) => self.token(token, ctx),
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
            return self.mismatch(range, text, &evaluated.ty, ty);
        }
        // A chandle, an event or a void takes only its own type, with or
        // without a value (IEEE 1800-2017 §6.14).
        if matches!(ty, DataType::Chandle | DataType::Event | DataType::Void)
            && !matches!(evaluated.ty, DataType::Named(_))
            && evaluated.ty != *ty
        {
            return self.mismatch(range, text, &evaluated.ty, ty);
        }
        if !want {
            return Evaluated::new(ty.clone(), None);
        }
        let Some(value) = evaluated.value else {
            return Self::poison();
        };
        let converted = value.convert_to(ty);
        if !converted.fits(ty) {
            return self.mismatch(range, text, &evaluated.ty, ty);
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

/// A pattern that gives some elements by position and others by key, which
/// is not read.
const MIXED: &str = "an assignment pattern that mixes values with no key and entries with a key";

/// The key of an element of an assignment pattern: what stands before its
/// value (IEEE 1800-2017 §10.9.1).
enum Key {
    /// No key: the value stands at its position in the pattern.
    Positional,
    /// `default:`.
    Default,
    /// An expression before a `:`: the index of an array element, or the
    /// name of a struct member.
    Expression(SyntaxNode),
    /// A data type before a `:`, as `int:`.
    Type,
}

/// The range of the key of the entry `item` of an assignment pattern when a
/// data type of one keyword writes it: what stands before its `:`, without
/// the value.
fn type_key_range(item: &ast::PatternItem) -> TextRange {
    let node = item.syntax();
    let end = node
        .children_with_tokens()
        .take_while(|element| element.kind() != SyntaxKind::COLON)
        .filter(|element| !element.is_trivia())
        .last()
        .map_or(node.text_range().end, |element| element.text_range().end);
    TextRange::new(node.text_range().start, end)
}

fn key_of(item: &ast::PatternItem) -> Key {
    if item.is_default() {
        return Key::Default;
    }
    let node = item.syntax();
    match item.key() {
        Some(key) if ast::is_expr(&key) => Key::Expression(key),
        Some(_) => Key::Type,
        // A type of one keyword is a token, not a node.
        None if node
            .children_with_tokens()
            .any(|element| element.kind() == SyntaxKind::COLON) =>
        {
            Key::Type
        }
        None => Key::Positional,
    }
}

/// The form of the value of an element of an assignment pattern that is
/// not a bare value, when it is one: a pattern of its own, or a replication
/// (IEEE 1800-2017 §10.9), and where it is written.
fn value_form(item: &ast::PatternItem) -> Option<(&'static str, TextRange)> {
    let value = item.value()?;
    let inner = value.node()?;
    match inner.kind() {
        SyntaxKind::ASSIGN_PATTERN => Some(("a nested assignment pattern", inner.text_range())),
        // A replicated concatenation has its own outer braces. The count
        // in a replicated pattern stands directly inside the pattern's braces.
        SyntaxKind::REPLICATION
            if !inner
                .children_with_tokens()
                .any(|child| child.kind() == SyntaxKind::LBRACE) =>
        {
            Some(("a replication in an assignment pattern", inner.text_range()))
        }
        _ => None,
    }
}

/// The one name a key of an entry of an assignment pattern is written as,
/// when it is a plain name: not a qualified name, a select or another
/// expression (IEEE 1800-2017 §10.9.1).
fn bare_name(key: &SyntaxNode) -> Option<String> {
    let Unwrapped::Node(inner) = Evaluator::unwrap(key) else {
        return None;
    };
    let path = ast::PathExpr::cast(inner)?;
    let mut names = path
        .syntax()
        .children()
        .filter(|child| child.kind() == SyntaxKind::PATH_NAME);
    let name = names.next()?;
    if names.next().is_some() || path.selects().next().is_some() {
        return None;
    }
    Some(
        path.syntax()
            .text_at(name.first_token()?.text_range())
            .to_owned(),
    )
}

/// The member a key of an unpacked struct's pattern names: its index in the
/// declaration, when the key is one name and the struct declares a member
/// of it (IEEE 1800-2017 §10.9.1). A key that is another expression, a
/// qualified name or a select names none.
fn member_index(record: &StructType, key: &SyntaxNode) -> Option<usize> {
    let name = bare_name(key)?;
    record.members.iter().position(|member| member.name == name)
}

/// The error of a keyed assignment pattern that gives no value to the
/// members at `missing` of `record` and writes no `default`, naming them in
/// the order of the declaration.
fn missing_members(missing: &[usize], record: &StructType, target: &DataType) -> String {
    let mut names: Vec<String> = missing
        .iter()
        .map(|&index| format!("`{}`", record.members[index].name))
        .collect();
    let (what, names) = match names.pop() {
        Some(last) if names.is_empty() => ("member", last),
        Some(last) => ("members", format!("{} and {}", names.join(", "), last)),
        None => unreachable!("called with a member that has no value"),
    };
    format!("the assignment pattern gives no value to {what} {names} of `{target}` and has no `default`")
}

/// The error of a keyed assignment pattern that gives no value to the
/// elements at `missing` positions of `range` and writes no `default`: a
/// few are named by their index, many are counted.
fn missing_message(missing: &[usize], range: Range, target: &DataType) -> String {
    const NAMED: usize = 4;
    let index = |position: usize| range.index_at(position).expect("a position of the range");
    if missing.len() > NAMED {
        return format!(
            "the assignment pattern gives no value to {} elements of `{target}`, the first `{}`, and has no `default`",
            missing.len(),
            index(missing[0])
        );
    }
    let names: Vec<String> = missing
        .iter()
        .map(|position| format!("`{}`", index(*position)))
        .collect();
    let (what, names) = match names.as_slice() {
        [one] => ("element", one.clone()),
        _ => (
            "elements",
            format!(
                "{} and {}",
                names[..names.len() - 1].join(", "),
                names[names.len() - 1]
            ),
        ),
    };
    format!("the assignment pattern gives no value to {what} {names} of `{target}` and has no `default`")
}
