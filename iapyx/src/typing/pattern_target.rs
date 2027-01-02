//! An assignment pattern as the target of an assignment (IEEE 1800-2017
//! §10.9, Annex A.6.7.1 and A.8.5): `'{a, b} = c;` and `T'{a, b} = c;`.
//!
//! The pattern deconstructs the value on the right: each member takes the
//! element of the same position. §10.9 requires the positional notation,
//! and of each member a bit-stream type (§6.24.3) that is assignment
//! compatible with the element it takes and has as many bits. A pattern
//! without a type takes the elements of the right-hand side, which shall
//! then have a type of its own. A pattern after a type takes the elements
//! of that type, which the right-hand side is assigned to as a whole: one
//! that has no type of its own, as `'{3, 4}`, is read in it.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::{Sign, Vec4};

use super::constructs::packed_dimension;
use super::data_type::{ArrayDimension, DataType};
use super::evaluator::Evaluator;
use super::expr::whole_expression;
use super::system::is_bit_stream;
use super::value::Value;

/// The assignment pattern a left-hand side is, with the type written
/// before its apostrophe when there is one.
pub(crate) struct PatternTarget {
    node: SyntaxNode,
    written: Option<SyntaxNode>,
    pattern: ast::AssignPattern,
}

impl PatternTarget {
    /// The pattern `target` is, when the expression of a left-hand side is
    /// one.
    pub(crate) fn cast(target: &SyntaxNode) -> Option<Self> {
        let (written, pattern) = match target.kind() {
            SyntaxKind::ASSIGN_PATTERN => (None, ast::AssignPattern::from_syntax(target.clone())),
            SyntaxKind::TYPED_ASSIGN_PATTERN => {
                let typed = ast::TypedAssignPattern::from_syntax(target.clone());
                (Some(typed.data_type()?), typed.pattern()?)
            }
            _ => return None,
        };
        Some(Self {
            node: target.clone(),
            written,
            pattern,
        })
    }

    /// The pattern an `LVALUE` node holds.
    pub(crate) fn of_lvalue(lvalue: &SyntaxNode) -> Option<Self> {
        Self::cast(&lvalue.children().next()?)
    }

    /// The range of the whole target, its type included.
    pub(crate) fn range(&self) -> TextRange {
        self.node.text_range()
    }

    /// What is written at each position of the pattern, without its key.
    pub(crate) fn values(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.pattern
            .items()
            .filter_map(|item| item.value()?.node().cloned())
    }

    /// The names the pattern assigns, through the patterns written as its
    /// members, in source order.
    pub(crate) fn paths(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        crate::lvalue::destination_paths(self.node.clone())
    }
}

/// What a member of a checked pattern target writes.
pub(crate) enum Member {
    /// A variable, or the element, the member or the bits of one that its
    /// selects name.
    Variable(ast::PathExpr),
    /// A pattern written as a member, which deconstructs the element it
    /// takes in the type given here.
    Pattern(PatternWrite),
}

/// A pattern target that follows §10.9, with the type it deconstructs
/// and the member each of its elements is written to.
pub(crate) struct PatternWrite {
    pub(crate) at: TextRange,
    pub(crate) source: DataType,
    /// Only a written type supplies an assignment context and converts the
    /// value. An inferred type may carry an unselected arm's queue bound.
    pub(crate) explicit: bool,
    pub(crate) members: Vec<Member>,
}

/// Who says whether the names a pattern assigns can be written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Writable {
    /// The evaluator, for the variables of a function body.
    Checked,
    /// Elaboration, which reads it from the objects the names lower to: a
    /// continuous assignment writes nets.
    ByElaboration,
}

/// The error of an operator applied to a pattern target: `+=`, `++` and the
/// like read the left-hand side, and a pattern there has no value (IEEE
/// 1800-2017 §10.9, §11.4.1).
pub(crate) const OPERATOR_ON_PATTERN: &str =
    "an assignment pattern on the left-hand side takes `=` or `<=` alone: an assignment \
     operator reads its left-hand side, and the pattern has no value there";

