//! The walk over an expression: every operator, by the rules of the module
//! [`crate::typing::evaluator`].

use iapyx_syntax::ast::{self, AstNode, ExprKind};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use iapyx_value::width::expression_sign;
use iapyx_value::{Bit, Sign, Vec4};

use crate::design::TimeUnit;
use crate::typing::constructs::MISPLACED_NEW;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, PackedArrayType, Range, StructType,
    VectorType,
};
use crate::typing::declaration::TYPE_AS_VALUE;
use crate::typing::diagnostics::Diagnostics;
use crate::typing::evaluator::{
    checked_width, ArrayTarget, Context, Evaluated, Evaluator, LookupSite, OperandState,
    SharedRead, Unwrapped, ValueProbe, SELF,
};
use crate::typing::literal;
use crate::typing::methods::{
    bare_pop_name, dotted_method_name, getc_index, string_byte, EnumMethod, Method, MethodCall,
    GETC_INDEX_WIDTH,
};
use crate::typing::operators::is_unbounded_endpoint;
use crate::typing::scope::{identifier_key, Binding, ConstantName};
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
        Value::Str(bytes) => Some(Value::byte_string_bits(bytes)),
        Value::Real(_)
        | Value::Array(_)
        | Value::Struct(_)
        | Value::Tagged(..)
        | Value::Assoc(..) => None,
    }
}

/// Wildcard equality `a ==? b`: an `x`, `z` or `?` bit of `b` matches any bit
/// of `a`; otherwise the bits compare, and an `x` or `z` bit of `a` against a
/// known bit of `b` leaves the result unknown (IEEE 1800-2017 §11.4.6).
pub(crate) fn wildcard_eq(a: &Vec4, b: &Vec4) -> Bit {
    let mut differs = false;
    let mut ambiguous = false;
    debug_assert_eq!(a.width(), b.width());
    for i in 0..a.width() {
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
    Known { number: i128 },
    Unknown,
    Broken,
}

/// A missing type already has its own diagnostic. A known nonintegral
/// type is invalid even if the value of the index cannot be evaluated.
fn index_type(ty: &DataType) -> Result<(), String> {
    if *ty != DataType::Error && !ty.is_integral() {
        return Err(format!("`{ty}` is not an integer"));
    }
    Ok(())
}

impl Index {
    /// A directly written decimal position uses the full design index after
    /// the expression has been checked. Operators keep their ordinary sizing.
    fn into_position(self, expr: &SyntaxNode) -> Self {
        match self {
            Self::Known { number } => Self::Known {
                number: literal::decimal_index(expr).map_or(number, i128::from),
            },
            other => other,
        }
    }

    /// The position used by a single index. When only the element type is
    /// needed, an operand error leaves the position unknown (§7.4.6).
    fn position(self, recover_type: bool) -> Result<Option<i128>, Evaluated> {
        match self {
            Self::Known { number } => Ok(Some(number)),
            Self::Broken if !recover_type => Err(Evaluated::error()),
            Self::Unknown | Self::Broken => Ok(None),
        }
    }
}

/// The signed or unsigned index, or the nearest endpoint on overflow.
pub(crate) fn index_number(bits: &Vec4, sign: Sign) -> Result<Option<i128>, i128> {
    if !bits.is_two_state() {
        return Ok(None);
    }
    let width = bits.width();
    let extension = if sign.is_signed() && width > 0 {
        bits.bit(width - 1)
    } else {
        Bit::Zero
    };
    if (127..width).any(|bit| bits.bit(bit) != extension) {
        return Err(if extension == Bit::One {
            i128::MIN
        } else {
            i128::MAX
        });
    }
    Ok(bits
        .resized(128, sign)
        .to_u128()
        .map(|number| number as i128))
}

pub(super) fn selects_one_bit(ty: &DataType) -> bool {
    ty.bit_width() == Some(1) && ty.packed_dims().is_empty()
}

/// The message for a select that an array does not have.
const ONE_INDEX: &str = "an element of an array is selected by one index";

/// The message for `[$]` after what is not a queue (IEEE 1800-2017 §7.10.1).
fn no_last_element(ty: &DataType) -> String {
    format!("`$` selects the last element of a queue, and `{ty}` is not a queue")
}

/// The message for a select of a type without bits.
fn no_bits(ty: &DataType) -> String {
    format!("`{ty}` has no bits to select")
}

/// What a select of a value takes from it.
pub(crate) enum Selected {
    /// Bits of an integral type, where the selection places them.
    Bits(Selection, DataType),
    /// An element of an unpacked array, at its position in the declared
    /// range; `None` for an index outside the range or one that is not known.
    Element(Option<usize>),
    /// The last element a queue holds, the one its `$` names (IEEE 1800-2017
    /// §7.10.1); a queue that holds none has no element for it.
    Last,
    /// A member of an unpacked struct or union, at its index among the declared
    /// members.
    Member(usize, DataType),
    /// A byte of a string at its index, as `getc` reads it (IEEE 1800-2017
    /// §6.16, Table 6-9); `None` for an index outside the string or one that
    /// is not known.
    StringByte(Option<i128>),
    /// The elements a slice `q[lo:hi]` of a queue takes, from its low to
    /// its high bound (IEEE 1800-2017 §7.10.1).
    Slice(Bound, Bound),
    /// The result type of a fixed unpacked array slice (§7.4.6).
    FixedSlice(DataType),
    /// The entry of an associative array its key names (IEEE 1800-2017
    /// §7.8), the key read in the index type; `None` for a key that is not
    /// known, which names no entry.
    Key(Option<Value>),
}

/// What a select takes by the declared type alone, without its indices.
pub(super) enum DeclaredSelection {
    /// What one index selects: an element of an unpacked array, a byte of a
    /// string, or a bit or an element of an integral type.
    One(DataType),
    /// A slice of a queue, a queue without a bound, or a part select of an
    /// integral type whose width is written in numbers alone.
    Slice(DataType),
    /// A part select of an integral type whose width only its bounds give,
    /// which are not read. The type is as wide as what it selects from, so
    /// it tells what a select of it takes and not how many bits it has.
    Unsized(DataType),
    /// A slice of a fixed unpacked array.
    FixedSlice,
}

/// Whether a bound is written in numbers and operators alone.
fn numbers_alone(bound: &SyntaxNode) -> bool {
    use SyntaxKind::*;
    bound.descendants().all(|inner| {
        matches!(
            inner.kind(),
            NUMBER | PAREN_EXPR | UNARY_EXPR | BINARY_EXPR | CONDITIONAL_EXPR
        )
    })
}

/// Whether `node` holds a call, which can write a variable of the frame
/// that reads it: a call, a postfix member with arguments, or a bare pop.
pub(super) fn contains_call(node: &SyntaxNode) -> bool {
    contains_call_or(node, |_| true)
}

/// [`contains_call`], where `is_pop` tells a bare pop from a member of a
/// struct of the same name. The syntax of the two is the same.
pub(super) fn contains_call_or(
    node: &SyntaxNode,
    mut is_pop: impl FnMut(&ast::PathExpr) -> bool,
) -> bool {
    node.descendants().any(|child| {
        child.kind() == SyntaxKind::CALL
            || ast::MemberExpr::cast(child.clone()).is_some_and(|member| member.args().is_some())
            || ast::PathExpr::cast(child)
                .is_some_and(|path| bare_pop_name(&path).is_some() && is_pop(&path))
    })
}

/// The binding and already evaluated selections of a path into a function frame.
pub(super) struct ReadPath<'a> {
    names: Vec<&'a str>,
    /// Each select, and where its index counted from the last element of a
    /// queue with `$` as an operand, the elements the queue held then.
    steps: Vec<(Selected, TextRange, Option<usize>)>,
}

impl ReadPath<'_> {
    pub(super) fn read(&self, evaluator: &mut Evaluator<'_>) -> Evaluated {
        let Some(Binding::Value { ty, value }) = evaluator.scope.lookup(&self.names) else {
            return Evaluated::error();
        };
        let mut receiver = Evaluated::new(ty, value);
        for (step, range, counted) in &self.steps {
            if let (Some(len), Some(Value::Array(elements))) = (counted, &receiver.value) {
                if elements.len() != *len {
                    return evaluator.unsupported(*range, COUNT_CHANGED);
                }
            }
            receiver = step.read(evaluator, &receiver.ty, receiver.value, true, *range);
            if receiver.ty == DataType::Error {
                break;
            }
        }
        receiver
    }
}

impl Selected {
    /// Apply the resolved selection to the receiver without evaluating an index again.
    fn read(
        &self,
        evaluator: &mut Evaluator<'_>,
        ty: &DataType,
        value: Option<Value>,
        want: bool,
        range: TextRange,
    ) -> Evaluated {
        match self {
            Self::Bits(selection, ty) => {
                let held = value.as_ref().and_then(Value::bits);
                if let (true, Some(tag), Some(base)) = (want, &selection.tag, held) {
                    if let Err(message) = tag.check(base) {
                        return evaluator.error(range, message);
                    }
                }
                let selected = value
                    .as_ref()
                    .and_then(Value::bits)
                    .map(|bits| selection.read(bits));
                Evaluated::new(ty.clone(), selected)
            }
            // A select that names no element of an array reads the element
            // type's default (§7.5.1, §7.8, §7.10.1, §11.5.1). This also
            // applies to the last element of an empty queue. A key without
            // an entry reads the value the `default` of an assignment
            // pattern gave its associative array, where one did (§10.9).
            Self::Element(_) | Self::Last | Self::Key(_) => {
                let element = ty.array().expect("an array").element_type();
                let entry = match (self, &value) {
                    (Self::Element(position), Some(Value::Array(elements))) => {
                        position.and_then(|position| elements.get(position))
                    }
                    (Self::Last, Some(Value::Array(elements))) => elements.last(),
                    (Self::Key(key), Some(Value::Assoc(entries, default))) => {
                        Value::entry_or_default(entries, default, key.as_ref())
                    }
                    _ => return Evaluated::new(element, None),
                };
                if let Some(entry) = entry {
                    return Evaluated::new(element, Some(entry.clone()));
                }
                match Value::checked_initial(&element) {
                    Ok(default) => Evaluated::new(element, Some(default)),
                    Err(message) if want => evaluator.error(range, message),
                    Err(_) => Evaluated::new(element, None),
                }
            }
            Self::Member(index, ty) => {
                let selected = match value {
                    Some(Value::Struct(members)) => members.into_iter().nth(*index),
                    Some(Value::Tagged(active, held)) if active == *index => held.map(|v| *v),
                    Some(Value::Tagged(..)) if want => {
                        return evaluator.error(range, "the tagged union holds another member");
                    }
                    _ => None,
                };
                Evaluated::new(ty.clone(), selected)
            }
            // An index of a string reads a byte, the ASCII code at the index,
            // as `getc` does (IEEE 1800-2017 §6.16, Table 6-9): an index
            // outside the string or one that is not known reads 0.
            Self::StringByte(index) => Evaluated::new(
                DataType::Vector(VectorType::scalar(ElementType::Byte)),
                match value {
                    Some(Value::Str(bytes)) if want => {
                        let (bits, sign) = string_byte(&bytes, *index);
                        Some(Value::Int(bits, sign))
                    }
                    _ => None,
                },
            ),
            Self::FixedSlice(ty) => Evaluated::new(ty.clone(), None),
            // A slice of a queue is a queue of the same type with the
            // elements at the indices from its low to its high bound, `$`
            // the last one; a range that names no element the queue holds
            // gives a queue that holds none (IEEE 1800-2017 §7.10.1). The
            // slice is a value of its own and shares nothing with the
            // queue.
            Self::Slice(low, high) => {
                let selected = match value {
                    Some(Value::Array(elements)) => {
                        let (Some(low), Some(high)) =
                            (low.index(elements.len()), high.index(elements.len()))
                        else {
                            return Evaluated::new(ty.clone(), None);
                        };
                        let start = low.max(0);
                        let end = high.min(elements.len() as i128 - 1);
                        let range = match (usize::try_from(start), usize::try_from(end)) {
                            (Ok(start), Ok(end)) if start <= end => Some(start..=end),
                            _ => None,
                        };
                        Some(range.map_or_else(Vec::new, |range| elements[range].to_vec()))
                    }
                    _ => None,
                };
                Evaluated::new(ty.clone(), selected.map(Value::Array))
            }
        }
    }
}