impl Evaluator<'_> {
    /// Types the write of `value` to the pattern `target` without running
    /// it (IEEE 1800-2017 §10.9). Each rule broken is an error where it is
    /// broken: at the pattern for its count, at the member for what it is
    /// or what it takes, and at the value for its type. `None` after an
    /// error.
    pub(crate) fn check_pattern_target(
        &mut self,
        target: &PatternTarget,
        value: Option<&SyntaxNode>,
    ) -> Option<PatternWrite> {
        self.check_pattern_write(target, value, Writable::Checked)
    }

    /// [`Self::check_pattern_target`] for a write of a process or of a
    /// continuous assignment, whose targets elaboration has lowered.
    pub(crate) fn check_lowered_pattern_target(
        &mut self,
        target: &PatternTarget,
        value: &SyntaxNode,
    ) -> Option<PatternWrite> {
        self.check_pattern_write(target, Some(value), Writable::ByElaboration)
    }

    fn check_pattern_write(
        &mut self,
        target: &PatternTarget,
        value: Option<&SyntaxNode>,
        writable: Writable,
    ) -> Option<PatternWrite> {
        let members = self.pattern_target_items(&target.pattern)?;
        let source = self.pattern_target_source(target, value)?;
        self.pattern_target_members(target, &members, source, writable)
    }

    /// The members of a pattern target: at least one, each at its position
    /// and written once (§10.9, A.6.7.1).
    fn pattern_target_items(&mut self, pattern: &ast::AssignPattern) -> Option<Vec<ast::Expr>> {
        let items: Vec<_> = pattern.items().collect();
        if items.is_empty() {
            self.diags.error(
                pattern.syntax().text_range(),
                "an assignment pattern on the left-hand side names a target for each element, \
                 and this one names none",
            );
            return None;
        }
        let keyed = items.iter().find(|item| {
            item.is_default()
                || item
                    .syntax()
                    .children_with_tokens()
                    .any(|element| element.kind() == SyntaxKind::COLON)
        });
        if let Some(keyed) = keyed {
            self.diags.error(
                keyed.syntax().text_range(),
                "an assignment pattern on the left-hand side uses the positional notation, \
                 and this entry has a key",
            );
            return None;
        }
        let mut members = Vec::with_capacity(items.len());
        let mut valid = true;
        for item in &items {
            let at = item.syntax().text_range();
            match item.value() {
                Some(value)
                    if value
                        .node()
                        .is_some_and(|node| node.kind() == SyntaxKind::REPLICATION) =>
                {
                    self.diags.error(
                        at,
                        "an assignment pattern on the left-hand side names each target once, \
                         and a replication names none",
                    );
                    valid = false;
                }
                Some(value) => members.push(value),
                None => {
                    self.diags.error(at, "expected the target of an element");
                    valid = false;
                }
            }
        }
        valid.then_some(members)
    }

    /// The type whose elements the members take: the one written before the
    /// apostrophe, which the whole right-hand side is assigned to, or else
    /// the type the right-hand side has of its own (§10.9).
    fn pattern_target_source(
        &mut self,
        target: &PatternTarget,
        value: Option<&SyntaxNode>,
    ) -> Option<DataType> {
        let Some(written) = &target.written else {
            let value = value?;
            if whole_expression::<ast::AssignPattern>(value).is_some() {
                self.diags.error(
                    value.text_range(),
                    "an assignment pattern takes its type from the other side of the \
                     assignment, and the pattern on the left-hand side has none to give",
                );
                return None;
            }
            let ty = self.type_of(value);
            return (ty != DataType::Error).then_some(ty);
        };
        let ty = self.data_type(written);
        if ty == DataType::Error {
            return None;
        }
        let Some(value) = value else {
            return Some(ty);
        };
        let reported = self.diags.error_count();
        let from = self.checked_assignment_source(value, &ty, false).ty;
        if from == DataType::Error || self.diags.error_count() != reported {
            return None;
        }
        // Keep the context that supplied the types of any patterns (§10.8).
        // An unbased unsized literal fills the target (§5.7.1), even though
        // its self-determined type has only one bit. A real has no number of
        // bits that a packed type could match (§6.24.3).
        if ty.is_integral() && from.is_real() {
            self.diags.error(
                value.text_range(),
                format!(
                    "`{}` has type `{from}`, which is no bit-stream type, and the type `{ty}` of \
                     the pattern takes {}",
                    value.text(),
                    bits(ty.bit_width().unwrap_or_default().into()),
                ),
            );
            return None;
        }
        if let (Some(have), Some(take)) = (from.bit_width(), ty.bit_width()) {
            if have != take && ty.is_integral() && from.is_integral() && !self.unbased_result(value)
            {
                self.diags.error(
                    value.text_range(),
                    format!(
                        "`{}` has {}, and the type `{ty}` of the pattern has {take}",
                        value.text(),
                        bits(have.into()),
                    ),
                );
                return None;
            }
        }
        // A fixed source can exceed a queue's capacity even in a branch
        // that never runs. Other sizes are checked at the write.
        if let Some(has) = stream_bits(&from).filter(|has| !can_have(&ty, *has)) {
            self.diags.error(
                value.text_range(),
                format!(
                    "`{}` has {}, and a value of the type `{ty}` of the pattern cannot have as \
                     many",
                    value.text(),
                    bits(has),
                ),
            );
            return None;
        }
        Some(ty)
    }

    /// Checks each member against the element of `source` at its position.
    /// Every member is checked, so that each one at fault is reported.
    fn pattern_target_members(
        &mut self,
        target: &PatternTarget,
        members: &[ast::Expr],
        source: DataType,
        writable: Writable,
    ) -> Option<PatternWrite> {
        let at = target.pattern.syntax().text_range();
        let elements = self.pattern_target_elements(at, &source, members.len())?;
        let mut written = Vec::with_capacity(members.len());
        let mut valid = true;
        for (member, element) in members.iter().zip(&elements) {
            match self.pattern_target_member(member, element, writable) {
                Some(member) => written.push(member),
                None => valid = false,
            }
        }
        valid.then_some(PatternWrite {
            at,
            source,
            explicit: target.written.is_some(),
            members: written,
        })
    }

    /// The types of the elements a value of `source` gives `count` members
    /// by position, as a positional pattern on the right gives each of them
    /// a value (§10.9): the elements of an unpacked array or of the first
    /// packed dimension, or the members of a struct. A count that is not
    /// the type's is an error at the pattern. A dynamic array or a queue
    /// has its size only where the write runs.
    fn pattern_target_elements(
        &mut self,
        at: TextRange,
        source: &DataType,
        count: usize,
    ) -> Option<Vec<DataType>> {
        let (length, parts, element) = match source {
            DataType::Array(array) => match array.dims.first() {
                Some(ArrayDimension::Fixed(range)) => {
                    (range.checked_len(), "element", Some(array.element_type()))
                }
                Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {
                    return Some(vec![array.element_type(); count]);
                }
                Some(ArrayDimension::Any | ArrayDimension::Associative(_)) => {
                    self.diags.error(
                        at,
                        format!(
                            "an assignment pattern on the left-hand side takes the elements of \
                             a value by position, and those of `{source}` have keys"
                        ),
                    );
                    return None;
                }
                None => {
                    self.diags
                        .unsupported(at, "an assignment pattern for an array of no dimension");
                    return None;
                }
            },
            DataType::Struct(record) if record.union => {
                self.diags
                    .unsupported(at, "an assignment pattern for a union");
                return None;
            }
            DataType::Struct(record) => {
                if record.members.len() == count {
                    return Some(record.members.iter().map(|m| m.ty.clone()).collect());
                }
                (Some(record.members.len() as u128), "member", None)
            }
            DataType::Vector(_) | DataType::PackedArray(_) => match packed_dimension(source) {
                Some((range, element)) => (range.checked_len(), "element", Some(element)),
                None => {
                    self.no_pattern_parts(at, source);
                    return None;
                }
            },
            DataType::Real(_)
            | DataType::String
            | DataType::Chandle
            | DataType::Event
            | DataType::Enum(_) => {
                self.no_pattern_parts(at, source);
                return None;
            }
            other => {
                self.diags.unsupported(
                    at,
                    format!("an assignment pattern for a value of type `{other}`"),
                );
                return None;
            }
        };
        if length == Some(count as u128) {
            if let Some(element) = element {
                return Some(vec![element; count]);
            }
        }
        let length = length.map_or_else(|| "too many".to_owned(), |length| length.to_string());
        self.diags.error(
            at,
            format!(
                "the assignment pattern names {count} target{}, and a value of type `{source}` \
                 has {length} {parts}{}",
                if count == 1 { "" } else { "s" },
                if length == "1" { "" } else { "s" },
            ),
        );
        None
    }

    /// One member of a pattern target, which takes a value of `element`: a
    /// variable of a bit-stream type that `element` can be assigned to and
    /// that has as many bits (§10.9, §6.24.3), or a pattern of such.
    fn pattern_target_member(
        &mut self,
        member: &ast::Expr,
        element: &DataType,
        writable: Writable,
    ) -> Option<Member> {
        let (at, text) = (member.text_range(), member.text());
        let node = member.node();
        if let Some(nested) = node.and_then(PatternTarget::cast) {
            let members = self.pattern_target_items(&nested.pattern)?;
            let source = match &nested.written {
                Some(written) => {
                    let ty = self.data_type(written);
                    if ty == DataType::Error || self.cannot_take_element(at, text, &ty, element) {
                        return None;
                    }
                    ty
                }
                None => element.clone(),
            };
            return self
                .pattern_target_members(&nested, &members, source, writable)
                .map(Member::Pattern);
        }
        match node.map(SyntaxNode::kind) {
            Some(SyntaxKind::PATH_EXPR) => {}
            Some(SyntaxKind::CONCAT | SyntaxKind::STREAM_CONCAT) => {
                self.diags
                    .unsupported(at, "a concatenation as a target of an assignment pattern");
                return None;
            }
            _ => {
                self.diags.error(
                    at,
                    format!(
                        "`{text}` is not a variable, and each target of an assignment pattern \
                         is one"
                    ),
                );
                return None;
            }
        }
        let path = ast::PathExpr::from_syntax(node?.clone());
        if writable == Writable::Checked && !self.check_writable(&path) {
            return None;
        }
        let typed = self.type_with_array_target(path.syntax(), None);
        let ty = typed.ty;
        if ty == DataType::Error {
            return None;
        }
        if typed.method_result {
            self.diags.error(
                at,
                format!(
                    "`{text}` is what a method gives and not a variable, and each target of an \
                     assignment pattern is one"
                ),
            );
            return None;
        }
        if !is_bit_stream(&ty) {
            self.diags.error(
                at,
                format!(
                    "`{text}` has type `{ty}`, and a target of an assignment pattern has a \
                     bit-stream type"
                ),
            );
            return None;
        }
        (!self.cannot_take_element(at, text, &ty, element)).then_some(Member::Variable(path))
    }

    /// Reports a member of type `ty` that the element it takes, of type
    /// `element`, cannot be assigned to, or that has another number of bits
    /// (§10.9). A real is no bit stream (§6.24.3), so it has no number of
    /// bits for a member to match. Sizes that only a value has, those of a
    /// string or of a dynamic array, are left to the write
    /// ([`element_for`]), unless no value of the type has the size.
    fn cannot_take_element(
        &mut self,
        at: TextRange,
        text: &str,
        ty: &DataType,
        element: &DataType,
    ) -> bool {
        if ty.incompatible_assignment_from(element) {
            self.diags.error(
                at,
                format!("`{text}` has type `{ty}`, and the element it takes has type `{element}`"),
            );
            return true;
        }
        if element.is_real() {
            self.diags.error(
                at,
                format!(
                    "`{text}` has type `{ty}`, and the element it takes has type `{element}`, \
                     which is no bit-stream type"
                ),
            );
            return true;
        }
        match (stream_bits(ty), stream_bits(element)) {
            (Some(have), Some(take)) if have != take => {
                self.diags.error(
                    at,
                    format!(
                        "`{text}` has {}, and the element it takes, of type `{element}`, has \
                         {take}",
                        bits(have),
                    ),
                );
                true
            }
            (None, Some(take)) if !can_have(ty, take) => {
                self.diags.error(
                    at,
                    format!(
                        "`{text}` has type `{ty}`, and no value of it has {}, as the element it \
                         takes, of type `{element}`, has",
                        bits(take),
                    ),
                );
                true
            }
            _ => false,
        }
    }
}

/// `n bits`, in words.
fn bits(count: u128) -> String {
    format!("{count} bit{}", if count == 1 { "" } else { "s" })
}

/// The bits of a value of a bit-stream type whose size its type fixes
/// (IEEE 1800-2017 §6.24.3): `None` for a string, and for an array that is
/// not of a fixed size.
fn stream_bits(ty: &DataType) -> Option<u128> {
    match ty {
        DataType::Array(array) => {
            let ArrayDimension::Fixed(range) = array.dims.first()? else {
                return None;
            };
            range
                .checked_len()?
                .checked_mul(stream_bits(&array.element_type())?)
        }
        DataType::Struct(record) if !record.packed => {
            if record.union {
                return None;
            }
            record.members.iter().try_fold(0u128, |total, member| {
                total.checked_add(stream_bits(&member.ty)?)
            })
        }
        _ => ty.bit_width().map(Into::into),
    }
}

/// Whether a value of `ty`, a type that fixes no size, can have `bits` bits:
/// a string is whole bytes (IEEE 1800-2017 §6.16), and a bounded queue holds
/// no element past its bound (§7.10.3).
fn can_have(ty: &DataType, bits: u128) -> bool {
    match ty {
        DataType::String => bits.is_multiple_of(8),
        DataType::Array(array) => match array.dims.first() {
            Some(ArrayDimension::Queue { bound: Some(bound) }) => {
                let most = ArrayDimension::bounded_queue_capacity(*bound) as u128;
                stream_bits(&array.element_type())
                    .is_none_or(|element| bits <= element.saturating_mul(most))
            }
            _ => true,
        },
        _ => true,
    }
}