/// A bound of a slice of a queue (IEEE 1800-2017 §7.10.1): a constant
/// index, the last element a queue holds, or one that is not known, which
/// arises where no value is read.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Bound {
    Known(i128),
    Last,
    Unknown,
}

impl Bound {
    /// The index the bound names in a queue of `len` elements; `None`
    /// where it is not known.
    pub(crate) fn index(self, len: usize) -> Option<i128> {
        match self {
            Bound::Known(number) => Some(number),
            Bound::Last => Some(len as i128 - 1),
            Bound::Unknown => None,
        }
    }

    /// The position in an array a known index names, if it can name one.
    pub(super) fn position(self) -> Option<usize> {
        match self {
            Bound::Known(number) => usize::try_from(number).ok(),
            Bound::Last | Bound::Unknown => None,
        }
    }
}

/// After resolving the leading names to a value, only dot members and
/// bracket selects can follow. The resolved prefix may itself contain `::`.
pub(super) fn value_selections(
    path: &SyntaxNode,
    bound_names: usize,
) -> impl Iterator<Item = Result<SyntaxNode, (TextRange, &'static str)>> {
    let mut suffix = path.children_with_tokens();
    for _ in 0..bound_names {
        suffix.find(|child| child.kind() == SyntaxKind::PATH_NAME);
    }
    suffix.filter_map(|child| match child.kind() {
        SyntaxKind::PATH_NAME | SyntaxKind::SELECT => child.into_node().map(Ok),
        SyntaxKind::COLON2 => Some(Err((
            child.text_range(),
            "a value cannot be used as the scope of `::`",
        ))),
        _ => None,
    })
}

/// Whether `step`, a select or a name after a value of type `ty`, names a
/// method of it: a name after a string, an enum value or an array does, as
/// `e.next` (IEEE 1800-2017 §6.16, §6.19.5, §7.5.3, §7.10.2), and one after
/// a struct is its member.
pub(super) fn names_method(ty: &DataType, step: &SyntaxNode) -> bool {
    step.kind() == SyntaxKind::PATH_NAME
        && matches!(
            ty,
            DataType::String | DataType::Enum(_) | DataType::Array(_)
        )
}

/// The `$` of a select `[ $ ]`, when its expression is that token alone:
/// the index of the last element a queue holds (IEEE 1800-2017 §7.10.1).
pub(super) fn last_index(expr: &SyntaxNode) -> Option<TextRange> {
    match Evaluator::unwrap(expr) {
        Unwrapped::Token(token) if token.kind() == SyntaxKind::DOLLAR => Some(token.text_range()),
        _ => None,
    }
}

/// Whether `$` is an operand in an index or a slice bound of `select`, as
/// in `q[$ - 1]`, and not alone in one. Nested selects use their own index,
/// and open endpoints of `inside` ranges are independent of any queue length.
pub(super) fn counts_from_last(select: &SyntaxNode) -> bool {
    ast::exprs(select).any(|expr| position_counts_from_last(&expr))
}

/// [`counts_from_last`] for one index or one bound of a slice.
pub(super) fn position_counts_from_last(expr: &SyntaxNode) -> bool {
    if last_index(expr).is_some() {
        return false;
    }
    let mut pending = vec![expr.clone()];
    while let Some(node) = pending.pop() {
        for child in node.children_with_tokens() {
            if node.kind() == SyntaxKind::VALUE_RANGE && is_unbounded_endpoint(&child) {
                continue;
            }
            match child {
                SyntaxElement::Node(node) if node.kind() != SyntaxKind::SELECT => {
                    pending.push(node);
                }
                SyntaxElement::Token(token) if token.kind() == SyntaxKind::DOLLAR => {
                    return true;
                }
                _ => {}
            }
        }
    }
    false
}

/// The `+:` or `-:` of an indexed part-select.
pub(super) fn part_select_operator(select: &SyntaxNode) -> Option<SyntaxKind> {
    select
        .children_with_tokens()
        .filter_map(|element| element.into_token())
        .map(|token| token.kind())
        .find(|kind| matches!(kind, SyntaxKind::PLUS_COLON | SyntaxKind::DASH_COLON))
}

/// How the error at the evaluator's depth limit starts.
const TOO_DEEP: &str = "the expression nests deeper than";

/// What reports a `$` that counted from a length the queue no longer has.
pub(super) const COUNT_CHANGED: &str = "a `$` as an operand in an index of a queue whose length \
     changes before the element is used, in a constant function,";

/// Where a packed selection reads or writes, and how to read its bits.
pub(crate) struct Selection {
    lsb: Option<i128>,
    width: u32,
    sign: Sign,
    two_state: bool,
    tag: Option<Tag>,
}

/// The tag a member of a packed tagged union needs: the union holds it in
/// `width` bits from `lsb`, its most significant ones (IEEE 1800-2017
/// §7.3.2).
pub(crate) struct Tag {
    lsb: u32,
    width: u32,
    value: u32,
    member: String,
}

impl Tag {
    pub(super) fn of(record: &StructType, index: usize) -> Self {
        let width = record.tag_bits();
        Self {
            lsb: record.width() - width,
            width,
            value: u32::try_from(index).unwrap_or(u32::MAX),
            member: record.members[index].name.clone(),
        }
    }

    /// The bits that name this member.
    pub(super) fn bits(&self) -> Vec4 {
        Vec4::from_u128(self.width, u128::from(self.value))
    }

    pub(super) fn lsb(&self) -> u32 {
        self.lsb
    }

    /// Whether the union `base` holds this member; the error of reading or
    /// writing a member it does not hold (§11.9).
    pub(super) fn check(&self, base: &Vec4) -> Result<(), String> {
        let expected = self.bits();
        let mut known = true;
        let mut same = true;
        for bit in 0..self.width {
            let held = base.bit(self.lsb + bit);
            known &= matches!(held, Bit::Zero | Bit::One);
            same &= held == expected.bit(bit);
        }
        let member = &self.member;
        if !known {
            Err(format!(
                "the tagged union has no known tag, and `{member}` is read or written through it"
            ))
        } else if !same {
            Err(format!(
                "the tagged union holds another member than `{member}`"
            ))
        } else {
            Ok(())
        }
    }
}

impl Selection {
    /// The position of a result bit in its immediate base. The caller checks
    /// the base width, which may itself be the result of another selection.
    fn position(&self, bit: u32) -> Option<u32> {
        if bit >= self.width {
            return None;
        }
        u32::try_from(self.lsb?.checked_add(i128::from(bit))?).ok()
    }

    /// The bits of a member of a packed struct: the member's width at the
    /// member's offset from the least significant bit of the struct (IEEE
    /// 1800-2017 §7.2.1). A read outside the base yields `0` where the
    /// member is two-state, else `x`.
    pub(crate) fn member(offset: u32, ty: &DataType) -> Self {
        Self {
            lsb: Some(i128::from(offset)),
            width: ty.bit_width().unwrap_or(0),
            sign: ty.sign().unwrap_or_default(),
            two_state: ty.is_two_state(),
            tag: None,
        }
    }

    /// Checks the tags of the tagged unions the selections of `path` pass
    /// through, from the value `base` they start at.
    pub(crate) fn check_tags(path: &[Self], base: &Vec4) -> Result<(), String> {
        if path.iter().all(|selection| selection.tag.is_none()) {
            return Ok(());
        }
        let mut held = base.clone();
        for selection in path {
            if let Some(tag) = &selection.tag {
                tag.check(&held)?;
            }
            let Value::Int(next, _) = selection.read(&held) else {
                break;
            };
            held = next;
        }
        Ok(())
    }

    pub(crate) fn read(&self, base: &Vec4) -> Value {
        let fill = if self.two_state { Bit::Zero } else { Bit::X };
        let mut selected = Vec4::filled(self.width, fill);
        for bit in 0..self.width {
            if let Some(index) = self.position(bit).filter(|&i| i < base.width()) {
                let value = base.bit(index);
                if !self.two_state || !value.is_unknown() {
                    selected.set_bit(bit, value);
                }
            }
        }
        Value::Int(selected, self.sign)
    }

    /// Map a replacement bit back through every select to the original
    /// variable. A bit outside any intermediate dimension has no destination.
    pub(crate) fn store(path: &[Self], base: &mut Vec4, value: &Vec4) {
        // A select inside a two-state member still writes its two-state bits,
        // even when the enclosing packed struct also has four-state members.
        let two_state = path.iter().any(|selection| selection.two_state);
        for bit in 0..value.width() {
            let index = path
                .iter()
                .rev()
                .try_fold(bit, |i, select| select.position(i));
            if let Some(index) = index.filter(|&i| i < base.width()) {
                let result = value.bit(bit);
                base.set_bit(
                    index,
                    if two_state && result.is_unknown() {
                        Bit::Zero
                    } else {
                        result
                    },
                );
            }
        }
    }
}

/// The whole expression, through its wrapper and grouping parentheses.
pub(super) fn whole_expression<T: AstNode>(expression: &SyntaxNode) -> Option<T> {
    let mut node = expression.clone();
    // Each pass strips one pair of parentheses, which the parser bounds.
    for _ in 0..1024 {
        let Unwrapped::Node(inner) = Evaluator::unwrap(&node) else {
            return None;
        };
        if inner.kind() == SyntaxKind::PAREN_EXPR {
            node = ast::ParenExpr::from_syntax(inner).inner()?;
            continue;
        }
        return T::cast(inner);
    }
    None
}

pub(super) fn variable_read(name: &str) -> String {
    format!("`{name}` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums")
}

/// The error of reading a parameter port that writes neither a type nor a
/// default value (IEEE 1800-2017 §A.1.3.1, §6.20.1): an instance gives it
/// its type and its value, and the flat scope sees no instance.
pub(super) fn undetermined_parameter_read(name: &str) -> String {
    format!("`{name}` is a parameter port with neither a type nor a default value: an instance gives it its type and its value, and neither is known here")
}

pub(super) fn path_name_range(node: &SyntaxNode) -> TextRange {
    node.child_node(SyntaxKind::PATH_NAME)
        .and_then(|name| name.first_token())
        .map_or(node.text_range(), |token| token.text_range())
}

pub(crate) fn specparam_read(name: &str) -> String {
    format!("`{name}` is a specparam: its value is unavailable in this constant expression")
}