/// The bits `value` has as a bit stream (IEEE 1800-2017 §6.24.3): `None`
/// when a part of it is no bit stream.
fn held_bits(value: &Value) -> Option<u128> {
    match value {
        Value::Int(packed, _) => Some(packed.width().into()),
        Value::Str(bytes) => Some(bytes.len() as u128 * 8),
        Value::Array(values) | Value::Struct(values) => values.iter().map(held_bits).sum(),
        Value::Assoc(entries, _) => entries.iter().map(|(_, value)| held_bits(value)).sum(),
        Value::Real(_) | Value::Tagged(..) => None,
    }
}

/// `value` converted to `ty`, or the error of a conversion that changes its
/// number of bits: an ordinary assignment drops the elements past the bound
/// of a queue (IEEE 1800-2017 §7.10.3) and the zero bytes of a string
/// (§6.16), and §10.9 asks for as many bits. `what` names the value.
pub(crate) fn as_many_bits(ty: &DataType, value: &Value, what: &str) -> Result<Value, String> {
    let converted = value.convert_to(ty);
    match (held_bits(value), held_bits(&converted)) {
        (Some(has), Some(keeps)) if has != keeps => Err(format!(
            "{what} has {}, and the type `{ty}` that takes it holds {keeps} of it",
            bits(has),
        )),
        _ => Ok(converted),
    }
}

/// The value a member of type `ty` takes of `element`, or why it takes none:
/// it does not fit, or it has another number of bits there.
pub(crate) fn element_for(ty: &DataType, element: &Value) -> Result<Value, String> {
    if element.misfits_aggregate(ty) {
        return Err(misfit(ty, element));
    }
    as_many_bits(ty, element, "the element")
}

/// The error of `element`, a value that does not fit the member of type `ty`
/// that takes it: types that are assignment compatible leave the number of
/// elements of a queue or a dynamic array to its value (IEEE 1800-2017 §7.6).
fn misfit(ty: &DataType, element: &Value) -> String {
    let held = match element {
        Value::Array(elements) => format!(
            "holds {} element{}",
            elements.len(),
            if elements.len() == 1 { "" } else { "s" },
        ),
        _ => "holds a value that does not fit it".to_owned(),
    };
    format!("the target has type `{ty}`, and the element it takes {held}")
}

/// The values a value of type `source` gives `count` targets by position:
/// the elements of an array, the members of a struct, or the parts of a
/// packed value from its most significant (IEEE 1800-2017 §10.9, §7.2.1,
/// §7.4.3). `None` when the value holds another number of them.
pub(crate) fn pattern_elements(
    source: &DataType,
    value: &Value,
    count: usize,
) -> Option<Vec<Value>> {
    match value {
        Value::Array(elements) | Value::Struct(elements) => {
            (elements.len() == count).then(|| elements.clone())
        }
        Value::Int(packed, _) => {
            let parts: Vec<DataType> = match source {
                DataType::Struct(record) => record.members.iter().map(|m| m.ty.clone()).collect(),
                _ => {
                    let (range, element) = packed_dimension(source)?;
                    vec![element; usize::try_from(range.checked_len()?).ok()?]
                }
            };
            if parts.len() != count {
                return None;
            }
            let all = packed.to_bits();
            let mut taken = 0usize;
            let mut values = Vec::with_capacity(count);
            for part in &parts {
                let width = usize::try_from(part.bit_width()?).ok()?;
                let slice = all.get(taken..taken.checked_add(width)?)?;
                let sign = part.sign().unwrap_or(Sign::Unsigned);
                values.push(Value::from_bits(Vec4::from_bits(slice), sign));
                taken += width;
            }
            (taken == all.len()).then_some(values)
        }
        _ => None,
    }
}