impl Evaluator<'_> {
    /// Types `node`, and evaluates it when `want` is set, in the `ctx` its
    /// context gives it. The depth is bounded: a deeper expression is
    /// reported, never allowed to overflow the stack.
    pub(crate) fn eval(&mut self, node: &SyntaxNode, ctx: Context, want: bool) -> Evaluated {
        self.eval_in(node, ctx, want, None)
    }

    /// Only parentheses, the arms of a conditional and the corners of a
    /// min:typ:max pass on an array target (§10.8). Every ordinary operand
    /// enters through `eval`, including the items inside the braces.
    pub(super) fn eval_in(
        &mut self,
        node: &SyntaxNode,
        ctx: Context,
        want: bool,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        if let Some(error) = self.recovered_expression(node) {
            return error;
        }
        let depth = self.spendings.depth.get();
        if depth >= self.options.max_depth {
            return self.depth_error(node.text_range());
        }
        self.spendings.depth.set(depth + 1);
        let result = match Evaluator::unwrap(node) {
            Unwrapped::Node(inner) => {
                if self.shared_reads.is_some() {
                    self.read_shared_node(&inner, ctx, want, array)
                } else {
                    self.eval_node(&inner, ctx, want, array)
                }
            }
            Unwrapped::Token(token) => self.token(&token, ctx),
            Unwrapped::Empty(range) => self.error(range, "the expression is empty"),
        };
        self.spendings.depth.set(depth);
        result
    }

    /// Whether `message` is the one [`Self::depth_error`] reports, which
    /// says nothing about the expression itself.
    pub(crate) fn is_depth_error(message: &str) -> bool {
        message.starts_with(TOO_DEEP)
    }

    pub(super) fn depth_error(&mut self, range: TextRange) -> Evaluated {
        self.diags.evaluation_limited = true;
        if self.spendings.depth_reported.replace(true) {
            return Self::poison();
        }
        self.error(
            range,
            format!("{TOO_DEEP} {} levels", self.options.max_depth),
        )
    }

    /// Evaluate a mixed `inside` selector at each required width and sign,
    /// or a pattern entry at each queue bound. Reuse self-determined
    /// operands, including calls, across those contexts.
    fn read_shared_node(
        &mut self,
        node: &SyntaxNode,
        ctx: Context,
        want: bool,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        // Braces and expressions that pass the target on (§10.8) must see
        // the destination bounds before e.g. comparing conditional arms.
        if array.is_some()
            && (Self::array_braces(node)
                || matches!(
                    node.kind(),
                    SyntaxKind::PAREN_EXPR
                        | SyntaxKind::CONDITIONAL_EXPR
                        | SyntaxKind::MIN_TYP_MAX
                        | SyntaxKind::ASSIGN_PATTERN
                ))
        {
            return self.eval_node(node, ctx, want, array);
        }
        let context = match node.kind() {
            SyntaxKind::CALL
            | SyntaxKind::CAST_EXPR
            | SyntaxKind::TYPED_ASSIGN_PATTERN
            | SyntaxKind::INSIDE_EXPR
            | SyntaxKind::STREAM_CONCAT => SELF,
            // A method on an expression, such as `(a).sum with (item)`,
            // has the same self-determined result as a call on a path.
            SyntaxKind::MEMBER_EXPR
                if node.children().any(|child| {
                    matches!(child.kind(), SyntaxKind::ARG_LIST | SyntaxKind::WITH_CLAUSE)
                }) =>
            {
                SELF
            }
            _ => ctx,
        };
        let key = SharedRead {
            range: node.text_range(),
            context,
            want,
            declaration_scope: std::ptr::eq(self.scope, self.constant_scope),
            value_probe: self.value_probe,
            in_type_reference: self.in_type_reference,
        };
        let reads = self.shared_reads.as_ref().unwrap().clone();
        if let Some(value) = reads.borrow().get(&key).and_then(|entries| {
            entries
                .iter()
                .find(|(syntax, _)| syntax == node)
                .map(|(_, value)| value.clone())
        }) {
            return value;
        }
        let errors = self.diags.error_count();
        let value = self.eval_node(node, context, want, array);
        if value.ty != DataType::Error
            && (!want || value.value.is_some())
            && self.diags.error_count() == errors
        {
            reads
                .borrow_mut()
                .entry(key)
                .or_default()
                .push((node.clone(), value.clone()));
        }
        value
    }

    // Every level of an operator chain keeps this frame until its operands
    // return. Keep temporaries specific to one expression kind in its helper.
    fn eval_node(
        &mut self,
        node: &SyntaxNode,
        ctx: Context,
        want: bool,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        let kind = ast::expr_kind(node.clone());
        match &kind {
            Some(ExprKind::Number(number)) => self.number(number, ctx, want),
            Some(ExprKind::Path(path)) => self.path(path, ctx, want),
            Some(ExprKind::Unary(unary)) => self.unary(unary, ctx, want),
            Some(ExprKind::Binary(binary)) => self.binary(binary, ctx, want),
            Some(ExprKind::Conditional(conditional)) => {
                self.conditional(conditional, ctx, want, array)
            }
            Some(braces @ (ExprKind::Concat(_) | ExprKind::Replication(_))) => {
                self.braces(braces.syntax(), ctx, want, array)
            }
            Some(ExprKind::Call(call)) => self.call_in_expression(call, ctx, want),
            // A path holds the members and selects of a variable. These
            // follow the value of another expression.
            Some(ExprKind::Member(member)) => Evaluated {
                method_result: true,
                ..self.member_of_value(member, ctx, want, false)
            },
            Some(ExprKind::Select(select)) => Evaluated {
                method_result: true,
                ..self.select_of_value(select, ctx, want)
            },
            Some(ExprKind::Paren(paren)) => match paren.inner() {
                Some(inner) => self.eval_in(&inner, ctx, want, array),
                None => self.error(paren.syntax().text_range(), "the parentheses are empty"),
            },
            Some(ExprKind::MinTypMax(min_typ_max)) => {
                self.min_typ_max(min_typ_max, ctx, want, array)
            }
            Some(ExprKind::Cast(cast)) => self.cast(cast, want),
            Some(ExprKind::TypedPattern(typed)) => self.typed_pattern(typed, want),
            Some(ExprKind::Tagged(tagged)) => self.tagged_in_expression(tagged, ctx, want),
            Some(ExprKind::Pattern(pattern)) => self.pattern_in_expression(pattern, ctx, want),
            Some(ExprKind::Type(reference)) => self.type_in_expression(reference.syntax()),
            Some(ExprKind::Inside(inside)) => self.inside(inside, want),
            Some(ExprKind::Streaming(streaming)) => self.streaming(streaming, want),
            Some(ExprKind::Macro(macro_item)) => self.unsupported(
                macro_item.syntax().text_range(),
                "a text macro in an expression",
            ),
            Some(ExprKind::New(new)) if new.size().is_some() => {
                self.error(new.syntax().text_range(), MISPLACED_NEW)
            }
            Some(other) => self.unsupported(
                other.syntax().text_range(),
                match other {
                    ExprKind::Matches(_) => "a `matches` expression",
                    ExprKind::New(_) => "`new`",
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

    fn type_in_expression(&mut self, node: &SyntaxNode) -> Evaluated {
        if !self.in_type_reference {
            return self.error(node.text_range(), TYPE_AS_VALUE);
        }
        Evaluated::from_type(self.type_reference(node))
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

    /// A constant bound in a range declaration or select.
    pub(super) fn range_bound(&mut self, node: &SyntaxNode) -> Index {
        self.index(node).into_position(node)
    }

    /// In a runtime expression the packed bounds and indexed width still
    /// require constants (§11.5.1). Keep the location of a variable read
    /// even when the read is inside a called function (§13.4.3).
    fn packed_bound(&mut self, node: &SyntaxNode) -> Index {
        let start = self.diags.runtime_reads();
        let outer = std::mem::replace(&mut self.in_select_bound, true);
        let index = self.range_bound(node);
        self.in_select_bound = outer;
        if self.at_run_time {
            self.diags.mark_select_bound_reads(start);
        }
        index
    }

    /// Reads a constant index expression on its own.
    pub(crate) fn index(&mut self, node: &SyntaxNode) -> Index {
        let value_probe = std::mem::take(&mut self.value_probe);
        let index = self.index_element(&SyntaxElement::Node(node.clone()));
        self.value_probe = value_probe;
        index
    }

    /// Reads a constant index expression on its own, from an operand.
    pub(crate) fn index_element(&mut self, node: &SyntaxElement) -> Index {
        self.index_element_for(node, true).unwrap_or_else(|_| {
            self.diags
                .error(node.text_range(), "the number is too large for an index");
            Index::Broken
        })
    }

    /// Reads an index that is only typed, not evaluated, when `want` is not
    /// set: a bit-select of a variable by a variable is typed without a value.
    pub(crate) fn index_for(&mut self, node: &SyntaxNode, want: bool) -> Index {
        // An index outside i128 is outside every representable declared range.
        self.index_element_for(&SyntaxElement::Node(node.clone()), want)
            .unwrap_or(Index::Unknown)
            .into_position(node)
    }

    /// Whether `node` is an unbased literal reached through grouping
    /// parentheses and the context-determined unary `+`, `-` and `~` alone
    /// (Table 5-22), which pass their context to the operand. The width is
    /// decided by what the index is, not by how its first token is spelled.
    pub(crate) fn is_unbased_in_context(node: &SyntaxNode) -> bool {
        // Iterative over a finite tree, so no depth bound is needed here: the
        // evaluator reports its own configured limit when the nesting reaches it.
        let mut node = node.clone();
        loop {
            let Unwrapped::Node(inner) = Self::unwrap(&node) else {
                return false;
            };
            node = inner;
            match node.kind() {
                SyntaxKind::PAREN_EXPR => match ast::ParenExpr::from_syntax(node.clone()).inner() {
                    Some(inner) => node = inner,
                    None => return false,
                },
                SyntaxKind::UNARY_EXPR => {
                    let unary = ast::UnaryExpr::from_syntax(node.clone());
                    if !matches!(unary.op().unwrap_or_default(), "+" | "-" | "~") {
                        return false;
                    }
                    match operands(&node).as_slice() {
                        [SyntaxElement::Node(inner)] => node = inner.clone(),
                        _ => return false,
                    }
                }
                _ => {
                    return node
                        .first_token()
                        .is_some_and(|token| token.kind() == SyntaxKind::UNBASED)
                        && node.children_with_tokens().count() == 1;
                }
            }
        }
    }

    /// The size of a `new`, read in the context of the `longint` it is
    /// (IEEE 1800-2017 §7.5.1): its operands take 64 bits before any
    /// arithmetic, so a sum of narrow operands does not wrap.
    pub(crate) fn new_size_for(&mut self, node: &SyntaxNode, want: bool) -> Index {
        let ctx = Context {
            width: Some(64),
            ..SELF
        };
        let mut evaluated = self.value_of_node(node, ctx, want);
        // The size is converted to the signed 64 bits of the `longint`: the
        // bits above the 64th are dropped, so `65'h1_0000_0000_0000_0003` is 3.
        if evaluated.ty.is_integral() {
            if let Some(Value::Int(bits, sign)) = &evaluated.value {
                if bits.is_two_state() {
                    evaluated.value = Some(Value::Int(bits.resized(64, *sign), Sign::Signed));
                }
            }
        }
        self.index_of(evaluated, &SyntaxElement::Node(node.clone()), want)
            .unwrap_or(Index::Unknown)
    }

    /// Reads the index of a string through `getc_index`, the one reading of
    /// it: elaboration reads the whole of `S[i]` through this evaluator, as
    /// it reads a constant function, so no other evaluator reads the index.
    /// `Str[index]` is equivalent to `getc` (IEEE 1800-2017 §6.16,
    /// Table 6-9), whose argument is an `int` (§6.16.3): the index is cut
    /// to 32 signed bits before it is read, so the bits above the 32nd are
    /// dropped, known or not, and an unknown bit among the 32 kept makes
    /// the index unknown. An unbased literal (`'1`) takes the width of that
    /// `int`; any other index is self-determined, as the index of a
    /// bit-select is (§11.6.1).
    fn string_index_for(&mut self, node: &SyntaxNode, want: bool) -> Index {
        let unbased = Self::is_unbased_in_context(node);
        let ctx = if unbased {
            Context {
                width: Some(GETC_INDEX_WIDTH),
                ..SELF
            }
        } else {
            SELF
        };
        // A type is not a value: `S[Idx]` is diagnosed at the index, as `getc(Idx)` is.
        let mut evaluated = self.value_of_node(node, ctx, want);
        if evaluated.ty.is_integral() {
            if let Some(Value::Int(bits, sign)) = &evaluated.value {
                let Some(number) = getc_index(bits, *sign) else {
                    return Index::Unknown;
                };
                evaluated.value = Some(Value::int(number, GETC_INDEX_WIDTH, Sign::Signed));
            }
        }
        // An index of 32 bits is inside i128.
        self.index_of(evaluated, &SyntaxElement::Node(node.clone()), want)
            .unwrap_or(Index::Unknown)
    }

    /// The key of an entry of an assignment pattern (IEEE 1800-2017
    /// §10.9.1): a constant index, read as a constant whatever is asked of
    /// the pattern's values. A keyword, a type's name and a type's name
    /// followed by dimensions are resolved as type keys before a key comes
    /// here, so a type reached this way is one written in a form the
    /// pattern does not read.
    pub(crate) fn pattern_key(&mut self, node: &SyntaxNode) -> Index {
        let element = SyntaxElement::Node(node.clone());
        let evaluated = self.in_scope(self.constant_scope).eval(node, SELF, true);
        if evaluated.is_type {
            self.unsupported(
                node.text_range(),
                "a type as the key of an assignment pattern, in a form the pattern does not read",
            );
            return Index::Broken;
        }
        self.index_of(evaluated, &element, true)
            .unwrap_or_else(|_| {
                self.diags
                    .error(node.text_range(), "the number is too large for an index");
                Index::Broken
            })
            .into_position(node)
    }

    /// Reads a constant index expression from an operand: an index to
    /// select with, or the nearest i128 endpoint on overflow.
    fn index_element_for(&mut self, node: &SyntaxElement, want: bool) -> Result<Index, i128> {
        let evaluated = self.value_of_element(node, SELF, want);
        self.index_of(evaluated, node, want)
    }

    /// The index a read expression names. An error carries the nearest
    /// i128 endpoint for a known number outside the representable range.
    /// A queue slice can clip that endpoint to its range, an element select
    /// can read its default, and a declaration can diagnose the overflow.
    fn index_of(
        &mut self,
        evaluated: Evaluated,
        node: &SyntaxElement,
        want: bool,
    ) -> Result<Index, i128> {
        if evaluated.ty == DataType::Error {
            return Ok(Index::Broken);
        }
        if let Err(message) = index_type(&evaluated.ty) {
            self.diags.error(node.text_range(), message);
            return Ok(Index::Broken);
        }
        let Some(value) = evaluated.value else {
            return Ok(if want { Index::Broken } else { Index::Unknown });
        };
        let Value::Int(bits, sign) = value else {
            return Ok(Index::Broken);
        };
        Ok(match index_number(&bits, sign)? {
            Some(number) => Index::Known { number },
            None => Index::Unknown,
        })
    }

    // ---- leaves ---------------------------------------------------------------

    pub(crate) fn token(&mut self, token: &SyntaxToken, ctx: Context) -> Evaluated {
        if token.kind() == SyntaxKind::STRING {
            return self.string_literal(token, ctx);
        }
        if let Some(last) = self
            .queue_last
            .filter(|_| token.kind() == SyntaxKind::DOLLAR)
        {
            // A queue holds far fewer elements than an `int` counts.
            let value = last.map(|last| Value::Int(Vec4::from_u64(32, last as u64), Sign::Signed));
            return self.leaf(DataType::int(), value, ctx);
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

    fn number(&mut self, number: &ast::Number, ctx: Context, want: bool) -> Evaluated {
        let node = number.syntax();
        let unbased = node
            .first_token()
            .is_some_and(|token| token.kind() == SyntaxKind::UNBASED);
        if unbased {
            return self.unbased(node, ctx);
        }
        if number.is_time_literal() {
            return self.time_literal(number, want);
        }
        if number.is_real() {
            let text = node.first_token_text().unwrap_or_default();
            return match literal::real(text) {
                Some(real) => Evaluated::new(DataType::real(), Some(Value::Real(real))),
                None => self.error(node.text_range(), format!("`{text}` is not a real number")),
            };
        }
        match literal::integral_number(number) {
            Ok(read) => Evaluated {
                state: OperandState::Literal,
                ..self.integral(read.value, read.width, read.sign, ctx)
            },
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
        Evaluated {
            state: OperandState::Literal,
            ..Evaluated::new(
                DataType::logic(),
                Some(Value::Int(Vec4::filled(width, bit), Sign::Unsigned)),
            )
        }
    }

    /// A time literal `10ns`: a realtime, in the unit of the scope's scale of
    /// time and rounded to its precision (IEEE 1800-2017 §5.8).
    fn time_literal(&mut self, number: &ast::Number, want: bool) -> Evaluated {
        let node = number.syntax();
        let Some(unit_text) = number.time_unit() else {
            return self.error(node.text_range(), "the time literal has no unit");
        };
        let Some(unit) = TimeUnit::parse(unit_text) else {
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
        // Typing the literal alone does not depend on the scale.
        let value = want.then(|| Value::Real(self.time_scale().in_unit(amount, unit)));
        Evaluated::new(DataType::realtime(), value)
    }

    /// A string literal: an unsigned constant of eight bits a character,
    /// and the one NUL character, eight bits of zero, for a literal of zero
    /// characters (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9).
    pub(crate) fn string_literal(&mut self, token: &SyntaxToken, ctx: Context) -> Evaluated {
        let read = iapyx_syntax::string::unescape(token.text());
        if let Some(report) = self.on_undefined_escape {
            for escape in read.undefined {
                report(token.text_range(), escape);
            }
        }
        let mut bytes = read.bytes;
        if bytes.is_empty() {
            bytes.push(0);
        }
        let max_bytes = (literal::MAX_WIDTH / 8) as usize;
        if bytes.len() > max_bytes {
            return self.error(token.text_range(), "a string literal is too long");
        }
        let width = 8 * bytes.len() as u32;
        let value = integral_leaf(Value::byte_string_bits(&bytes), width, Sign::Unsigned, ctx);
        Evaluated::new(
            DataType::Vector(VectorType::of_width(width, Sign::Unsigned)),
            Some(value),
        )
    }

    /// After separating member selections from a name, a dot in the
    /// remaining path denotes hierarchy. Only `::` can qualify a name
    /// inside the operand of a type reference (§6.23).
    pub(super) fn hierarchical_type_reference(&mut self, path: &SyntaxNode) -> Option<Evaluated> {
        (self.in_type_reference
            && path
                .children_with_tokens()
                .any(|child| child.kind() == SyntaxKind::DOT))
        .then(|| {
            self.error(
                path.text_range(),
                "a type reference shall not contain a hierarchical name",
            )
        })
    }

    /// Check a dotted value or callee before looking up a binding for the
    /// whole path. A type reference has its own diagnostic (§6.23).
    pub(super) fn hierarchical_constant_reference(
        &mut self,
        path: &SyntaxNode,
    ) -> Option<Evaluated> {
        let message = super::scope::hierarchical_name_error(path, |name| {
            self.scope.is_hierarchical_receiver(name)
        })?;
        Some(
            self.hierarchical_type_reference(path)
                .unwrap_or_else(|| self.error(path.text_range(), message)),
        )
    }

    fn call_in_expression(&mut self, call: &ast::Call, ctx: Context, want: bool) -> Evaluated {
        let Some(ty) = call
            .callee()
            .and_then(|callee| self.resolved_type(callee.syntax(), want))
        else {
            return self.call(call, want);
        };
        if !want {
            self.check_resolved_inputs(call);
        }
        self.leaf(ty, None, ctx)
    }

    /// Elaboration resolved the callee in its instance. Check each
    /// supplied input in the caller's scope, as for a local function
    /// (IEEE 1800 §13.5.1). Binding handles the other directions.
    fn check_resolved_inputs(&mut self, call: &ast::Call) {
        for argument in Self::arguments(call) {
            let node = argument.syntax();
            let Some(target) = self.resolved_type(node, false) else {
                continue;
            };
            let source = self.argument_typed(&argument, &target, false);
            if source.incompatible_assignment(&target, false) {
                self.cannot_take(node.text_range(), node.text(), &source.ty, &target);
            }
        }
    }

    /// The type elaboration resolved for a path or input. An optional
    /// constant fold can fall back to that type when it needs a runtime value.
    fn resolved_type(&mut self, path: &SyntaxNode, want: bool) -> Option<DataType> {
        let (_, ty) = self.hierarchical.iter().find(|(node, _)| node == path)?;
        if !want {
            return Some(ty.clone());
        }
        if self.value_probe == Some(ValueProbe::DeclarationConstant) {
            self.diags.runtime_value_error(
                path.text_range(),
                "a hierarchical name requires a runtime value".to_owned(),
            );
            return Some(DataType::Error);
        }
        None
    }

    /// A path: a name with its scope, its member selects and its bit, part
    /// and index selects.
    fn path(&mut self, path: &ast::PathExpr, ctx: Context, want: bool) -> Evaluated {
        // `$unit::P` (§3.12.1) and a resolved hierarchical path such
        // as `$root.top.a` start with a system identifier but name data.
        if path.is_system()
            && path.name() != Some("$unit")
            && !self
                .hierarchical
                .iter()
                .any(|(node, _)| node == path.syntax())
        {
            return self.system_function(path, None, want);
        }
        self.read_path(path, ctx, want, None)
    }

    /// Read a path, optionally keeping the resolved variable and selections
    /// for a later read after a call has changed the frame.
    pub(super) fn read_path<'p>(
        &mut self,
        path: &'p ast::PathExpr,
        ctx: Context,
        want: bool,
        saved: Option<&mut Option<ReadPath<'p>>>,
    ) -> Evaluated {
        if want {
            if let Some(result) =
                dotted_method_name(path).and_then(|name| self.enum_query(path, &name, None))
            {
                return self.leaf(result.ty, result.value, ctx);
            }
        }
        // A pop written without its parentheses writes its queue before the
        // path that names it is read (IEEE 1800-2017 Annex A.8.2, §7.10.2).
        if let Some(popped) = self.bare_array_write(path, want) {
            return Evaluated {
                method_result: true,
                ..self.leaf(popped.ty, popped.value, ctx)
            };
        }
        self.resolve_path(path, ctx, want, None, saved, false)
    }

    /// An enum query can read the type of a receiver without evaluating it.
    pub(super) fn enum_query(
        &mut self,
        path: &ast::PathExpr,
        name: &SyntaxNode,
        call: Option<&ast::Call>,
    ) -> Option<Evaluated> {
        let method = EnumMethod::type_query(identifier_key(name.first_token_text()?))?;
        // A binding of the whole path takes precedence over a bare method.
        if call.is_none() && path.selects().next().is_none() {
            let segments: Vec<_> = path.segments().collect();
            let names: Vec<_> = segments.iter().map(String::as_str).collect();
            if self.scope.lookup_type(&names).is_some() {
                return None;
            }
        }
        let receiver = self.path_before(path, false, Some(name));
        if receiver.ty == DataType::Error {
            return Some(receiver);
        }
        if !matches!(receiver.ty, DataType::Enum(_)) || receiver.is_type {
            return None;
        }
        Some(self.method_call(
            receiver,
            Method::Enum(method),
            name,
            call.map_or_else(|| MethodCall::bare(name), MethodCall::from),
            true,
            None,
        ))
    }

    /// The name a path starts with, read whole as a value on its own.
    /// Elaboration asks here for the constant a name on its own denotes
    /// (`crate::elab::plan::hierarchy::const_fn`).
    pub(crate) fn path_name(&mut self, path: &SyntaxNode) -> Evaluated {
        match ast::PathExpr::cast(path.clone()) {
            Some(expr) if expr.is_system() && expr.name() != Some("$unit") => {
                self.system_function(&expr, None, true)
            }
            Some(expr) => self.path_before(&expr, true, None),
            None => self.error(path.text_range(), "this expression is not a name"),
        }
    }

    /// [`Self::path`] with its selects read only up to `before`: a name of
    /// the path that the method called on what precedes it writes, as the
    /// `len` of `s.len()` (IEEE 1800-2017 §6.16, §6.19.5).
    pub(super) fn path_before(
        &mut self,
        path: &ast::PathExpr,
        want: bool,
        before: Option<&SyntaxNode>,
    ) -> Evaluated {
        self.resolve_path(path, SELF, want, before, None, false)
    }

    /// The declared type of an assignment target, checked without reading
    /// its value. A method result or a queue slice is not a writable path.
    pub(super) fn type_of_write_target(&mut self, path: &ast::PathExpr) -> DataType {
        self.resolve_path(path, SELF, false, None, None, true).ty
    }

    /// Only uninterrupted names before the selection boundary can identify a
    /// binding. A method name after the receiver cannot extend that binding.
    pub(super) fn path_binding_names<'p>(
        &self,
        node: &'p SyntaxNode,
        before: Option<&SyntaxNode>,
    ) -> Vec<&'p str> {
        node.children_with_tokens()
            .take_while(|child| {
                child.kind() != SyntaxKind::SELECT
                    && !matches!(child, SyntaxElement::Node(part) if Some(part) == before)
                    && !(self.in_type_reference && child.kind() == SyntaxKind::DOT)
            })
            .filter_map(SyntaxElement::into_node)
            .filter(|child| child.kind() == SyntaxKind::PATH_NAME)
            .filter_map(|child| Some(node.text_at(child.first_token()?.text_range())))
            .collect()
    }

    /// Find the binding with the longest matching prefix of the names.
    pub(super) fn lookup_path_binding(
        &self,
        names: &[&str],
        want: bool,
    ) -> Option<(usize, Binding)> {
        for len in (1..=names.len()).rev() {
            let binding = if want {
                self.scope.lookup(&names[..len])
            } else {
                self.scope.lookup_type(&names[..len])
            };
            if let Some(binding) = binding {
                return Some((len, binding));
            }
        }
        None
    }

    /// Save the resolved path when a method argument can mutate its receiver.
    pub(super) fn resolve_path<'p>(
        &mut self,
        path: &'p ast::PathExpr,
        ctx: Context,
        want: bool,
        before: Option<&SyntaxNode>,
        saved: Option<&mut Option<ReadPath<'p>>>,
        write_target: bool,
    ) -> Evaluated {
        let node = path.syntax();
        let resolved = if !write_target && before.is_none() {
            self.resolved_type(node, want)
        } else {
            None
        };
        let names = if resolved.is_none() {
            self.path_binding_names(node, before)
        } else {
            Vec::new()
        };
        if let Some((name, message)) = names.first().and_then(|name| {
            let message = self.scope.reference_error(name, node.text_range())?;
            Some((*name, message))
        }) {
            if message != undetermined_parameter_read(name) {
                return self.error(node.text_range(), message);
            }
            self.diags.undetermined_read(path_name_range(node), message);
            // The receiver's type is unknown. The index expressions still
            // resolve their own names, including calls in those expressions.
            for index in path.selects().flat_map(|select| ast::exprs(&select)) {
                if self.checking_parameter_reads {
                    self.eval(&index, SELF, false);
                } else {
                    self.check_parameter_reads(&index, None, want);
                }
            }
            return Self::poison();
        }
        if resolved.is_none() {
            if let Some(error) = self.hierarchical_constant_reference(node) {
                return error;
            }
        }
        let previous = self.lookup_site.and_then(|site| {
            site.replace(Some(LookupSite {
                path: node.clone(),
                type_reference: self.in_type_reference && !want,
                diagnosed: false,
            }))
        });
        // A resolved hierarchical name consumes the whole path prefix,
        // including any instance indices. It has no lexical lookup key.
        let found = match resolved {
            Some(ty) => Some((
                node.child_nodes(SyntaxKind::PATH_NAME).count(),
                None,
                Binding::Value { ty, value: None },
            )),
            None => self
                .lookup_path_binding(&names, want)
                .map(|(len, binding)| (len, Some(&names[..len]), binding)),
        };
        if let Some(site) = self.lookup_site {
            let current = site.replace(previous);
            if found.is_none() && current.is_some_and(|lookup| lookup.diagnosed) {
                return Self::poison();
            }
        }
        let Some((bound_names, scope_key, binding)) = found else {
            // A name in another scope, `top.u1.p` or `pkg::T`, is for name
            // resolution to find; the flat scopes here do not read it.
            return if let Some(error) = self.hierarchical_type_reference(node) {
                error
            } else if self.scope.is_constant_function() {
                self.error(
                    node.text_range(),
                    "a constant function shall not read a hierarchical name",
                )
            } else if path.segments().count() > 1 {
                if !want
                    && self.initializer_calls.is_some()
                    && self.scope.declaring_scope().is_some()
                {
                    // A flat scope cannot resolve this name. Leave it for
                    // elaboration while checking the rest of the runtime body.
                    Self::poison()
                } else {
                    self.unsupported(node.text_range(), "a name in another scope")
                }
            } else {
                // The body of a constant function refuses a name that is no
                // value to read, as a genvar outside its loop, as what it is.
                let name = names.first().copied().unwrap_or_default();
                let non_value = self
                    .scope
                    .is_constant_function()
                    .then(|| self.scope.non_value_error(name))
                    .flatten();
                self.error(
                    node.text_range(),
                    non_value.unwrap_or_else(|| format!("`{name}` is not a name this scope knows")),
                )
            };
        };
        if write_target
            && (!matches!(&binding, Binding::Value { value: None, .. })
                || matches!(scope_key, Some([name]) if matches!(
                    self.scope.constant_name(name),
                    ConstantName::ConstantOrType | ConstantName::Specparam
                )))
        {
            return self.error(
                node.text_range(),
                "the assignment target shall be a variable",
            );
        }
        let is_type_binding = matches!(binding, Binding::Type(_));
        let (mut ty, mut value) = match binding {
            Binding::Type(ty) if bound_names == names.len() => {
                let ty = if self.in_type_reference {
                    if node.child_nodes(SyntaxKind::PATH_NAME).count() > bound_names {
                        return self.error(
                            node.text_range(),
                            "a member of a type must be qualified with `::`",
                        );
                    }
                    self.referenced_named_type(ty, path)
                } else {
                    ty
                };
                return Evaluated::from_type(ty);
            }
            Binding::Type(ty) => {
                let [member] = &names[bound_names..] else {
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
                let key = identifier_key(member);
                let Some(name) = enumeration
                    .names
                    .iter()
                    .find(|name| identifier_key(&name.name) == key)
                else {
                    return self.error(
                        node.text_range(),
                        format!("`{member}` is not a name of the enum `{ty}`"),
                    );
                };
                let value = Value::Int(name.value.clone(), enumeration.sign());
                (ty, Some(value))
            }
            Binding::Value { ty, value } => {
                if let Some(key) = scope_key.filter(|_| value.is_none() && want) {
                    let name = key.join(".");
                    if self.scope.constant_name(&name) == ConstantName::Specparam {
                        return self.error(node.text_range(), specparam_read(&name));
                    }
                    self.diags
                        .runtime_value_error(node.text_range(), variable_read(&name));
                    return Self::poison();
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
        let rest = bound_names + usize::from(is_type_binding);
        // A packed select that leaves a scalar bit permits no further
        // bracket. An unpacked element or a slice with dimensions can be
        // selected again (IEEE 1364-2005 §5.2.1, Annex A.8.4; IEEE 1800-2017 §11.5.1).
        let mut bit = false;
        let mut method_result = false;
        // A call in a selector or a subsequent method argument can change
        // the frame. Keep the resolved selectors to read its current value.
        let mut holder = scope_key
            .filter(|_| {
                want && self.pops.is_some()
                    && !is_type_binding
                    && (saved.is_some() || path.selects().any(|select| contains_call(&select)))
            })
            .map(|key| ReadPath {
                names: key.to_vec(),
                steps: Vec::new(),
            });
        for (position, step) in value_selections(node, rest).enumerate() {
            let child = match step {
                Ok(child) => child,
                Err((range, message)) => return self.error(range, message),
            };
            if before == Some(&child) {
                break;
            }
            // Only a direct `v.index` queries the iterator (§7.12.4). Read
            // it as a member even in type references, where a dot cannot
            // extend the name of a binding (§6.23).
            if let (0, Some([name]), SyntaxKind::PATH_NAME) = (position, scope_key, child.kind()) {
                if let Some(index) =
                    self.index_of_iterator(name, &child, &MethodCall::bare(&child), want)
                {
                    if index.ty == DataType::Error {
                        return index;
                    }
                    if write_target {
                        return self.error(
                            node.text_range(),
                            "the assignment target shall be a variable",
                        );
                    }
                    holder = None;
                    method_result = true;
                    ty = index.ty;
                    value = index.value;
                    continue;
                }
            }
            if bit && child.kind() == SyntaxKind::SELECT {
                return self.repeated_bit_select(&child);
            }
            let packed = ty.is_integral();
            method_result |= names_method(&ty, &child);
            // A constant of the scope: its `$` is constant too.
            let constant = !is_type_binding
                && scope_key.is_some_and(|key| {
                    matches!(
                        self.constant_scope.lookup(key),
                        Some(Binding::Value { value: Some(_), .. })
                    )
                });
            let selected = self.select_of(
                &ty,
                value,
                &mut holder,
                &child,
                want,
                write_target.then_some(node.text_range()),
                constant,
            );
            if selected.ty == DataType::Error {
                return selected;
            }
            bit = child.kind() == SyntaxKind::SELECT && packed && selects_one_bit(&selected.ty);
            ty = selected.ty;
            value = selected.value;
        }
        if let Some(saved) = saved {
            *saved = holder;
        }
        let mut result = self.leaf(ty, value, ctx);
        result.bit_selected = bit;
        result.method_result = method_result;
        result
    }

    /// What a name after a value of type `ty` selects (IEEE 1800-2017 §6.7,
    /// §7.2.1): the bits of a member of a packed struct, at the member's
    /// offset, or a member of an unpacked struct, at its index. `Err`
    /// carries the error a select reports: the methods of a real are not
    /// read yet, a name after a string, an enum value or an array is a
    /// method of it, and a value of another type has no members. A type
    /// that is none stands for a read that reported already: the member
    /// is not reported again, and the placeholder is never named.
    pub(crate) fn member_selection(
        &mut self,
        ty: &DataType,
        node: &SyntaxNode,
    ) -> Result<Selected, Evaluated> {
        let segment = node.first_token_text().unwrap_or_default();
        let DataType::Struct(record) = ty else {
            return Err(match ty {
                DataType::Error => Self::poison(),
                DataType::String
                | DataType::Enum(_)
                | DataType::Real(_)
                | DataType::Array(_)
                | DataType::Chandle
                | DataType::Event => self.unsupported(
                    node.text_range(),
                    format!("a method of a value of type `{ty}`"),
                ),
                _ => self.error(
                    node.text_range(),
                    format!("`{ty}` has no member `{segment}`"),
                ),
            });
        };
        let Some(index) = record.member_index(segment) else {
            return Err(self.error(
                node.text_range(),
                format!("`{ty}` has no member `{segment}`"),
            ));
        };
        let member = &record.members[index];
        let member_type = member.ty.clone();
        if member_type == DataType::Void {
            return Err(self.error(
                node.text_range(),
                format!("`{segment}` is a `void` member, which holds no value"),
            ));
        }
        if record.packed {
            let mut selection = Selection::member(member.offset, &member_type);
            selection.tag = record.tagged.then(|| Tag::of(record, index));
            Ok(Selected::Bits(selection, member_type))
        } else {
            Ok(Selected::Member(index, member_type))
        }
    }

    /// A leaf read in its context: an integral value is extended to the
    /// context's width by the context's sign, and a string becomes its bits
    /// when the context is integral.
    pub(crate) fn leaf(&mut self, ty: DataType, value: Option<Value>, ctx: Context) -> Evaluated {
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
            Value::Str(bytes) if ctx.width.is_some() => integral_leaf(
                Value::byte_string_bits(bytes),
                bytes.len() as u32 * 8,
                Sign::Unsigned,
                ctx,
            ),
            Value::Real(_) | Value::Str(_) => value,
            Value::Array(_) | Value::Struct(_) | Value::Tagged(..) | Value::Assoc(..) => value,
            Value::Int(_, _) => value,
        });
        Evaluated::new(ty, value)
    }

    /// A select that follows an expression (IEEE 1800-2017 Annex A.8.1).
    fn select_of_value(&mut self, select: &ast::SelectExpr, ctx: Context, want: bool) -> Evaluated {
        let node = select.syntax();
        let Some(receiver) = select.receiver() else {
            return self.error(node.text_range(), "the select is written after no value");
        };
        let Some(selector) = select.select() else {
            return self.error(node.text_range(), "the select has no brackets");
        };
        let receiver = self.value_of_expr(&receiver, want);
        if receiver.ty == DataType::Error {
            return receiver;
        }
        if receiver.bit_selected {
            return self.repeated_bit_select(&selector);
        }
        let selected = self.select(&receiver.ty, receiver.value, &selector, want);
        let bit_selected = receiver.ty.is_integral() && selects_one_bit(&selected.ty);
        let mut result = self.leaf(selected.ty, selected.value, ctx);
        result.bit_selected = bit_selected;
        result
    }

    fn repeated_bit_select(&mut self, selector: &SyntaxNode) -> Evaluated {
        self.error(
            selector.text_range(),
            "a bit select reads one bit, which no select reads again",
        )
    }

    /// Read a postfix receiver as a self-determined value.
    pub(super) fn value_of_expr(&mut self, expr: &ast::Expr, want: bool) -> Evaluated {
        match expr {
            ast::Expr::Node(kind) => self.value_of_node(kind.syntax(), SELF, want),
            ast::Expr::Str(token) => self.string_literal(token, SELF),
            ast::Expr::Token(token) => self.token(token, SELF),
        }
    }

    /// One select of a path, of a concatenation or of a replication: `[i]`,
    /// `[msb:lsb]`, `[base+:width]` or `[base-:width]` (IEEE 1364-2005
    /// §5.2.1; IEEE 1800-2017 §11.5.1), the element of an unpacked array
    /// that `[i]` names and the last element a queue's `[$]` names (§7.10.1),
    /// the byte of a string that `[i]` names (§6.16), or the member a name
    /// after a value selects.
    pub(crate) fn select(
        &mut self,
        ty: &DataType,
        value: Option<Value>,
        select: &SyntaxNode,
        want: bool,
    ) -> Evaluated {
        self.select_of(ty, value, &mut None, select, want, None, false)
    }

    /// [`Self::select`] of the value a name holds. An index that pops the
    /// queue the name holds, as `q[q.pop_front()]`, is read before the
    /// element is chosen, so the element is chosen from what the queue holds
    /// after the pop, not from the value read before the index (IEEE
    /// 1800-2017 §7.10.2, §11.3.6). `holder` names the variable to read again.
    #[allow(clippy::too_many_arguments)]
    fn select_of(
        &mut self,
        ty: &DataType,
        value: Option<Value>,
        holder: &mut Option<ReadPath<'_>>,
        select: &SyntaxNode,
        want: bool,
        write_at: Option<TextRange>,
        constant: bool,
    ) -> Evaluated {
        if names_method(ty, select) {
            if let Some(at) = write_at {
                return self.error(at, "the assignment target shall be a variable");
            }
            *holder = None;
            return self.named_method(ty, value, select, want);
        }
        if !want && write_at.is_none() {
            if let Some((_, slice_type)) = self.fixed_slices.iter().find(|(node, _)| node == select)
            {
                return Evaluated::new(slice_type.clone(), None);
            }
        }
        let len = match &value {
            Some(Value::Array(elements)) => Some(elements.len()),
            _ => None,
        };
        let selected = if select.kind() == SyntaxKind::PATH_NAME {
            self.member_selection(ty, select)
        } else {
            self.selection(ty, select, want, len, constant)
        };
        let selected = match selected {
            Ok(selected) => selected,
            Err(reported) => return reported,
        };
        let is_slice = matches!(selected, Selected::Slice(..) | Selected::FixedSlice(_));
        if let Some(at) = write_at.filter(|_| is_slice) {
            return self.error(at, "the assignment target shall be a variable");
        }
        let value = match holder {
            Some(path) if contains_call(select) => {
                let receiver = path.read(self);
                if receiver.ty == DataType::Error {
                    return receiver;
                }
                // `$` counted from the elements the queue held before a
                // pop in the index; which count it names is not read.
                if let (Some(Value::Array(before)), Some(Value::Array(after))) =
                    (&value, &receiver.value)
                {
                    if before.len() != after.len() && counts_from_last(select) {
                        return self.unsupported(select.text_range(), COUNT_CHANGED);
                    }
                }
                receiver.value
            }
            _ => value,
        };
        let result = selected.read(self, ty, value, want, select.text_range());
        if is_slice {
            // A slice produces an independent array value.
            *holder = None;
        } else if let Some(path) = holder {
            let counted = len.filter(|_| {
                matches!(
                    ty.array().and_then(|array| array.dims.first()),
                    Some(ArrayDimension::Queue { .. })
                ) && counts_from_last(select)
            });
            path.steps.push((selected, select.text_range(), counted));
        }
        result
    }

    /// A bound of a slice of a queue (IEEE 1800-2017 §7.10.1): `$` is the
    /// index of the last element, alone or as an operand, and any other
    /// bound is a constant index read as the index of an element is. Where a value is read, a bound
    /// that is not known is an error at the bound.
    fn slice_bound(&mut self, expr: &SyntaxNode, want: bool) -> Result<Bound, Evaluated> {
        if last_index(expr).is_some() {
            return Ok(Bound::Last);
        }
        self.known_bound(
            expr,
            want,
            "a bound of a slice of a queue shall be a known integer",
        )
    }

    /// A bound that names elements of an array, read as the index of an
    /// element is: a slice of a queue (IEEE 1800-2017 §7.10.1) and the
    /// `with` range of a stream expression (§11.4.14.4) read theirs here.
    /// Where a value is read, a bound that is not known is the error
    /// `unknown` at the bound; where none is, it is [`Bound::Unknown`].
    pub(super) fn known_bound(
        &mut self,
        expr: &SyntaxNode,
        want: bool,
        unknown: &str,
    ) -> Result<Bound, Evaluated> {
        match self
            .index_element_for(&SyntaxElement::Node(expr.clone()), want)
            .map(|index| index.into_position(expr))
        {
            Ok(Index::Known { number }) | Err(number) => Ok(Bound::Known(number)),
            Ok(Index::Unknown) if !want => Ok(Bound::Unknown),
            Ok(Index::Unknown) => Err(self.error(expr.text_range(), unknown)),
            Ok(Index::Broken) => Err(Self::poison()),
        }
    }

    /// Whether `range` stands in the branch of an `if` that a constant
    /// condition of a process leaves, which cannot run.
    fn in_untaken_branch(&self, range: TextRange) -> bool {
        self.untaken
            .is_some_and(|branch| branch.contains_range(range))
    }

    /// What a select of a value of type `ty` takes. `Err` carries the error
    /// a select reports; a type that is none stands for a read that
    /// reported already. Where `ty` is a queue, `len` is the number of
    /// elements it holds, if known, which `$` in the select counts from
    /// (IEEE 1800-2017 §7.10.1); `constant` says that queue is a constant.
    pub(crate) fn selection(
        &mut self,
        ty: &DataType,
        select: &SyntaxNode,
        want: bool,
        len: Option<usize>,
        constant: bool,
    ) -> Result<Selected, Evaluated> {
        let queue = ty
            .array()
            .is_some_and(|array| matches!(array.dims.first(), Some(ArrayDimension::Queue { .. })));
        // A nested select reads `$` against the queue it selects from.
        self.counting_from(queue.then_some(len), constant, |inner| {
            inner.selection_of(ty, select, want)
        })
    }

    /// Runs `read` with `$` naming the last of the elements of a queue,
    /// where `len` gives a queue and their number is known.
    fn counting_from<T>(
        &mut self,
        len: Option<Option<usize>>,
        constant: bool,
        read: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let last = len.map(|len| {
            len.and_then(|len| i128::try_from(len).ok())
                .map(|len| len - 1)
        });
        let enclosing = std::mem::replace(&mut self.queue_last, last);
        let enclosing_constant = std::mem::replace(&mut self.queue_constant, constant);
        let result = read(self);
        self.queue_last = enclosing;
        self.queue_constant = enclosing_constant;
        result
    }

    /// The value of one index of a queue that holds `len` elements, or of
    /// one bound of a slice of it where `slice` is set (IEEE 1800-2017
    /// §7.10.1). An index that is not known is [`Bound::Unknown`]; a bound
    /// that is not known is an error.
    pub(super) fn queue_position(
        &mut self,
        expr: &SyntaxNode,
        len: Option<usize>,
        slice: bool,
    ) -> Result<Bound, Evaluated> {
        self.counting_from(Some(len), false, |inner| {
            if slice {
                return inner.slice_bound(expr, true);
            }
            let index = inner.index_for(expr, true).position(false)?;
            Ok(index.map_or(Bound::Unknown, Bound::Known))
        })
    }

    fn selection_of(
        &mut self,
        ty: &DataType,
        select: &SyntaxNode,
        want: bool,
    ) -> Result<Selected, Evaluated> {
        if *ty == DataType::Error {
            return Err(Self::poison());
        }
        let exprs: Vec<SyntaxNode> = ast::exprs(select).collect();
        // A single index affects the position, never the element type. The
        // operand is still checked and its diagnostics stay with the query.
        let recover_index = self.recover_index_types && !want;
        let operator = part_select_operator(select);
        if let Some(array) = ty.array() {
            if self.in_type_reference
                && !matches!(array.dims.first(), Some(ArrayDimension::Fixed(_)))
            {
                return Err(self.error(
                    select.text_range(),
                    "a type reference shall not select an element of a dynamic object",
                ));
            }
            // `$` names the last element of a queue and of no other array
            // (IEEE 1800-2017 §7.10.1).
            let last = (exprs.len() == 1 && operator.is_none())
                .then(|| last_index(&exprs[0]))
                .flatten();
            if let Some(dollar) = last {
                if !matches!(array.dims.first(), Some(ArrayDimension::Queue { .. })) {
                    return Err(self.error(dollar, no_last_element(ty)));
                }
                return Ok(Selected::Last);
            }
            if exprs.len() != 1 || operator.is_some() {
                if let [left, right] = exprs.as_slice() {
                    match array.dims.first() {
                        Some(ArrayDimension::Queue { .. }) if operator.is_none() => {
                            let low = self.slice_bound(left, want)?;
                            let high = self.slice_bound(right, want)?;
                            return Ok(Selected::Slice(low, high));
                        }
                        Some(ArrayDimension::Fixed(declared)) if !want => {
                            let bounds = [left, right].map(|e| SyntaxElement::Node(e.clone()));
                            if bounds.iter().any(|bound| self.leaves_unread(bound, want)) {
                                for bound in &bounds {
                                    self.check_unread_bound(bound)?;
                                }
                                // How many elements it has is part of the
                                // type of a slice, which is then not known.
                                return Err(Self::poison());
                            }
                            return self.fixed_slice_type(
                                array,
                                *declared,
                                left,
                                right,
                                operator,
                                select.text_range(),
                            );
                        }
                        _ => {}
                    }
                }
                return Err(self.error(select.text_range(), ONE_INDEX));
            }
            // The key of an associative array is read in the index type of
            // a declared one and on its own for the wildcard `*` (IEEE
            // 1800-2017 §7.8).
            if matches!(
                array.dims.first(),
                Some(ArrayDimension::Any | ArrayDimension::Associative(_))
            ) {
                return match self.assoc_key(&exprs[0], array, want, false) {
                    Err(_) if recover_index => Ok(Selected::Key(None)),
                    key => key.map(Selected::Key),
                };
            }
            // The position is in the declared range, from its left bound; a
            // dynamic array or a queue is indexed from 0, and whether it
            // holds an element there is read from its value (IEEE 1800-2017
            // §7.5.1, §7.10.1).
            let index = self.index_for(&exprs[0], want).position(recover_index)?;
            let position = index.and_then(|number| match array.dims.first() {
                Some(ArrayDimension::Fixed(range)) => range.position(number),
                Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {
                    usize::try_from(number).ok()
                }
                _ => None,
            });
            return Ok(Selected::Element(position));
        }
        if *ty == DataType::String {
            // `Str[index]` returns a byte, the ASCII code at the index, and 0
            // outside the string, as `getc` does (IEEE 1800-2017 §6.16,
            // Table 6-9). A string has no other select.
            if exprs.len() != 1 || operator.is_some() {
                return Err(self.error(select.text_range(), no_bits(ty)));
            }
            let index = self
                .string_index_for(&exprs[0], want)
                .position(recover_index)?;
            return Ok(Selected::StringByte(index));
        }
        if ty.bit_width().is_none() {
            return Err(self.error(select.text_range(), no_bits(ty)));
        }
        let layout = PackedLayout::of(ty);
        if self.unread_bounds && !want && exprs.len() == 2 {
            for bound in &exprs {
                self.check_unread_bound(&SyntaxElement::Node(bound.clone()))?;
            }
            let selected = match self.declared_selection(ty, select)? {
                DeclaredSelection::One(selected)
                | DeclaredSelection::Slice(selected)
                | DeclaredSelection::Unsized(selected) => selected,
                DeclaredSelection::FixedSlice => return Err(Self::poison()),
            };
            let selection = Selection {
                lsb: None,
                width: selected.bit_width().unwrap_or_default(),
                sign: selected.sign().unwrap_or_default(),
                two_state: ty.is_two_state(),
                tag: None,
            };
            return Ok(Selected::Bits(selection, selected));
        }
        // A select of a packed array counts elements of its first dimension
        // (IEEE 1800-2017 §7.4.6), whatever its element type.
        let packed_array = !layout.bits;
        let (lsb, slice) = match (exprs.as_slice(), operator) {
            ([index], None) => {
                let index = self.index_for(index, want).position(recover_index)?;
                (index.map(|number| layout.offset(number)), None)
            }
            ([msb, lsb], None) => match (self.packed_bound(msb), self.packed_bound(lsb)) {
                (Index::Known { number: msb, .. }, Index::Known { number: lsb, .. }) => {
                    // The bounds run in the direction the dimension was declared.
                    // The standard gives no exception for a statement that
                    // cannot run (IEEE 1800-2017 §11.5.1). Icarus Verilog 13.0
                    // reads the select in the branch a constant condition of an
                    // `if` leaves, and so does elaboration there, as
                    // `docs/elaboration-coverage/disagreements/1071-reversed-select-untaken-branch.md`
                    // records.
                    let reversed = reversed_part_select(ty, msb, lsb)
                        .filter(|_| !self.in_untaken_branch(select.text_range()));
                    if let Some(message) = reversed {
                        return Err(self.error(select.text_range(), message));
                    }
                    (Some(layout.offset(lsb)), Some(Range::new(msb, lsb)))
                }
                (first, second) if first == Index::Broken || second == Index::Broken => {
                    return Err(Self::poison());
                }
                _ => {
                    return Err(self.error(
                        select.text_range(),
                        "the bounds of a part-select shall be constant",
                    ));
                }
            },
            ([base, len], Some(kind)) => {
                let written = self.packed_bound(len);
                if let Some(message) = indexed_width_error(&written) {
                    return Err(self.error(select.text_range(), message));
                }
                let Index::Known { number: width } = written else {
                    return Err(Self::poison());
                };
                let span = width - 1;
                let plus = kind == SyntaxKind::PLUS_COLON;
                // A constant base fixes the type bounds of a packed array's slice.
                // A variable base moves the selected bits within a fixed type.
                let fixed_base = if packed_array {
                    self.constant_slice_base(base)?
                } else {
                    None
                };
                let index = match fixed_base {
                    Some(number) => Index::Known { number },
                    None => self.index_for(base, want),
                };
                let lsb = match index {
                    Index::Known { number } => {
                        let offset = layout.offset(number);
                        Some(if plus == layout.range.is_ascending() {
                            offset.saturating_sub(
                                span.saturating_mul(i128::from(layout.element_width)),
                            )
                        } else {
                            offset
                        })
                    }
                    Index::Unknown => None,
                    Index::Broken => return Err(Self::poison()),
                };
                (lsb, Some(layout.indexed_range(fixed_base, span, plus)))
            }
            _ => {
                return Err(self.error(
                    select.text_range(),
                    "a select is `[index]`, `[msb:lsb]`, `[base+:width]` or `[base-:width]`",
                ));
            }
        };
        let elements = slice.map_or(1, |range| range.width());
        let width = elements.saturating_mul(layout.element_width);
        if checked_width(width, "the select").is_err() {
            return Err(self.error(select.text_range(), "the select is too wide"));
        }
        let selected_type = layout.selected(slice);
        // A bit outside the declared range, and every bit of an unknown
        // index, reads the default of the base's bits: `0` where the base is
        // two-state and `x` where it is four-state (IEEE 1800-2017 §11.5.1).
        let selection = Selection {
            lsb,
            width,
            sign: selected_type.sign().unwrap_or_default(),
            two_state: ty.is_two_state(),
            tag: None,
        };
        Ok(Selected::Bits(selection, selected_type))
    }

    /// What `select` takes of a value of type `ty` by the rules of
    /// [`Self::selection`] that need no index: where a statement may not
    /// run, a condition can guard its indices and bounds.
    pub(super) fn declared_selection(
        &mut self,
        ty: &DataType,
        select: &SyntaxNode,
    ) -> Result<DeclaredSelection, Evaluated> {
        use DeclaredSelection::*;
        if *ty == DataType::Error {
            return Ok(One(DataType::Error));
        }
        let exprs: Vec<SyntaxNode> = ast::exprs(select).collect();
        let operator = part_select_operator(select);
        let one_index = exprs.len() == 1 && operator.is_none();
        if let Some(array) = ty.array() {
            return match array.dims.first() {
                Some(ArrayDimension::Queue { .. }) if exprs.len() == 2 && operator.is_none() => {
                    let mut slice = array.clone();
                    slice.dims[0] = ArrayDimension::Queue { bound: None };
                    Ok(Slice(DataType::Array(slice)))
                }
                Some(ArrayDimension::Fixed(_)) if exprs.len() == 2 => Ok(FixedSlice),
                _ if !one_index => Err(self.error(select.text_range(), ONE_INDEX)),
                Some(ArrayDimension::Queue { .. }) => Ok(One(array.element_type())),
                _ => match last_index(&exprs[0]) {
                    Some(dollar) => Err(self.error(dollar, no_last_element(ty))),
                    None => Ok(One(array.element_type())),
                },
            };
        }
        if *ty == DataType::String && one_index {
            return Ok(One(DataType::Vector(VectorType::scalar(ElementType::Byte))));
        }
        if ty.bit_width().is_none() {
            return Err(self.error(select.text_range(), no_bits(ty)));
        }
        let layout = PackedLayout::of(ty);
        if one_index {
            return Ok(One(layout.selected(None)));
        }
        Ok(match self.written_range(&layout, &exprs, operator) {
            Some(range) => Slice(layout.selected(Some(range))),
            None => {
                let range = layout.range;
                Unsized(layout.selected(Some(range)))
            }
        })
    }

    /// The range a part select of the first dimension of `layout` takes,
    /// where its width is written in numbers alone: both bounds of
    /// `[msb:lsb]`, or the width of `[base+:width]`, whose base is not read.
    /// `None` for any other width, and for one no part select has, which is
    /// reported where the statement runs.
    fn written_range(
        &mut self,
        layout: &PackedLayout,
        exprs: &[SyntaxNode],
        operator: Option<SyntaxKind>,
    ) -> Option<Range> {
        let [left, right] = exprs else {
            return None;
        };
        let right = self.written_number(right)?;
        let range = match operator {
            None => {
                let left = self.written_number(left)?;
                if layout.part_select_reversed(left, right) {
                    return None;
                }
                Range::new(left, right)
            }
            Some(_) if right <= 0 => return None,
            Some(kind) => layout.indexed_range(None, right - 1, kind == SyntaxKind::PLUS_COLON),
        };
        let width = range.width().saturating_mul(layout.element_width);
        checked_width(width, "the select").is_ok().then_some(range)
    }

    /// The value of a bound written in numbers and operators alone. A name
    /// gives none, a parameter included, since the condition that guards a
    /// statement can test it, and neither does a call.
    fn written_number(&mut self, node: &SyntaxNode) -> Option<i128> {
        if !numbers_alone(node) {
            return None;
        }
        // What is wrong with the bound is reported where it is read.
        let mut unreported = Diagnostics::new();
        let mut reader = self.in_constant_scope();
        reader.diags = &mut unreported;
        match reader.range_bound(node) {
            Index::Known { number } => Some(number),
            _ => None,
        }
    }

    /// Whether a bound, a size or a count is typed and not read, as
    /// [`Self::unread_bounds`] says.
    pub(super) fn leaves_unread(&self, bound: &SyntaxElement, want: bool) -> bool {
        self.unread_bounds
            && !want
            && match bound {
                SyntaxElement::Node(node) => !numbers_alone(node),
                SyntaxElement::Token(token) => token.kind() != SyntaxKind::NUMBER,
            }
    }

    /// Checks a bound that is not read for being of an integral type, with
    /// the patterns in it. `Err` when it was reported.
    pub(super) fn check_unread_bound(&mut self, bound: &SyntaxElement) -> Result<(), Evaluated> {
        match self.index_element_for(bound, false) {
            Ok(Index::Broken) => Err(Self::poison()),
            _ => Ok(()),
        }
    }

    /// The selected range replaces the outer dimension of a fixed array.
    /// An indexed slice with a variable base has a known width (§7.4.6).
    fn fixed_slice_type(
        &mut self,
        array: &ArrayType,
        declared: Range,
        left: &SyntaxNode,
        right: &SyntaxNode,
        operator: Option<SyntaxKind>,
        range: TextRange,
    ) -> Result<Selected, Evaluated> {
        let right = self.fixed_slice_bound(right)?;
        let selected = if let Some(operator) = operator {
            if right <= 0 {
                return Err(self.error(range, "the width of an indexed slice shall be positive"));
            }
            let span = right - 1;
            match self.constant_slice_base(left)? {
                Some(base) => {
                    declared.indexed_slice(base, span, operator == SyntaxKind::PLUS_COLON)
                }
                None => {
                    if self.index_for(left, false) == Index::Broken {
                        return Err(Self::poison());
                    }
                    Range::new(0, span)
                }
            }
        } else {
            let left = self.fixed_slice_bound(left)?;
            let selected = Range::new(left, right);
            // As for a packed part-select, keep the written bounds in a
            // branch that cannot run. The slice still gives its type to
            // the surrounding expression (§7.4.6).
            if left != right
                && declared.left != declared.right
                && selected.is_ascending() != declared.is_ascending()
                && !self.in_untaken_branch(range)
            {
                return Err(self.error(range, "the slice reverses the declared array direction"));
            }
            if i128::try_from(left.abs_diff(right)).is_err() {
                return Err(self.error(range, "the slice is too wide"));
            }
            selected
        };
        let mut array = array.clone();
        array.dims[0] = ArrayDimension::Fixed(selected);
        Ok(Selected::FixedSlice(DataType::Array(array)))
    }

    fn fixed_slice_bound(&mut self, bound: &SyntaxNode) -> Result<i128, Evaluated> {
        match self.range_bound(bound) {
            Index::Known { number } => Ok(number),
            Index::Broken => Err(Self::poison()),
            Index::Unknown => Err(self.error(
                bound.text_range(),
                "the bounds and the width of a slice shall be known constants",
            )),
        }
    }

    /// The key an index of the associative array `array` names, read where
    /// the select is (IEEE 1800-2017 §7.8): in the index type of a declared
    /// one, as an assignment converts it, and on its own for the wildcard
    /// `*`, where it shall be an integral value. A key of an assignment
    /// pattern is a constant, read in the declaration-time scope with its
    /// value whatever is asked of the pattern. `None` for a key that is
    /// not known, which names no entry. `Err` carries the diagnostic a
    /// select reports.
    pub(super) fn assoc_key(
        &mut self,
        expr: &SyntaxNode,
        array: &ArrayType,
        want: bool,
        constant: bool,
    ) -> Result<Option<Value>, Evaluated> {
        let range = expr.text_range();
        let errors = self.diags.error_count();
        let value = match array.dims.first() {
            Some(ArrayDimension::Associative(index)) => {
                let index = (**index).clone();
                let evaluated = self.key_value(expr, Context::of_target(&index), want, constant);
                if evaluated.ty == DataType::Error {
                    return Err(Self::poison());
                }
                if evaluated.incompatible_assignment(&index, want) {
                    self.cannot_take(range, expr.text(), &evaluated.ty, &index);
                    return Err(Self::poison());
                }
                evaluated.value.map(|value| value.convert_to(&index))
            }
            Some(ArrayDimension::Any) => {
                let evaluated = self.key_value(expr, SELF, want, constant);
                if evaluated.ty == DataType::Error {
                    return Err(Self::poison());
                }
                if !evaluated.ty.is_integral() {
                    return Err(self.error(
                        range,
                        format!(
                            "the index of an associative array with the index type `*` shall be \
                             an integral value, not a `{}`",
                            evaluated.ty
                        ),
                    ));
                }
                evaluated.value
            }
            _ => return Err(Self::poison()),
        };
        // A read that failed has no key value. Only a successfully read
        // X/Z key selects the element default or makes a write a no-op.
        if want && value.is_none() {
            return Err(self.missing_assoc_key(range, errors));
        }
        Ok(value.filter(|value| !value.is_unknown()))
    }

    /// The value of a key of an associative array: a constant of the scope,
    /// read for its value, when `constant` is set, as the key of an entry
    /// of an assignment pattern is (§10.9); else in the scope and with the
    /// value `want` asks for, as an index is.
    fn key_value(
        &mut self,
        expr: &SyntaxNode,
        ctx: Context,
        want: bool,
        constant: bool,
    ) -> Evaluated {
        if constant {
            self.in_scope(self.constant_scope)
                .value_of_node(expr, ctx, true)
        } else {
            self.value_of_node(expr, ctx, want)
        }
    }

    /// Preserve a key expression's diagnostic, or report the missing constant
    /// at the index when the expression supplied only a type.
    pub(super) fn missing_assoc_key(
        &mut self,
        range: TextRange,
        errors_before: usize,
    ) -> Evaluated {
        if self.diags.error_count() == errors_before {
            self.diags.error(
                range,
                "the index of an associative array has no constant value",
            );
        }
        Self::poison()
    }

    /// An indexed slice allows a variable base. Try its declaration-time value
    /// for the result type, even when only typing a query such as `$left`.
    /// The caller checks a nonconstant base in the normal expression scope.
    fn constant_slice_base(&mut self, base: &SyntaxNode) -> Result<Option<i128>, Evaluated> {
        let index = self.probe_constant(|probe| probe.index_for(base, true))?;
        Ok(match index {
            Some(Index::Known { number }) => Some(number),
            _ => None,
        })
    }

    /// Distinguish a runtime read from a failed constant evaluation when
    /// the types of hierarchical operands have become available. The read
    /// counts even where another operand fails for a reason of its own.
    pub(crate) fn reads_runtime_value(&mut self, node: &SyntaxNode) -> bool {
        self.probe(|probe| probe.evaluate_whole(node))
            .1
            .needs_runtime_value()
    }

    /// An index or bound has an integral type even on a runtime read.
    pub(crate) fn check_index_type(&mut self, node: &SyntaxNode) -> Result<(), String> {
        index_type(&self.type_of(node))
    }

    /// A failed fold alone says nothing about the validity of the source.
    /// Recover the type independently in that case so that a nonintegral
    /// operand cannot pass as an unavailable constant.
    pub(crate) fn constant_position(&mut self, node: &SyntaxNode) -> Result<Option<Index>, String> {
        let element = SyntaxElement::Node(node.clone());
        let (index, diagnostics) = self.probe(|probe| probe.index_element(&element));
        if diagnostics.is_empty() && !diagnostics.needs_runtime_value() && index != Index::Broken {
            Ok(Some(index.into_position(node)))
        } else {
            self.check_index_type(node)?;
            Ok(None)
        }
    }

    /// Try a declaration-time value when the type of an expression depends
    /// on whether it is constant. Only a runtime read permits a fallback.
    pub(super) fn probe_constant<T>(
        &mut self,
        read: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> Result<Option<T>, Evaluated> {
        let (result, diagnostics) = self.probe(read);
        if diagnostics.failed_constant_probe() {
            self.diags.extend(diagnostics);
            return Err(Self::poison());
        }
        Ok(diagnostics.is_empty().then_some(result))
    }

    /// Read a declaration-time value with the diagnostics kept apart.
    pub(super) fn probe<T>(
        &mut self,
        read: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> (T, Diagnostics) {
        let mut diagnostics = Diagnostics::new();
        let mut probe = self.in_constant_scope();
        probe.value_probe = Some(ValueProbe::DeclarationConstant);
        probe.diags = &mut diagnostics;
        let result = read(&mut probe);
        (result, diagnostics)
    }
}

/// Why a width cannot be the one of an indexed part-select (IEEE
/// 1800-2017 §11.5.1); `None` for a valid one and for one with an error of
/// its own. One rule for the typing layer and for lowering.
pub(crate) fn indexed_width_error(width: &Index) -> Option<&'static str> {
    match width {
        Index::Known { number } if *number > 0 => None,
        Index::Known { .. } => Some("the width of an indexed part-select shall be positive"),
        Index::Unknown => Some("the width of an indexed part-select shall be constant"),
        Index::Broken => None,
    }
}

/// The diagnostic of the part select `[msb:lsb]` of a value of type `ty`
/// whose bounds run against the direction its first packed dimension was
/// declared (IEEE 1800-2017 §11.5.1): the first bound shall address a more
/// significant bit than the second. `None` where the bounds run as
/// declared, and for a type a part select of bits does not read: an
/// unpacked array, whose `[lo:hi]` is a slice, a string, an error or a
/// type with no bits. One rule for the typing layer and for lowering,
/// which reads it where no typing query stands.
pub(crate) fn reversed_part_select(ty: &DataType, msb: i128, lsb: i128) -> Option<&'static str> {
    if ty.array().is_some() || *ty == DataType::String || ty.bit_width().is_none() {
        return None;
    }
    PackedLayout::of(ty)
        .part_select_reversed(msb, lsb)
        .then_some(
            "the left bound of a part-select is on the wrong side of its right bound for the \
             declared direction",
        )
}

/// The result of an already checked packed index or slice. Header ports
/// fold the bounds in the instance before asking for the type (§7.4.6).
pub(crate) fn packed_select_type(ty: &DataType, slice: Option<Range>) -> Option<DataType> {
    let layout = PackedLayout::of(ty);
    let width = slice
        .map_or(1, |range| range.width())
        .checked_mul(layout.element_width)?;
    checked_width(width, "the select").ok()?;
    Some(layout.selected(slice))
}

/// How the first packed dimension of an integral type is laid out in its
/// bits: the declared range, the element of one index, and what follows.
struct PackedLayout {
    range: Range,
    /// The type of one index of the first dimension: a vector's element,
    /// unsigned, or the element a packed array repeats.
    element: DataType,
    rest: Vec<Range>,
    /// The bits one index of the first dimension selects.
    element_width: u32,
    /// Whether the dimension repeats plain bits, whose part-selects take the
    /// zero-based bit range of a vector.
    bits: bool,
}

impl PackedLayout {
    fn of(ty: &DataType) -> Self {
        let (element, dims, bits) = match ty {
            DataType::Vector(vector) => (
                DataType::Vector(VectorType {
                    element: vector.element,
                    sign: Sign::Unsigned,
                    dims: Vec::new(),
                }),
                &vector.dims,
                true,
            ),
            // A packed array repeats its element over each of its
            // dimensions, before the element's own (IEEE 1800-2017 §7.4.1).
            DataType::PackedArray(array) => ((*array.element).clone(), &array.dims, false),
            // Other integral types keep their flat bit-select layout.
            _ => return Self::of_bits(ty),
        };
        let Some((range, rest)) = dims.split_first() else {
            return Self::of_bits(ty);
        };
        let inner = rest
            .iter()
            .fold(element.bit_width().unwrap_or(0), |bits, dim| {
                bits.saturating_mul(dim.width())
            });
        Self {
            range: *range,
            element,
            rest: rest.to_vec(),
            element_width: inner,
            bits,
        }
    }

    /// The layout of a type with no packed dimension of its own: one bit to
    /// an index, over `[width-1:0]`.
    fn of_bits(ty: &DataType) -> Self {
        Self {
            range: Range::new(i128::from(ty.bit_width().unwrap_or(1).max(1)) - 1, 0),
            element: if ty.is_two_state() {
                DataType::bit()
            } else {
                DataType::logic()
            },
            rest: Vec::new(),
            element_width: 1,
            bits: true,
        }
    }

    /// Whether the bounds of the part select `[msb:lsb]` run against the
    /// direction the dimension was declared (IEEE 1800-2017 §11.5.1).
    fn part_select_reversed(&self, msb: i128, lsb: i128) -> bool {
        if self.range.is_ascending() {
            msb > lsb
        } else {
            msb < lsb
        }
    }

    /// Bounds of a slice in the declared direction. A variable position
    /// keeps the right bound of the declared dimension (IEEE 1800-2017 §7.4.6).
    fn indexed_range(&self, base: Option<i128>, span: i128, plus: bool) -> Range {
        let ascending = self.range.is_ascending();
        let (bound, is_low) = match base {
            Some(base) => (base, plus),
            None => (self.range.right, !ascending),
        };
        self.range.indexed_slice(bound, span, is_low)
    }

    /// An index removes the first dimension. A slice of a packed array
    /// retains it, even for a single element (IEEE 1800-2017 §7.4.6).
    fn selected(self, slice: Option<Range>) -> DataType {
        let mut dims = self.rest;
        match self.element {
            DataType::Vector(mut vector) if self.bits => {
                // Vector part-selects use the existing zero-based bit range.
                // A slice keeps the outer dimension even for a single row.
                let has_inner_dimension = !dims.is_empty() || vector.element.width() > 1;
                if let Some(range) = slice.filter(|range| range.width() > 1 || has_inner_dimension)
                {
                    dims.insert(0, Range::new(i128::from(range.width()) - 1, 0));
                }
                vector.dims = dims;
                DataType::Vector(vector)
            }
            element => {
                if let Some(range) = slice {
                    dims.insert(0, range);
                }
                if dims.is_empty() {
                    element
                } else {
                    DataType::PackedArray(PackedArrayType {
                        element: Box::new(element),
                        sign: Sign::Unsigned,
                        dims,
                    })
                }
            }
        }
    }

    /// Storage position of the least significant bit of an element.
    fn offset(&self, index: i128) -> i128 {
        let position = if self.range.is_ascending() {
            self.range.right.saturating_sub(index)
        } else {
            index.saturating_sub(self.range.right)
        };
        position.saturating_mul(i128::from(self.element_width))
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
            SyntaxElement::Token(token) => {
                matches!(token.kind(), SyntaxKind::STRING | SyntaxKind::DOLLAR)
            }
        })
        .collect()
}
