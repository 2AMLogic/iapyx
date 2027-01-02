//! The constructs of IEEE 1800 that are not operators: calls, casts, the
//! `inside` operator, the streaming concatenation and the assignment
//! patterns, and how each reports what iapyx does not read yet.

use std::borrow::Cow;
use std::collections::{btree_map::Entry, BTreeMap};

use iapyx_syntax::ast::{self, all_exprs, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::bit_stream::unpack;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, Range, StructType,
};
use crate::typing::evaluator::{
    checked_width, Context, Evaluated, Evaluator, OperandState, PatternOrigin, SharedReads,
    StreamWidth, Unwrapped, SELF,
};
use crate::typing::expr::{
    contains_call, counts_from_last, index_number, integral_bits, last_index, operands,
    signs_together, whole_expression, wildcard_eq, Bound, Index, Tag, COUNT_CHANGED,
};
use crate::typing::literal::MAX_WIDTH;
use crate::typing::methods::compare_assoc_keys;
use crate::typing::operators::{
    can_order_strings, compare_strings, is_unbounded_endpoint, operands_of, string_of,
    unparenthesized,
};
use crate::typing::pattern_target::held_bits;
use crate::typing::scope::{Binding, DelayCorner, LocalNames};
use crate::typing::value::{AggregateSize, Value};

/// Whether the actual is a string literal for a one-dimensional array
/// of bytes. A named argument encloses its expression in parentheses.
fn byte_array_literal(argument: &ast::Arg, target: &DataType) -> bool {
    let Some(array) = target.array() else {
        return false;
    };
    if !matches!(array.dims.as_slice(), [ArrayDimension::Fixed(_)])
        || !matches!(array.element.as_ref(), DataType::Vector(v) if v.element == ElementType::Byte && v.dims.is_empty())
    {
        return false;
    }
    match argument.expr() {
        Some(ast::Expr::Str(_)) => true,
        Some(ast::Expr::Node(kind)) => {
            matches!(unparenthesized(kind.syntax()), Some(ast::Expr::Str(_)))
        }
        _ => false,
    }
}

/// A one-bit result: the type of a comparison, a reduction or a logical
/// operator, unsigned. It is `bit` when each operand gives a two-state type
/// to the result and `logic` otherwise (IEEE 1800-2017 §6.11.2). The result
/// gives a two-state type to the expression it stands in when each operand
/// does and its own value holds no unknown bit.
pub(crate) fn flag(value: Option<Bit>, two_state: bool) -> Evaluated {
    let known = value.is_none_or(|bit| !bit.is_unknown());
    Evaluated::new(DataType::flag_of(two_state), value.map(Value::from_bit))
        .computed(two_state && known)
}

/// The logical `or` of two bits, `x` when the first does not settle it.
pub(crate) fn bit_or(first: Bit, second: Bit) -> Bit {
    match (first, second) {
        (Bit::One, _) | (_, Bit::One) => Bit::One,
        (Bit::Zero, Bit::Zero) => Bit::Zero,
        _ => Bit::X,
    }
}

/// The number of bits a type contributes as a streaming slice size (§11.4.14.2).
/// A variable-size member makes the width of the whole type unknown.
fn stream_slice_bits(ty: &DataType) -> Option<u128> {
    match ty {
        DataType::Array(array) => array
            .element_count()?
            .checked_mul(stream_slice_bits(&array.element)?),
        DataType::Struct(record) if !record.packed => {
            record.members.iter().try_fold(0u128, |width, member| {
                let bits = stream_slice_bits(&member.ty)?;
                if record.union {
                    Some(width.max(bits))
                } else {
                    width.checked_add(bits)
                }
            })
        }
        ty if ty.is_integral() || ty.is_real() => ty.value_bits(),
        _ => None,
    }
}

/// The greatest common divisor, which is the other number where one is zero.
fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl StreamWidth {
    fn exact(bits: u128) -> Self {
        Self {
            least: bits,
            parts: Vec::new(),
        }
    }

    fn any() -> Self {
        Self {
            least: 0,
            parts: vec![(Self::exact(1), u128::MAX)],
        }
    }

    /// Up to `count` more elements, each as wide as `element` can be.
    fn add_elements(&mut self, element: Self, count: u128) {
        match self.parts.iter_mut().find(|(held, _)| *held == element) {
            Some((_, most)) => *most = most.saturating_add(count),
            None => self.parts.push((element, count)),
        }
    }

    /// The width of the two streams after each other.
    fn and(mut self, other: Self) -> Option<Self> {
        self.least = self.least.checked_add(other.least)?;
        for (element, count) in other.parts {
            self.add_elements(element, count);
        }
        Some(self)
    }

    /// The width of exactly `count` elements of this width.
    fn times(&self, count: u128) -> Option<Self> {
        if count == 0 {
            return Some(Self::exact(0));
        }
        Some(Self {
            least: self.least.checked_mul(count)?,
            parts: self
                .parts
                .iter()
                .map(|(element, most)| (element.clone(), most.saturating_mul(count)))
                .collect(),
        })
    }

    /// The width of `minimum` to `maximum` elements of this width. What an
    /// element holds beyond its fixed bits comes with those bits only, so an
    /// element that may be absent stays one part.
    fn repeated(self, minimum: u128, maximum: u128) -> Option<Self> {
        // Elements with no fixed bits can all be there and empty.
        if self.least == 0 {
            return self.times(maximum);
        }
        let mut width = self.times(minimum)?;
        if maximum > minimum {
            width.add_elements(self, maximum - minimum);
        }
        Some(width)
    }

    /// The width of one of two values of equivalent types, which differ in
    /// the bounds of their queues alone and so in the counts of the parts.
    fn either(mut self, other: Self) -> Self {
        let same = self.least == other.least
            && self.parts.len() == other.parts.len()
            && self.parts.iter().zip(&other.parts).all(|(a, b)| a.0 == b.0);
        if !same {
            return Self::any();
        }
        for ((_, most), (_, count)) in self.parts.iter_mut().zip(other.parts) {
            *most = count.max(*most);
        }
        self
    }

    /// The width of a conditional whose arms are `first` and `second`, where
    /// the type of the first does not give it: the conditional keeps that
    /// type and the value of either arm (IEEE 1800-2017 §11.4.11).
    pub(super) fn of_arms(first: &Evaluated, second: &Evaluated) -> Option<Self> {
        let of_arm = |arm: &Evaluated| match &arm.state {
            OperandState::OpenStream(width) => Some((**width).clone()),
            _ => Self::of_type(&arm.ty),
        };
        let width = of_arm(first)?.either(of_arm(second)?);
        (!width.parts.is_empty()).then_some(width)
    }

    /// The widest the stream can be beyond its least width.
    fn spread(&self) -> u128 {
        self.parts.iter().fold(0, |spread, (element, most)| {
            let widest = element.least.saturating_add(element.spread());
            spread.saturating_add(widest.saturating_mul(*most))
        })
    }

    /// The bits every width beyond the least one is a multiple of, zero
    /// where there is none.
    fn granule(&self) -> u128 {
        self.parts.iter().fold(0, |granule, (element, _)| {
            gcd(gcd(granule, element.least), element.granule())
        })
    }

    /// The width a value of the bit-stream type `ty` gives a stream (IEEE
    /// 1800-2017 §6.24.3): a string holds any number of bytes, and an array
    /// that is not of a fixed size any number of elements. `None` for a type
    /// that is no bit-stream type and for a width past counting.
    fn of_type(ty: &DataType) -> Option<Self> {
        match ty {
            DataType::Array(array) => {
                let element = Self::of_type(&array.element_type())?;
                match array.dims.first()? {
                    ArrayDimension::Fixed(range) => {
                        let count = range.checked_len()?;
                        element.repeated(count, count)
                    }
                    ArrayDimension::Queue { bound: Some(bound) } => {
                        let count = ArrayDimension::bounded_queue_capacity(*bound);
                        element.repeated(0, count as u128)
                    }
                    _ => element.repeated(0, u128::MAX),
                }
            }
            DataType::Struct(record) if !record.packed && !record.union => record
                .members
                .iter()
                .try_fold(Self::exact(0), |width, member| {
                    width.and(Self::of_type(&member.ty)?)
                }),
            DataType::String => Self::exact(8).repeated(0, u128::MAX),
            ty if ty.is_integral() => Some(Self::exact(ty.bit_width()?.into())),
            _ => None,
        }
    }
}

/// The table entries the search for an attainable width may visit before it
/// leaves the cast undecided.
const STREAM_WORK: usize = 1 << 28;

/// Which sums of elements a stream can hold, as tables indexed by the sum in
/// units of `unit` bits. Where the destination grows by whole elements, the
/// sums from `start` on that differ by a multiple of `cycle` fill it alike
/// and share an entry. Without a cycle, a sum past the table is too wide.
struct StreamSums {
    unit: u128,
    start: usize,
    cycle: Option<usize>,
    work: usize,
}

impl StreamSums {
    /// The sums of `from`, each with `bits` more. `None` past the work limit.
    fn shifted(&mut self, from: &[bool], bits: u128) -> Option<Vec<bool>> {
        let size = from.len();
        self.work = self.work.checked_sub(size)?;
        let mut sums = vec![false; size];
        let units = bits / self.unit;
        let by = match (usize::try_from(units), self.cycle) {
            (Ok(by), _) if by < size => by,
            (_, Some(cycle)) => {
                self.start + ((units - self.start as u128) % cycle as u128) as usize
            }
            (_, None) => return Some(sums),
        };
        let (kept, past) = from.split_at(size - by);
        sums[by..].copy_from_slice(kept);
        if let Some(cycle) = self.cycle {
            for (index, sum) in past.iter().enumerate() {
                sums[self.start + index % cycle] |= sum;
            }
        }
        Some(sums)
    }

    /// The sums of `from`, each with every width of `stream` added. Groups
    /// of one, two, four and so on elements, each there or not, make up
    /// every count of a part. No more elements than the table has entries
    /// are needed to reach an entry.
    fn with(&mut self, from: &[bool], stream: &StreamWidth) -> Option<Vec<bool>> {
        let mut sums = self.shifted(from, stream.least)?;
        for (element, most) in &stream.parts {
            let mut left = (*most).min(sums.len() as u128);
            let mut group = 1;
            while left != 0 {
                let count = left.min(group);
                let more = self.with(&sums, &element.times(count)?)?;
                let mut grown = false;
                for (sum, more) in sums.iter_mut().zip(more) {
                    grown |= more && !*sum;
                    *sum |= more;
                }
                if !grown {
                    break;
                }
                left -= count;
                group *= 2;
            }
        }
        Some(sums)
    }
}

/// What a bit-stream cast fills of a destination type (IEEE 1800-2017
/// §6.24.3). The parts of a fixed size take their bits first. The first
/// dynamically sized part, a dynamic array, a queue or a string, which the
/// cast reads as a dynamic array of bytes, takes what they leave, and any
/// later one is left empty.
pub(super) struct StreamTarget {
    /// The bits of the parts whose size the type gives.
    pub(super) fixed: u128,
    /// The bits of one element of the first dynamically sized part: the
    /// stream gives it a whole number of them. `None` where every part has
    /// a fixed size.
    element: Option<u128>,
}

impl StreamTarget {
    /// Whether an operand of a bit-stream type can fill the destination
    /// (§6.24.3). Without the value of an operand of a dynamic size, this is
    /// whether some size of it can: the bits known to be there and the size
    /// of its elements can rule out every one.
    fn takes(&self, operand: &Evaluated) -> bool {
        let bits = match (&operand.state, operand.ty.bit_width(), &operand.value) {
            (OperandState::OpenStream(width), ..) => return self.takes_stream(width),
            // The one zero bit of an empty stream is only a placeholder.
            (OperandState::Ignored, ..) => 0,
            (_, Some(width), _) => u128::from(width),
            (_, None, Some(value)) => match held_bits(value) {
                Some(bits) => bits,
                None => return false,
            },
            (_, None, None) => {
                return StreamWidth::of_type(&operand.ty)
                    .is_none_or(|width| self.takes_stream(&width))
            }
        };
        bits >= self.fixed && (bits - self.fixed).is_multiple_of(self.element.unwrap_or(0))
    }

    /// Whether the unread operands can supply a width that fills the
    /// destination with whole elements on both sides. For example, 16- and
    /// 24-bit elements can never supply just 8 bits between them.
    fn takes_stream(&self, stream: &StreamWidth) -> bool {
        let unit = gcd(stream.granule(), self.element.unwrap_or(0));
        let apart = stream.least.abs_diff(self.fixed);
        if unit == 0 {
            return apart == 0;
        }
        if !apart.is_multiple_of(unit) {
            return false;
        }
        let apart = apart / unit;
        // The sum the parts of the stream shall supply, and the entries that
        // tell the sums apart.
        let (wanted, start, cycle) = match self.element {
            None if stream.least > self.fixed => return false,
            None => (apart, apart + 1, 0),
            Some(element) if stream.least < self.fixed => (apart, apart, element / unit),
            Some(element) => {
                let cycle = element / unit;
                ((cycle - apart % cycle) % cycle, 0, cycle)
            }
        };
        let reach = (stream.spread() / unit).saturating_add(1);
        let size = start.saturating_add(cycle);
        if wanted == 0 {
            return true;
        }
        if wanted >= reach {
            return false;
        }
        // Never allocate from an unchecked declaration size. Beyond the
        // constant width limit, and past the work limit, leave the cast
        // undecided.
        if size.min(reach) > u128::from(MAX_WIDTH) {
            return true;
        }
        let mut table = vec![false; size.min(reach) as usize];
        table[0] = true;
        let mut sums = StreamSums {
            unit,
            start: start.min(reach) as usize,
            cycle: (cycle != 0 && size <= reach).then_some(cycle as usize),
            work: STREAM_WORK,
        };
        let optional = StreamWidth {
            least: 0,
            parts: stream.parts.clone(),
        };
        sums.with(&table, &optional)
            .is_none_or(|sums| sums[wanted as usize])
    }
}

/// The destination of a bit-stream cast `ty` is (IEEE 1800-2017 §6.24.3).
/// `None` for a type such a cast cannot fill: one with a part that is no
/// bit-stream type, as a real or an unpacked union, or with an associative
/// array, which is illegal as a destination: no bit of the stream names a
/// key.
pub(super) fn stream_target(ty: &DataType) -> Option<StreamTarget> {
    match ty {
        DataType::Array(array) => {
            let element = stream_target(&array.element_type())?;
            match array.dims.first()? {
                ArrayDimension::Fixed(range) => Some(StreamTarget {
                    fixed: range.checked_len()?.checked_mul(element.fixed)?,
                    element: element.element,
                }),
                // Empty until the stream gives it elements. An element with
                // no fixed part of its own grows by the elements of its
                // first dynamically sized part.
                ArrayDimension::Dynamic | ArrayDimension::Queue { .. } => Some(StreamTarget {
                    fixed: 0,
                    element: match element.fixed {
                        0 => element.element,
                        bits => Some(bits),
                    },
                }),
                ArrayDimension::Any | ArrayDimension::Associative(_) => None,
            }
        }
        DataType::Struct(record) if !record.packed && !record.union => {
            let mut target = StreamTarget {
                fixed: 0,
                element: None,
            };
            for member in record.members.iter() {
                let member = stream_target(&member.ty)?;
                target.fixed = target.fixed.checked_add(member.fixed)?;
                target.element = target.element.or(member.element);
            }
            Some(target)
        }
        DataType::String => Some(StreamTarget {
            fixed: 0,
            element: Some(8),
        }),
        // Only an integral type is left: it takes its own width.
        ty if ty.is_integral() => Some(StreamTarget {
            fixed: ty.bit_width()?.into(),
            element: None,
        }),
        _ => None,
    }
}

/// Why `operand` is no operand of a bit-stream cast to `ty` (IEEE 1800-2017
/// §6.24.3): one of the types is no stream of bits, or the bits do not fill
/// the type. `None` where they do, and where only the value can tell.
fn stream_cast_error(ty: &DataType, operand: &Evaluated) -> Option<String> {
    match stream_target(ty).filter(|_| super::system::is_bit_stream(&operand.ty)) {
        None => Some(format!("a value cannot be cast to `{ty}`")),
        Some(target) if target.takes(operand) => None,
        Some(_) => Some(format!(
            "a value cannot be cast to `{ty}`: the bits of the operand do not fill the type exactly"
        )),
    }
}

/// [`stream_cast_error`] of an operand known by its type alone.
pub(crate) fn stream_cast_type_error(ty: &DataType, operand: &DataType) -> Option<String> {
    stream_cast_error(ty, &Evaluated::new(operand.clone(), None))
}

/// What reports a stream operand whose width no type gives, where nothing
/// around the stream gives the width either (IEEE 1800-2017 §11.4.14).
const UNPLACED_OPERAND: &str = "a dynamically sized bit-stream operand of a streaming \
     concatenation that is not the source of an assignment or the operand of a cast";

/// The number of elements an array value holds.
fn held_count(value: &Option<Value>) -> Option<usize> {
    match value {
        Some(Value::Array(elements)) => Some(elements.len()),
        _ => None,
    }
}

impl Evaluator<'_> {
    /// A call: of a system function, of a function the scope knows, or of
    /// a method of a string or an enum value (IEEE 1800-2017 §6.16,
    /// §6.19.5).
    pub(crate) fn call(&mut self, call: &ast::Call, want: bool) -> Evaluated {
        let node = call.syntax();
        let Some(callee) = call.callee() else {
            return self.error(node.text_range(), "the call names nothing");
        };
        if callee.is_system() {
            return self.system_function(&callee, Some(call), want);
        }
        if let Some(index) = self.iterator_index_call(call, &callee, want) {
            return index;
        }
        if let Some(error) = self.hierarchical_constant_reference(callee.syntax()) {
            return error;
        }
        let segments: Vec<String> = callee.segments().collect();
        let names: Vec<&str> = segments.iter().map(String::as_str).collect();
        if let Some(function) = self.scope.function(&names) {
            if let Some(error) = self.hierarchical_type_reference(callee.syntax()) {
                return error;
            }
            return self.call_function(call, &function, want);
        }
        self.callee_not_a_function(call, &callee, &segments, &names, want)
    }

    /// [`Self::call`] of a callee the scope does not know as a function: a
    /// value or a type used as one, or a method of a value, `s.len()`.
    fn callee_not_a_function(
        &mut self,
        call: &ast::Call,
        callee: &ast::PathExpr,
        segments: &[String],
        names: &[&str],
        want: bool,
    ) -> Evaluated {
        let node = call.syntax();
        match self.scope.lookup_type(names) {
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
                        .lookup_type(&names[..len])
                        .filter(|binding| binding.ty().is_some())
                        .map(|_| names[..len].join("."))
                });
                match prefix {
                    Some(prefix) => match self.method_call_on(callee, call, want) {
                        Some(evaluated) => evaluated,
                        None => self
                            .unsupported(node.text_range(), format!("a method call on `{prefix}`")),
                    },
                    None => self
                        .hierarchical_type_reference(callee.syntax())
                        .unwrap_or_else(|| {
                            self.error(
                                node.text_range(),
                                format!(
                                    "`{}` is not a function this scope knows",
                                    segments.join(".")
                                ),
                            )
                        }),
                }
            }
        }
    }

    /// The arguments of a call, as written.
    pub(crate) fn arguments(call: &ast::Call) -> Vec<ast::Arg> {
        call.args()
            .map(|args| args.args().collect())
            .unwrap_or_default()
    }

    /// Reads one argument of a call on its own: one of a system function or
    /// a method, where no formal argument gives it a type.
    pub(crate) fn argument(&mut self, argument: &ast::Arg, want: bool) -> Evaluated {
        match argument.expr() {
            Some(ast::Expr::Node(kind)) => self.eval(kind.syntax(), SELF, want),
            _ => self.argument_in(argument, None, want),
        }
    }

    /// Reads one argument of a call as the source of an assignment to a
    /// formal argument of type `target` (IEEE 1800-2017 §10.8).
    fn argument_in(
        &mut self,
        argument: &ast::Arg,
        target: Option<&DataType>,
        want: bool,
    ) -> Evaluated {
        let ctx = target.map_or(SELF, Context::of_target);
        match argument.expr() {
            Some(ast::Expr::Node(kind)) => {
                self.assignment_source(kind.syntax(), target, want, PatternOrigin::Expression)
            }
            Some(ast::Expr::Str(token)) => self.string_literal(&token, ctx),
            Some(ast::Expr::Token(token)) => self.token(&token, ctx),
            None => self.unsupported(argument.syntax().text_range(), "an empty argument"),
        }
    }

    /// [`Self::argument`] for a formal argument of type `target`: an
    /// assignment pattern at the top of the argument takes that type, as an
    /// initializer takes the type of what it initializes (IEEE 1800-2017
    /// §10.9).
    pub(crate) fn argument_typed(
        &mut self,
        argument: &ast::Arg,
        target: &DataType,
        want: bool,
    ) -> Evaluated {
        if let Some(ast::Expr::Node(kind)) = argument.expr() {
            if let Some(evaluated) = self.assignment_pattern(kind.syntax(), Some(target), want) {
                return evaluated;
            }
        }
        let source = self.argument_in(argument, Some(target), want);
        // A string literal can initialize an unpacked array of bytes
        // (§5.9, §10.8). Type queries use the formal type for that
        // literal. A packed variable or number of the same width gets
        // no such conversion.
        if !want && source.ty.is_integral() && byte_array_literal(argument, target) {
            return Evaluated::new(target.clone(), None);
        }
        source
    }

    /// An explicitly typed pattern is a self-determined expression (§10.9).
    /// Its entries take their types from the prefix even in a wider assignment.
    pub(super) fn typed_pattern(
        &mut self,
        typed: &ast::TypedAssignPattern,
        want: bool,
    ) -> Evaluated {
        let (Some(written), Some(pattern)) = (typed.data_type(), typed.pattern()) else {
            return self.error(
                typed.syntax().text_range(),
                "expected a type and an assignment pattern",
            );
        };
        let ty = self.data_type(&written);
        if ty == DataType::Error {
            return Self::poison();
        }
        self.evaluate_pattern(&pattern, Some(&ty), want, PatternOrigin::Expression)
    }

    /// What a cast writes before its apostrophe, read without its operand:
    /// a size, a signing, `const` or a type (IEEE 1800-2017 §6.24.1). `Err`
    /// is what was reported.
    pub(crate) fn written_cast(&mut self, cast: &ast::CastExpr) -> Result<WrittenCast, Evaluated> {
        let node = cast.syntax();
        if let Some(target) = operand_cast(node) {
            return Ok(target);
        }
        if let Some(size) = self.cast_size_written(cast) {
            return self.cast_width(&size).map(WrittenCast::Size);
        }
        let Some(operand) = cast.expression() else {
            return Err(self.error(node.text_range(), "the cast has no operand"));
        };
        let (ty, _) = self.cast_type(cast, &DataType::Error, &operand, None)?;
        Ok(WrittenCast::Type(ty))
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
            .unwrap_or(expression.clone());
        // The size of a size cast is read before its operand: one that is
        // not a positive constant integer is an error at the size (IEEE
        // 1800-2017 §6.24.1), and the operand is not read.
        let size = match self.cast_size_written(cast) {
            Some(size) if self.leaves_unread(&size, want) => match self.check_unread_bound(&size) {
                // The cast is integral at every size.
                Ok(()) => Some(32),
                Err(reported) => return reported,
            },
            Some(size) => match self.cast_width(&size) {
                Ok(width) => Some(width),
                Err(reported) => return reported,
            },
            None => None,
        };
        // A tagged union expression takes the type the cast writes (IEEE
        // 1800-2017 §11.9), which is read first. A signing cast and a
        // `const` cast write none.
        let from_operand = operand_cast(node);
        let gives_type = size.is_none() && from_operand.is_none() && Self::reaches_tagged(&inner);
        let written_type = if gives_type {
            match self.cast_type(cast, &DataType::Error, &expression, None) {
                // A type that failed is the one error.
                Ok((DataType::Error, _)) => return Self::poison(),
                Ok((ty, signing)) => {
                    self.give_context_type(&inner, &ty);
                    Some((ty, signing))
                }
                Err(reported) => return reported,
            }
        } else {
            None
        };
        // A cast that takes its type from its operand -- a signing cast or
        // `const` -- gives a stream no width of its own, so such a stream
        // does not stand where a dynamically sized operand is read.
        let cast_operand = |ev: &mut Self, ctx: Context, want: bool| {
            if from_operand.is_some() {
                ev.value_of_node(&inner, ctx, want)
            } else {
                ev.with_stream_source(&inner, |ev| ev.value_of_node(&inner, ctx, want))
            }
        };
        let operand = cast_operand(self, SELF, false);
        if operand.ty == DataType::Error {
            return Self::poison();
        }
        let written_type = match written_type {
            Some(written) => Ok(written),
            None => self.cast_type(cast, &operand.ty, &expression, size),
        };
        let (cast_type, signing) = match written_type {
            Ok(cast) => cast,
            Err(reported) => return reported,
        };
        let read = |ev: &mut Self, ctx: Context| cast_operand(ev, ctx, want);
        if cast_type == DataType::Error {
            return Self::poison();
        }
        // A cast to `void` does without the value of its operand (IEEE
        // 1800-2017 §6.24): the operand is read as it would be, and the
        // cast gives no value, as a function declared `void` does.
        if cast_type == DataType::Void {
            if want {
                read(self, SELF);
            }
            return Evaluated::new(DataType::Void, None);
        }
        if let Some(message) = cast_type.cast_operand_error(&operand.ty) {
            return self.error(inner.text_range(), message);
        }
        // An operand that is assignment compatible with the type gives what
        // an assignment stores (§6.24.1): one of an equivalent type (§6.22.2),
        // or an array of another kind whose elements are equivalent (§7.6).
        if operand.ty.is_aggregate() && cast_type.accepts_aggregate_assignment(&operand.ty) {
            // The operand was already typed in SELF. Repeating that walk
            // for a type query would double the work at each nested cast.
            let constant = matches!(from_operand, Some(WrittenCast::Const));
            let preserved = |ty: DataType, operand: Evaluated| Evaluated {
                state: operand.state,
                ..Evaluated::new(ty, operand.value)
            };
            if !want {
                return if constant {
                    preserved(cast_type, operand)
                } else {
                    Evaluated::new(cast_type, None)
                };
            }
            let evaluated = read(self, SELF);
            if evaluated.ty == DataType::Error {
                return Self::poison();
            }
            // A value the resolver holds under another shape than its type
            // is refused as an assignment refuses it.
            if evaluated
                .value
                .as_ref()
                .is_some_and(|value| !value.fits(&cast_type))
            {
                self.cannot_take(inner.text_range(), inner.text(), &evaluated.ty, &cast_type);
                return Self::poison();
            }
            // `const'` preserves the operand's value (§6.24.1). A conditional
            // can carry the unselected arm's queue bound in its type. Only
            // an explicit destination applies its bounds (§7.10.5).
            if constant {
                return preserved(cast_type, evaluated);
            }
            let value = evaluated.value.map(|value| value.convert_to(&cast_type));
            return Evaluated::new(cast_type, value);
        }
        // Any other cast of an unpacked array or struct, and one of an
        // integral value or a string to one, is a bit-stream cast (§6.24.3).
        if operand.ty.is_aggregate()
            || cast_type.is_aggregate()
                && (operand.ty.is_integral() || operand.ty == DataType::String)
        {
            return self.bit_stream_cast(node.text_range(), cast_type, &operand, want, |ev| {
                read(ev, SELF)
            });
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
        let evaluated = read(self, at);
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        if let Some(sign) = signing {
            // A signing cast preserves the operand's bits and the state it
            // would give a concatenation, including a bare literal's state.
            let two_state = evaluated.concatenated_two_state();
            let value = evaluated.value.map(|value| match value {
                Value::Int(bits, _) => Value::Int(bits, sign),
                other => other.convert_to(&cast_type),
            });
            return Evaluated::new(cast_type, value).computed(two_state);
        }
        // A cast to `string` gives a character for each byte that is not
        // zero (IEEE 1800-2017 §6.16): a byte with an `x` or a `z` bit names
        // no character, so it is an error at the operand.
        if cast_type == DataType::String
            && evaluated
                .value
                .as_ref()
                .is_some_and(|value| matches!(value, Value::Int(bits, _) if !bits.is_two_state()))
        {
            return self.error(
                inner.text_range(),
                "the operand of a cast to `string` holds an `x` or a `z` bit, which names no character",
            );
        }
        let value = evaluated.value.map(|value| {
            if cast_type.is_real() {
                value.cast_to_real(&cast_type)
            } else {
                value.convert_to(&cast_type)
            }
        });
        Evaluated::new(cast_type, value)
    }

    /// A bit-stream cast to `ty` (IEEE 1800-2017 §6.24.3): the bits of the
    /// operand, in the order a streaming concatenation takes them, fill the
    /// parts of the type in the order it declares them. `operand` is typed,
    /// and `read` gives its value.
    fn bit_stream_cast(
        &mut self,
        range: TextRange,
        ty: DataType,
        operand: &Evaluated,
        want: bool,
        read: impl FnOnce(&mut Self) -> Evaluated,
    ) -> Evaluated {
        // A known mismatch is rejected before the operand runs.
        if let Some(message) = stream_cast_error(&ty, operand) {
            return self.error(range, message);
        }
        if !want {
            return Evaluated::new(ty, None);
        }
        let evaluated = read(self);
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        let Some(value) = &evaluated.value else {
            return Evaluated::new(ty, None);
        };
        if let Some(message) = stream_cast_error(&ty, &evaluated) {
            return self.error(range, message);
        }
        // The one zero bit of an empty stream is only a placeholder.
        let parts = if evaluated.state == OperandState::Ignored {
            Some(Vec::new())
        } else {
            super::system::stream_parts(value, &evaluated.ty)
        };
        let bits: Vec<Bit> = parts.iter().flatten().flat_map(Vec4::to_bits).collect();
        match unpack(&ty, &bits) {
            Ok(value) => Evaluated::new(ty, Some(value)),
            Err(message) => self.error(range, message),
        }
    }

    /// Set membership (IEEE 1800-2017 §11.4.13): the operand against every
    /// member of the list, and against the two bounds of each range.
    /// Integral comparisons share the width and signedness of the whole
    /// set. Beside a string the comparison uses characters (§6.16).
    pub(crate) fn inside(&mut self, inside: &ast::InsideExpr, want: bool) -> Evaluated {
        let node = inside.syntax();
        let mut elements = operands_of(node).into_iter();
        let Some(operand) = elements.next() else {
            return self.error(node.text_range(), "`inside` has no operand");
        };
        let members: Vec<SyntaxElement> = elements.collect();
        match self.inside_members(&operand, &members, node.text_range(), want, false) {
            Ok(results) => flag(Some(results.into_iter().fold(Bit::Zero, bit_or)), false),
            Err(reported) => reported,
        }
    }

    /// The comparison of `operand` with each member of `members`, in
    /// order, as `inside` compares them (IEEE 1800-2017 §11.4.13): a value
    /// by the wildcard equality, a range `[low:high]` by its two bounds;
    /// `Bit::One` where the operand is inside the member, `Bit::Zero` where
    /// it is not and `Bit::X` where that is unknown. The members are typed
    /// before the operand is read, once. With `until_match`, the members
    /// after the first the operand is inside are not read and have no
    /// result, as the arms of a `case ... inside` after the one that runs
    /// are not (§12.5.2). `Err` is what was reported, at `report_at` for
    /// the comparison itself.
    pub(crate) fn inside_members(
        &mut self,
        operand: &SyntaxElement,
        members: &[SyntaxElement],
        report_at: TextRange,
        want: bool,
        until_match: bool,
    ) -> Result<Vec<Bit>, Evaluated> {
        let Some((operand_type, _)) = self.inside_type(operand, false, false) else {
            return Err(Self::poison());
        };
        let string_operand = operand_type == DataType::String;
        let mut saw_string = string_operand;
        let mut width = operand_type.bit_width().unwrap_or(0);
        let mut sign = operand_type.sign().unwrap_or(Sign::Signed);
        let mut integral_comparison = false;
        struct Comparison {
            member: SyntaxElement,
            kind: SyntaxKind,
            as_string: bool,
            array: bool,
        }
        // Classify each finite comparison before evaluating the selector so
        // even a later bound can set the width of its arithmetic (§11.4.13).
        let mut prepare = |member: SyntaxElement, kind| {
            let bound = kind != SyntaxKind::EQ2;
            if bound && is_unbounded_endpoint(&member) {
                return Ok(None);
            }
            // The selector supplies the union before this member or bound
            // contributes to the common comparison width (§11.9, §11.4.13).
            self.give_tagged_type(&self.untyped_tagged(&member), &operand_type);
            let (ty, array) = self
                .inside_type(&member, saw_string, !bound)
                .ok_or_else(Self::poison)?;
            let string_member = ty == DataType::String;
            saw_string |= string_member;
            let as_string = string_operand || string_member;
            if !as_string {
                integral_comparison = true;
                width = width.max(ty.bit_width().ok_or_else(Self::poison)?);
                sign = signs_together(sign, ty.sign().unwrap_or_default());
            } else if bound && !can_order_strings(operand, &operand_type, &member, &ty) {
                return Err(self.error(
                    member.text_range(),
                    format!(
                        "`<=` needs integral or real operands, not `{operand_type}` and `{ty}`"
                    ),
                ));
            }
            Ok(Some(Comparison {
                member,
                kind,
                as_string,
                array,
            }))
        };
        let mut items = Vec::new();
        for member in members {
            match member {
                SyntaxElement::Node(range) if range.kind() == SyntaxKind::VALUE_RANGE => {
                    let mut bounds = operands_of(range).into_iter();
                    let (Some(low), Some(high), None) =
                        (bounds.next(), bounds.next(), bounds.next())
                    else {
                        return Err(
                            self.error(range.text_range(), "a range of `inside` is `[low:high]`")
                        );
                    };
                    // One end at most is unbounded (§11.4.13).
                    if is_unbounded_endpoint(&low) && is_unbounded_endpoint(&high) {
                        return Err(self.error(
                            range.text_range(),
                            "a value range cannot be unbounded on both sides",
                        ));
                    }
                    items.push([
                        prepare(low, SyntaxKind::GE)?,
                        prepare(high, SyntaxKind::LE)?,
                    ]);
                }
                member => items.push([prepare(member.clone(), SyntaxKind::EQ2)?, None]),
            }
        }
        if !want {
            return Ok(Vec::new());
        }
        if let Err(message) = checked_width(width, "the comparison") {
            return Err(self.error(report_at, message));
        }
        let at = Context {
            width: Some(width),
            sign: Some(sign),
            zero_replication: false,
        };
        // The arithmetic of an integral selector must be read at its own
        // width and sign beside a string (§6.16), and at the common width
        // and sign beside an integral member (§11.4.13). Resizing the result
        // of one computation cannot recover bits lost by the other. Reuse
        // self-determined reads (including function calls) in both contexts.
        let mixed = integral_comparison && saw_string;
        let owns_reads = mixed && self.shared_reads.is_none();
        if owns_reads {
            self.shared_reads = Some(Default::default());
        }
        let selector_context = if integral_comparison { at } else { SELF };
        let value = self.eval_element(operand, selector_context, true).value;
        let own_value = if mixed && value.is_some() {
            self.eval_element(operand, SELF, true).value
        } else {
            None
        };
        if owns_reads {
            self.shared_reads = None;
        }
        let Some(value) = value else {
            return Err(Self::poison());
        };
        let selector_bits = if integral_comparison {
            integral_bits(&value).map(|bits| bits.resized(width, sign))
        } else {
            None
        };
        let selector_string = if mixed {
            let Some(own_value) = own_value else {
                return Err(Self::poison());
            };
            string_of(&own_value)
        } else if saw_string {
            string_of(&value)
        } else {
            None
        };
        let mut compare = |test: Comparison| {
            let ctx = if test.as_string || test.array {
                SELF
            } else {
                at
            };
            let value = self.eval_element(&test.member, ctx, true).value?;
            // An unpacked array is traversed down to its singular elements,
            // and the operand is inside it when it is inside one of them
            // (§11.4.13).
            let mut leaves = Vec::new();
            if test.array {
                flatten_elements(&value, &mut leaves);
            } else {
                leaves.push(&value);
            }
            let mut result = Bit::Zero;
            for leaf in leaves {
                let bit = if test.as_string {
                    compare_strings(test.kind, selector_string.as_ref()?, &string_of(leaf)?)
                } else {
                    let selector = selector_bits.as_ref()?;
                    let bits = integral_bits(leaf)?.resized(width, sign);
                    match test.kind {
                        SyntaxKind::GE => selector.ge(&bits, sign),
                        SyntaxKind::LE => selector.le(&bits, sign),
                        SyntaxKind::EQ2 => wildcard_eq(selector, &bits),
                        _ => unreachable!("an inside comparison"),
                    }
                };
                result = bit_or(result, bit);
            }
            Some(result)
        };
        let mut results = Vec::new();
        for item in items {
            // A range must satisfy each finite bound.
            let mut matched = Bit::One;
            for test in item.into_iter().flatten() {
                let result = compare(test).ok_or_else(Self::poison)?;
                matched = match (matched, result) {
                    (Bit::Zero, _) | (_, Bit::Zero) => Bit::Zero,
                    (Bit::One, Bit::One) => Bit::One,
                    _ => Bit::X,
                };
            }
            results.push(matched);
            if until_match && matched == Bit::One {
                break;
            }
        }
        Ok(results)
    }

    /// The type of the operand or of a member of `inside`, and the error
    /// where it is of another type. With `array_ok`, a member may be an
    /// unpacked array whose singular elements are integral or strings; the
    /// type is then that of its element and the `bool` is set.
    fn inside_type(
        &mut self,
        element: &SyntaxElement,
        beside_string: bool,
        array_ok: bool,
    ) -> Option<(DataType, bool)> {
        let ty = self.element_type(element);
        if ty.is_integral() || ty == DataType::String {
            return Some((ty, false));
        }
        if array_ok {
            let mut leaf = ty.clone();
            let mut array = false;
            while let DataType::Array(inner) = &leaf {
                array = true;
                leaf = inner.element_type();
            }
            if array && (leaf.is_integral() || leaf == DataType::String) {
                return Some((leaf, true));
            }
        }
        if ty != DataType::Error {
            let required = if beside_string {
                "beside a string shall be a string or an integral value"
            } else {
                "shall be integral"
            };
            self.error(
                element.text_range(),
                format!("an operand of `inside` {required}, and this is a {ty}"),
            );
        }
        None
    }

    /// Resolve a slice size before reading the stream (§11.4.14.2). A type
    /// parameter supplies its width and a value parameter supplies its value.
    fn stream_slice_size(&mut self, size: &SyntaxNode) -> Result<u32, Evaluated> {
        let range = size.text_range();
        let ty = if let Some(expr) = ast::exprs(size).next() {
            let evaluated = self.in_constant_scope().eval(&expr, SELF, true);
            if evaluated.ty == DataType::Error {
                return Err(Self::poison());
            }
            if !evaluated.is_type {
                let number = match evaluated.value {
                    Some(Value::Int(bits, sign)) => index_number(&bits, sign).unwrap_or_else(Some),
                    _ => None,
                };
                return match number {
                    Some(n @ 1..) => u32::try_from(n).map_err(|_| {
                        self.error(range, format!(
                            "the slice size of a streaming concatenation is too wide: the widest is {}",
                            u32::MAX
                        ))
                    }),
                    _ => Err(self.error(range,
                        "the slice size of a streaming concatenation shall be a positive constant integer")),
                };
            }
            // A type identifier is a simple_type in Annex A.2.2.1. A select
            // on that identifier or a type reference is not a simple_type.
            let simple_name = matches!(Self::unwrap(&expr), Unwrapped::Node(path)
                if path.kind() == SyntaxKind::PATH_EXPR && !path.children_with_tokens()
                    .any(|part| matches!(part.kind(), SyntaxKind::SELECT | SyntaxKind::DOT)));
            if !simple_name {
                return Err(self.error(
                    range,
                    "a streaming slice size that names a type must be a simple type",
                ));
            }
            evaluated.ty
        } else {
            // The parser stores a built-in type keyword directly in SLICE_SIZE.
            self.data_type(size)
        };
        match stream_slice_bits(&ty) {
            Some(bits @ 1..) => u32::try_from(bits).map_err(|_| {
                self.error(range, format!("the streaming slice size of {bits} bits is too wide"))
            }),
            _ => Err(self.error(range, format!(
                "the streaming slice size requires a type with a fixed positive width, and this is `{ty}`"
            ))),
        }
    }

    /// A streaming concatenation `{<< [size] { ... }}` or `{>> [size] { ... }}`:
    /// every operand is self-determined and the width is their sum; `<<`
    /// reverses the order of the slices and `>>` keeps it (IEEE 1800-2017
    /// §11.4.14).
    pub(crate) fn streaming(&mut self, streaming: &ast::StreamConcat, want: bool) -> Evaluated {
        let node = streaming.syntax();
        let slice = match streaming.slice_size() {
            Some(size) => match self.stream_slice_size(&size) {
                Ok(width) => width,
                Err(reported) => return reported,
            },
            None => 1,
        };
        let placed = self.stream_source == Some(node.text_range());
        // Whether an operand gave no value and no type gives its width, and
        // what is known of the width of the operands together.
        let mut unread = false;
        let mut held = Some(StreamWidth::exact(0));
        let mut parts: Vec<Vec4> = Vec::new();
        let mut total = 0u128;
        let mut operands = streaming.expressions().peekable();
        while let Some(expression) = operands.next() {
            // A range after `with` gives the operand before it the elements
            // the range names (§11.4.14.4).
            let with = operands.next_if(|node| node.kind() == SyntaxKind::WITH_CLAUSE);
            let evaluated = match &with {
                Some(with) => self.stream_with(&expression, with, placed, want),
                None => self.stream_operand(&expression, placed, want),
            };
            if evaluated.ty == DataType::Error {
                return Self::poison();
            }
            // A stream inside this one that holds no bit adds none: the zero
            // bit it stands for is that of a whole value alone. A nested
            // stream need not have a value for its width to be known.
            if evaluated.state == OperandState::Ignored {
                continue;
            }
            // An integral operand is one part. An unpacked array or struct
            // of a fixed width is the parts of its elements, from the left
            // bound, and of its members, in the order declared (§11.4.14.1).
            let integral = evaluated.ty.bit_width();
            // `None` for an operand whose width its value alone gives.
            let width = match integral {
                Some(width) => Some(u128::from(width)),
                None if super::system::is_bit_stream(&evaluated.ty) => {
                    stream_slice_bits(&evaluated.ty)
                }
                None => {
                    return self.error(expression.text_range(), format!(
                        "an operand of a streaming concatenation must have a bit-stream type, and this is `{}`",
                        evaluated.ty
                    ))
                }
            };
            if width.is_none() && !placed {
                return self.unsupported(expression.text_range(), UNPLACED_OPERAND);
            }
            // Refused before the bits of a wide aggregate are built.
            total = total.saturating_add(width.unwrap_or(0));
            if total > u128::from(MAX_WIDTH) {
                return self.error(node.text_range(), "the streaming concatenation is too wide");
            }
            let bits = evaluated.value.as_ref().and_then(|value| match integral {
                Some(_) => integral_bits(value).map(|bits| vec![bits]),
                None => super::system::stream_parts(value, &evaluated.ty),
            });
            let known = match (evaluated.state, &bits, width) {
                (OperandState::OpenStream(width), ..) => {
                    unread = true;
                    Some(*width)
                }
                (_, _, Some(width)) => Some(StreamWidth::exact(width)),
                (_, Some(bits), None) => Some(StreamWidth::exact(
                    bits.iter().map(|part| u128::from(part.width())).sum(),
                )),
                (_, None, None) => StreamWidth::of_type(&evaluated.ty),
            };
            held = held.zip(known).and_then(|(held, known)| held.and(known));
            match (bits, width) {
                (Some(bits), Some(_)) => parts.extend(bits),
                (Some(bits), None) => {
                    let read: u128 = bits.iter().map(|part| u128::from(part.width())).sum();
                    total = total.saturating_add(read);
                    if total > u128::from(MAX_WIDTH) {
                        return self
                            .error(node.text_range(), "the streaming concatenation is too wide");
                    }
                    parts.extend(bits);
                }
                (None, Some(width)) => parts.push(Vec4::unknown(width as u32)),
                (None, None) => unread = true,
            }
        }
        // No integral value has no bits: a stream of empty operands is one
        // zero bit, which a target is filled with zeros from.
        let empty = parts.iter().all(|part| part.width() == 0);
        if empty {
            parts = vec![Vec4::zero(1)];
        }
        let references: Vec<&Vec4> = parts.iter().collect();
        let stream = Vec4::concat(&references);
        let total = stream.width();
        // `>>` keeps the order of the slices, so the stream is the result. `<<`
        // takes slices from the right: the first is the least significant, and
        // the last, the most significant, is short when the width is not a
        // multiple of the slice size (IEEE 1800-2017 §11.4.14.2).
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
        let evaluated = Evaluated::new(
            DataType::vector(total, Sign::Unsigned),
            (want && !unread).then_some(Value::Int(value, Sign::Unsigned)),
        );
        if unread {
            Evaluated {
                state: OperandState::OpenStream(Box::new(held.unwrap_or_else(StreamWidth::any))),
                ..evaluated
            }
        } else if empty {
            evaluated.ignored()
        } else {
            evaluated
        }
    }

    /// An operand of a streaming concatenation. One that is itself a stream
    /// takes the place of the stream it stands in: it may read a dynamically
    /// sized operand only where that stream may (§11.4.14). An unplaced
    /// stream passes no permission down, so a nested stream is reported
    /// where a bare one is.
    fn stream_operand(&mut self, expression: &SyntaxNode, placed: bool, want: bool) -> Evaluated {
        if placed {
            self.with_stream_source(expression, |this| {
                this.value_of_node(expression, SELF, want)
            })
        } else {
            self.value_of_node(expression, SELF, want)
        }
    }

    /// A stream operand with a range, `array with [ range ]` (IEEE 1800-2017
    /// §11.4.14.4). In a stream that is read the range behaves as a slice of
    /// the array does: the operand gives the elements the range names, in
    /// the order the array counts them, and as many as the range names. The
    /// result is an array of those elements, whose width the range gives and
    /// no type does, so it is read where a dynamically sized operand is.
    ///
    /// The array has one unpacked dimension, and is a fixed-size array, a
    /// dynamic array or a queue. The range is `[index]`, `[left:right]`,
    /// `[base+:count]` or `[base-:count]`, each an integral expression read
    /// where the stream is, so a variable of a constant function can name
    /// the elements. The bounds shall lie within the bounds of a fixed-size
    /// array and name no negative index of a dynamic array or a queue; past
    /// the elements one of these holds, the range gives the value of an
    /// element that does not exist (Table 7-1). A count of zero, and a range
    /// of a queue whose left bound is above its right (§7.10.1), name none.
    ///
    /// The range is read immediately before its array is, so a call in it
    /// runs first: the array is read again after one.
    fn stream_with(
        &mut self,
        operand: &SyntaxNode,
        with: &SyntaxNode,
        placed: bool,
        want: bool,
    ) -> Evaluated {
        let Some(select) = with.child_node(SyntaxKind::SELECT) else {
            return self.error(
                with.text_range(),
                "`with` in a streaming concatenation takes a range in brackets",
            );
        };
        let bounds: Vec<SyntaxNode> = ast::exprs(&select).collect();
        let operator = select
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .map(|token| token.kind())
            .find(|kind| matches!(kind, SyntaxKind::PLUS_COLON | SyntaxKind::DASH_COLON));
        if !matches!((bounds.len(), operator), (1, None) | (2, _)) {
            return self.error(
                select.text_range(),
                "the `with` range of a streaming concatenation is one index or two bounds",
            );
        }
        let counts =
            counts_from_last(&select) || bounds.iter().any(|bound| last_index(bound).is_some());
        // A call in the range can write what the operand reads. Where the
        // operand holds a call too it is not read twice, so it is read for
        // its type alone until the range has run, and `$` has no length to
        // count from.
        let calls = want && contains_call(&select);
        let late = calls && contains_call(operand);
        if late && counts {
            return self.unsupported(
                with.text_range(),
                "a `$` in a `with` range that holds a call, after a stream operand that holds \
                 one,",
            );
        }
        let mut read = self.stream_operand(operand, placed, want && !late);
        if read.ty == DataType::Error {
            return Self::poison();
        }
        let dimension = read
            .ty
            .array()
            .filter(|array| array.dims.len() == 1 && array.element.array().is_none())
            .map(|array| (array.dims[0].clone(), array.element_type()));
        let (dimension, element) = match dimension {
            Some((
                dimension @ (ArrayDimension::Fixed(_)
                | ArrayDimension::Dynamic
                | ArrayDimension::Queue { .. }),
                element,
            )) => (dimension, element),
            _ => {
                return self.error(
                    operand.text_range(),
                    format!(
                        "the operand of a `with` range in a streaming concatenation shall be a \
                         fixed-size array, a dynamic array or a queue of one dimension, and this \
                         is `{}`",
                        read.ty
                    ),
                )
            }
        };
        if !super::system::is_bit_stream(&read.ty) {
            return self.error(operand.text_range(), format!(
                "an operand of a streaming concatenation must have a bit-stream type, and this is `{}`",
                read.ty
            ));
        }
        let whole = operand.text_range().cover(with.text_range());
        if !placed {
            return self.unsupported(whole, UNPLACED_OPERAND);
        }
        let ranged = DataType::Array(ArrayType {
            element: Box::new(element.clone()),
            dims: vec![ArrayDimension::Dynamic],
        });
        let declared = match dimension {
            ArrayDimension::Fixed(declared) => Some(declared),
            _ => None,
        };
        let queue = matches!(dimension, ArrayDimension::Queue { .. });
        // `$` in a bound is the index of the last element the queue holds
        // (§7.10.1), and stands for nothing in the range of another array.
        if !queue {
            if let Some(dollar) = bounds.iter().find_map(last_index) {
                return self.error(
                    dollar,
                    format!(
                        "`$` selects the last element of a queue, and `{}` is not a queue",
                        read.ty
                    ),
                );
            }
        }
        let before = held_count(&read.value);
        let last = queue.then(|| {
            before
                .and_then(|len| i128::try_from(len).ok())
                .map(|len| len - 1)
        });
        let enclosing = std::mem::replace(&mut self.queue_last, last);
        let enclosing_constant = std::mem::replace(&mut self.queue_constant, false);
        let known: Result<Vec<Bound>, Evaluated> = bounds
            .iter()
            .map(|bound| {
                self.known_bound(
                    bound,
                    want,
                    "a bound of the `with` range of a streaming concatenation shall be a known \
                     integer",
                )
            })
            .collect();
        self.queue_last = enclosing;
        self.queue_constant = enclosing_constant;
        let known = match known {
            Ok(known) => known,
            Err(reported) => return reported,
        };
        if calls {
            read = self.stream_operand(operand, placed, true);
            if read.ty == DataType::Error {
                return Self::poison();
            }
            // `$` counted from a length the queue no longer has.
            if counts && before.is_some() && held_count(&read.value) != before {
                return self.unsupported(select.text_range(), COUNT_CHANGED);
            }
        }
        let (true, Some(Value::Array(elements))) = (want, &read.value) else {
            let width = self.unread_range_width(&element, &bounds, operator, declared, queue);
            return Evaluated {
                state: OperandState::OpenStream(Box::new(width)),
                ..Evaluated::new(ranged, None)
            };
        };
        let known: Vec<i128> = known
            .iter()
            .filter_map(|bound| match bound {
                Bound::Known(number) => Some(*number),
                Bound::Last | Bound::Unknown => None,
            })
            .collect();
        // The indices the range names, from the first streamed to the last.
        let named = match (known.as_slice(), operator) {
            ([index], None) => Some(Range::new(*index, *index)),
            ([left, right], None) => {
                let ascending = declared.is_none_or(|declared| declared.is_ascending());
                let one = declared.is_some_and(|declared| declared.left == declared.right);
                if left == right || one || (left < right) == ascending {
                    Some(Range::new(*left, *right))
                } else if queue {
                    None
                } else {
                    return self.error(
                        select.text_range(),
                        "the `with` range reverses the direction the array counts its elements in",
                    );
                }
            }
            ([base, count], Some(operator)) => {
                if *count < 0 {
                    return self.error(
                        bounds[1].text_range(),
                        "the number of elements a `with` range names shall not be negative",
                    );
                }
                let counted = declared.unwrap_or(Range::new(0, 1));
                (*count > 0).then(|| {
                    counted.indexed_slice(*base, count - 1, operator == SyntaxKind::PLUS_COLON)
                })
            }
            _ => return Evaluated::new(ranged, None),
        };
        let Some(named) = named else {
            return Evaluated::new(ranged, Some(Value::Array(Vec::new())));
        };
        let (low, high) = (named.left.min(named.right), named.left.max(named.right));
        match declared {
            Some(declared) => {
                if declared.position(low).is_none() || declared.position(high).is_none() {
                    return self.error(
                        select.text_range(),
                        format!(
                            "the `with` range of a fixed-size array shall lie within its bounds \
                             `{declared}`, and this one names `[{low}:{high}]`"
                        ),
                    );
                }
            }
            None if low < 0 => {
                return self.error(
                    select.text_range(),
                    "the `with` range of a dynamic array or a queue shall name no negative index",
                );
            }
            None => {}
        }
        // Refused before the elements past the end of the array are made.
        let count = named.checked_len().unwrap_or(u128::MAX);
        let bits = stream_slice_bits(&element).unwrap_or(0);
        if count > u128::from(MAX_WIDTH) || count.saturating_mul(bits) > u128::from(MAX_WIDTH) {
            return self.error(whole, "the streaming concatenation is too wide");
        }
        let mut absent = None;
        let mut values = Vec::with_capacity(count as usize);
        for position in 0..count as usize {
            let index = named.index_at(position).expect("inside the named range");
            let place = match declared {
                Some(declared) => declared.position(index),
                None => usize::try_from(index).ok(),
            };
            match place.and_then(|place| elements.get(place)) {
                Some(value) => values.push(value.clone()),
                None => {
                    if absent.is_none() {
                        absent = match Value::checked_initial(&element) {
                            Ok(value) => Some(value),
                            Err(message) => return self.error(select.text_range(), message),
                        };
                    }
                    values.extend(absent.clone());
                }
            }
        }
        Evaluated::new(ranged, Some(Value::Array(values)))
    }

    /// What the `with` range of a stream operand gives of its width where
    /// the array is not read (IEEE 1800-2017 §11.4.14.4). One index names one
    /// element whatever its value. A range with constant bounds and an
    /// indexed range with a constant count name as many as they write.
    /// Any other `[left:right]` names at least one, but for a queue, where
    /// a left bound above the right one names none (§7.10.1). The declared
    /// bounds and any known endpoint limit an unknown count. Only the value
    /// pass checks the selected indices, since the range may never be read.
    /// A bound that holds a call is not read for a type alone.
    fn unread_range_width(
        &mut self,
        element: &DataType,
        bounds: &[SyntaxNode],
        operator: Option<SyntaxKind>,
        declared: Option<Range>,
        queue: bool,
    ) -> StreamWidth {
        let mut constant = |bound: &SyntaxNode| {
            if contains_call(bound) {
                return None;
            }
            let (value, diagnostics) = self.probe(|probe| probe.eval(bound, SELF, true).value);
            match value.filter(|_| diagnostics.is_empty())? {
                Value::Int(bits, sign) => index_number(&bits, sign).ok()?,
                _ => None,
            }
        };
        let Some(element) = StreamWidth::of_type(element) else {
            return StreamWidth::any();
        };
        let [first, second] = bounds else {
            return element;
        };
        let (first, second) = (constant(first), constant(second));
        let ascending = declared.is_none_or(|range| range.is_ascending());
        let count = match (first, operator, second) {
            (_, Some(_), Some(count)) => u128::try_from(count).ok(),
            (Some(left), None, Some(right)) if left == right || (left < right) == ascending => {
                left.abs_diff(right).checked_add(1)
            }
            (Some(_), None, Some(_)) if queue => Some(0),
            _ => None,
        };
        if let Some(count) = count {
            return element
                .repeated(count, count)
                .unwrap_or_else(StreamWidth::any);
        }
        // A nonempty indexed range includes its base. Outside the array
        // only a count of zero is possible, for either indexed operator.
        let span = |a: i128, b: i128| a.abs_diff(b).saturating_add(1);
        let maximum = match (declared, first, operator, second) {
            (Some(range), Some(base), Some(_), _) if range.position(base).is_none() => 0,
            (Some(range), Some(base), Some(op), _) => {
                let end = if op == SyntaxKind::PLUS_COLON {
                    range.left.max(range.right)
                } else {
                    range.left.min(range.right)
                };
                span(base, end)
            }
            (Some(range), Some(left), None, _) => span(left, range.right),
            (Some(range), _, None, Some(right)) => span(range.left, right),
            (Some(range), ..) => range.checked_len().unwrap_or(u128::MAX),
            (None, Some(base), Some(_), _) if base < 0 => 0,
            (None, Some(base), Some(SyntaxKind::DASH_COLON), _) => span(0, base),
            (None, _, None, Some(right)) => span(0, right),
            _ => u128::MAX,
        };
        let minimum = u128::from(operator.is_none() && !queue);
        element
            .repeated(minimum, maximum)
            .unwrap_or_else(StreamWidth::any)
    }

    // ---- assignment patterns (IEEE 1800-2017 §10.9) ------------------------------

    /// A `new [ size ] [ ( source ) ]` at the top of an expression: a
    /// dynamic array of `size` elements in the type its target gives
    /// (IEEE 1800-2017 §7.5.1, §7.6). The target shall be a dynamic array,
    /// and the value is read in a constant function alone, `new` giving the
    /// array its elements at run time. The size is a constant, known,
    /// nonnegative integer. An optional assignment-compatible array
    /// supplies the leading elements in order and each remaining element
    /// takes its type's default value; the value in parentheses is read
    /// once, and each element it gives is charged.
    pub(super) fn new_elements(
        &mut self,
        node: &ast::NewExpr,
        brackets: &SyntaxNode,
        target: Option<&DataType>,
        want: bool,
    ) -> Evaluated {
        let range = node.syntax().text_range();
        let ty = match target {
            Some(ty @ DataType::Array(array)) => {
                if !matches!(array.dims.first(), Some(ArrayDimension::Dynamic)) {
                    return self.error(
                        range,
                        format!(
                            "`new` gives a dynamic array its elements, and the target has type `{ty}`"
                        ),
                    );
                }
                ty
            }
            Some(DataType::Error) => return Self::poison(),
            Some(other) => {
                return self.error(
                    range,
                    format!(
                    "`new` gives a dynamic array its elements, and the target has type `{other}`"
                ),
                )
            }
            None => return self.error(range, MISPLACED_NEW),
        };
        if want && !self.scope.is_constant_function() {
            return self.error(
                range,
                "`new` gives a dynamic array its elements at run time, and a constant expression \
                 outside a constant function cannot hold it",
            );
        }
        let element = ty.array().expect("a dynamic array").element_type();
        let Ok([count]) = <[SyntaxNode; 1]>::try_from(ast::exprs(brackets).collect::<Vec<_>>())
        else {
            return self.error(brackets.text_range(), "the size of `new` is one expression");
        };
        let size = match self.new_size_for(&count, want) {
            Index::Known { number } => Some(number),
            Index::Unknown if want => {
                // A size that is known but past what an index can hold
                // gives the array too many elements; one that is not known
                // is an error of its own.
                return match self.value_of_node(&count, SELF, true).value {
                    Some(Value::Int(bits, _)) if bits.is_two_state() => {
                        self.error(range, "the new array would have too many elements")
                    }
                    _ => self.error(
                        count.text_range(),
                        "the size of `new` shall be a known integer",
                    ),
                };
            }
            Index::Unknown => None,
            Index::Broken => return Self::poison(),
        };
        if size.is_some_and(|size| size < 0) {
            return self.error(
                count.text_range(),
                "the size of `new` shall not be negative",
            );
        }
        // The value in parentheses gives the elements their values (§7.5.1).
        let mut source = Vec::new();
        if let Some(list) = node.args() {
            let trailing = list.has_trailing_comma();
            let args: Vec<ast::Arg> = list.args().collect();
            let [arg] = args.as_slice() else {
                return self.error(
                    list.syntax().text_range(),
                    "`new` takes one array in parentheses, the source of its elements",
                );
            };
            if trailing || arg.is_empty() || arg.name().is_some() {
                return self.error(
                    list.syntax().text_range(),
                    "`new` takes one array in parentheses, the source of its elements",
                );
            }
            let at = arg.syntax().text_range();
            let text = arg.syntax().text().to_owned();
            let evaluated = self.argument_typed(arg, ty, want);
            if evaluated.ty == DataType::Error {
                return Self::poison();
            }
            if want && evaluated.value.is_none() {
                return self.error(at, "the value in parentheses of `new` is not a constant");
            }
            // The value is an array the target takes (§7.5.1, §7.6), copied
            // element by element: truncated, or padded with the default.
            if evaluated.ty.array().is_none() || !ty.accepts_aggregate_assignment(&evaluated.ty) {
                self.cannot_take(at, &text, &evaluated.ty, ty);
                return Self::poison();
            }
            if let Some(value) = evaluated.value {
                if !value.fits(ty) {
                    self.cannot_take(at, &text, &evaluated.ty, ty);
                    return Self::poison();
                }
                let Value::Array(copied) = value else {
                    return Self::poison();
                };
                source = copied;
            }
        }
        // A declaration at run time reads the type alone: its elements are
        // not made, and no constant budget is charged.
        let Some(size) = size.filter(|_| want) else {
            return Evaluated::new(ty.clone(), None);
        };
        if size > i128::from(MAX_WIDTH) {
            return self.error(range, "the new array would have too many elements");
        }
        let size = size as usize;
        let mut budget = AggregateSize::default();
        let mut values = Vec::new();
        for copied in source.into_iter().take(size) {
            let value = copied.convert_to(&element);
            if let Err(message) = budget.charge_slot(&element, &value, 1) {
                return self.error(range, message);
            }
            values.push(value);
        }
        if values.len() < size {
            let Some(default) = Value::initial(&element) else {
                return self.error(
                    range,
                    format!("`new` gives no value to an element of type `{element}`"),
                );
            };
            if let Err(message) = budget.charge_slot(&element, &default, size - values.len()) {
                return self.error(range, message);
            }
            values.resize(size, default);
        }
        Evaluated::new(ty.clone(), Some(Value::Array(values)))
    }

    /// An unpacked array concatenation (§10.10, §7.10.4). An item
    /// assignable to one element contributes exactly one, even when it
    /// is itself an array. Otherwise splice just its outer dimension.
    /// Read each item once, with no width or array context from outside.
    pub(super) fn unpacked_concatenation(
        &mut self,
        node: &SyntaxNode,
        ty: &DataType,
        origin: PatternOrigin,
        want: bool,
    ) -> Evaluated {
        let range = node.text_range();
        let array = ty.array().expect("an unpacked array target");
        let fixed =
            match array.dims.first() {
                Some(ArrayDimension::Fixed(bounds)) => {
                    let Some(count) = bounds.checked_len() else {
                        return self.error(range, "the array has too many elements");
                    };
                    Some(count)
                }
                Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => None,
                _ => return self.error(
                    range,
                    "an associative array cannot be the target of an unpacked array concatenation",
                ),
            };
        if node.kind() == SyntaxKind::REPLICATION {
            return self.error(
                range,
                "an unpacked array concatenation cannot use replication",
            );
        }
        let element = array.element_type();
        let mut budget = AggregateSize::new(origin.declared_bits(ty));
        if want {
            if let Err(message) = budget.check() {
                return self.error(range, message);
            }
        }
        // Count all contributions, including those that exceed a bound.
        // A fixed target need never allocate space for excess elements.
        let capacity = fixed.unwrap_or_else(|| array_capacity(ty) as u128);
        let mut values = Vec::new();
        let mut count = 0u128;
        let mut unknown_length = false;
        for item in operands_of(node) {
            let at = item.text_range();
            if let SyntaxElement::Node(inner) = &item {
                if let Some(pattern) = whole_expression::<ast::AssignPattern>(inner) {
                    return self.error(
                        pattern.syntax().text_range(),
                        "an untyped assignment pattern has no self-determined type \
                         for an item of an unpacked array concatenation",
                    );
                }
            }
            let read = self.value_of_element(&item, SELF, want);
            if read.ty == DataType::Error {
                if self.checking_parameter_reads {
                    continue;
                }
                return Self::poison();
            }
            let incompatible = |this: &mut Self| {
                this.error(
                    at,
                    format!(
                        "an item of type `{}` in an unpacked array concatenation shall be \
                         assignment compatible with `{element}` or an array of compatible elements",
                        read.ty
                    ),
                )
            };
            let splice = if element.incompatible_assignment_from(&read.ty) {
                let Some(source) = read.ty.array() else {
                    return incompatible(self);
                };
                if source.dims.is_empty()
                    || element.incompatible_assignment_from(&source.element_type())
                {
                    return incompatible(self);
                }
                Some(source)
            } else {
                None
            };
            if !want {
                // Even an untaken branch has a count when every array
                // spliced into it has a fixed outer dimension.
                match splice.and_then(|source| source.dims.first()) {
                    None => count = count.saturating_add(1),
                    Some(ArrayDimension::Fixed(bounds)) => {
                        count = count.saturating_add(bounds.checked_len().unwrap_or(u128::MAX));
                    }
                    Some(_) => unknown_length = true,
                }
                continue;
            }
            let Some(value) = read.value else {
                return Evaluated::new(ty.clone(), None);
            };
            let mut append = |part: &Value| {
                count = count.saturating_add(1);
                if !part.fits(&element) {
                    return Err(incompatible(self));
                }
                if matches!(origin, PatternOrigin::Parameter)
                    && element == DataType::String
                    && part.bits().is_some_and(|bits| !bits.is_two_state())
                {
                    return Err(self.error(at, "a string parameter given a value with x or z bits"));
                }
                // Check every item, but only allocate and charge the prefix
                // retained by a bounded queue (§7.10.3).
                if (values.len() as u128) < capacity {
                    let value = part.convert_to(&element);
                    budget
                        .charge_slot(&element, &value, 1)
                        .map_err(|message| self.error(range, message))?;
                    values.push(value);
                }
                Ok(())
            };
            let result = match (splice, value) {
                (None, value) => append(&value),
                (Some(_), Value::Array(parts)) => parts.iter().try_for_each(append),
                // Only stored entries contribute, in index order (§7.8).
                // A wildcard index orders even signed keys as unsigned.
                (Some(source), Value::Assoc(mut entries, _)) => {
                    let sign = source.key_sign();
                    entries.sort_by(|(a, _), (b, _)| compare_assoc_keys(a, b, sign));
                    entries.iter().try_for_each(|(_, part)| append(part))
                }
                _ => return incompatible(self),
            };
            if let Err(reported) = result {
                return reported;
            }
        }
        if let Some(expected) = fixed {
            if count > expected || (!unknown_length && count != expected) {
                let minimum = if unknown_length { "at least " } else { "" };
                let plural = |n| if n == 1 { "element" } else { "elements" };
                return self.error(
                    range,
                    format!(
                        "the unpacked array concatenation gives {minimum}{count} {}, \
                         and `{ty}` has {expected} {}",
                        plural(count),
                        plural(expected),
                    ),
                );
            }
        }
        Evaluated::new(ty.clone(), want.then_some(Value::Array(values)))
    }

    /// The expressions a type given to `node` reaches, itself aside (IEEE
    /// 1800-2017 §10.8): the one in parentheses, both branches of a
    /// conditional and every corner of a `min:typ:max`. Any other form keeps
    /// the types of its operands to itself and has none.
    fn context_parts(node: &SyntaxNode) -> Vec<SyntaxElement> {
        match node.kind() {
            SyntaxKind::PAREN_EXPR => ast::ParenExpr::from_syntax(node.clone())
                .inner()
                .map(SyntaxElement::Node)
                .into_iter()
                .collect(),
            SyntaxKind::CONDITIONAL_EXPR => operands(node).into_iter().skip(1).collect(),
            SyntaxKind::MIN_TYP_MAX => operands(node),
            _ => Vec::new(),
        }
    }

    /// The tagged union expressions `operand` gives no type of its own, which
    /// need one from around it (IEEE 1800-2017 §11.9). Empty when `operand`
    /// has a type and can give it to another. A branch of a conditional takes
    /// the type of the other, so a conditional needs one only when both of
    /// its branches do; a corner of a `min:typ:max` is an alternative to the
    /// others and takes nothing from them, so each corner needs its own.
    pub(super) fn untyped_tagged(&self, operand: &SyntaxElement) -> Vec<SyntaxNode> {
        // Evaluation reports an operand that nests deeper than this.
        Self::untyped_within(operand, self.options.max_depth)
    }

    fn untyped_within(operand: &SyntaxElement, depth: u32) -> Vec<SyntaxNode> {
        #[cfg(test)]
        tests::UNTYPED_STEPS.with(|steps| steps.set(steps.get() + 1));
        let (SyntaxElement::Node(node), Some(depth)) = (operand, depth.checked_sub(1)) else {
            return Vec::new();
        };
        let Unwrapped::Node(node) = Self::unwrap(node) else {
            return Vec::new();
        };
        if node.kind() == SyntaxKind::TAGGED_EXPR {
            return vec![node];
        }
        // One branch that has a type settles a conditional, and the other is
        // not walked: `conditional` asks this of both branches at each level
        // of a nest, so a chain of `?:` would be walked whole from every arm.
        let conditional = node.kind() == SyntaxKind::CONDITIONAL_EXPR;
        let mut found = Vec::new();
        for part in Self::context_parts(&node) {
            let untyped = Self::untyped_within(&part, depth);
            if conditional && untyped.is_empty() {
                return Vec::new();
            }
            found.extend(untyped);
        }
        found
    }

    /// The expressions an assignment-like context reaches, in source order
    /// (§10.8). In particular it reaches the results of a conditional, but
    /// stops before its predicate or the arguments of a call. All corners
    /// are checked, but only the selected corner gives the result its width.
    fn context_leaves(
        operand: &SyntaxNode,
        corner: Option<DelayCorner>,
    ) -> impl Iterator<Item = SyntaxNode> {
        let mut pending = vec![SyntaxElement::Node(operand.clone())];
        std::iter::from_fn(move || {
            while let Some(element) = pending.pop() {
                let SyntaxElement::Node(node) = element else {
                    continue;
                };
                let Unwrapped::Node(node) = Self::unwrap(&node) else {
                    continue;
                };
                let parts = Self::context_parts(&node);
                if parts.is_empty() {
                    return Some(node);
                }
                if let Some(corner) = corner.filter(|_| node.kind() == SyntaxKind::MIN_TYP_MAX) {
                    pending.extend(corner.select(&parts).cloned());
                    continue;
                }
                pending.extend(parts.into_iter().rev());
            }
            None
        })
    }

    /// Every expression of `kind` reached by the assignment context (§10.8).
    fn reached(operand: &SyntaxNode, kind: SyntaxKind) -> impl Iterator<Item = SyntaxNode> {
        Self::context_leaves(operand, None).filter(move |node| node.kind() == kind)
    }

    /// An unbased unsized literal fills the target (§5.7.1). The same
    /// holds for a conditional when neither result arm supplies a width.
    pub(super) fn unbased_result(&self, operand: &SyntaxNode) -> bool {
        let mut results = Self::context_leaves(operand, Some(self.scope.delay_corner())).peekable();
        results.peek().is_some() && results.all(|node| Self::is_unbased_in_context(&node))
    }

    /// Whether the type of an assignment or cast reaches a tagged union
    /// expression in its operand (IEEE 1800-2017 §10.8, §11.9).
    pub(crate) fn reaches_tagged(operand: &SyntaxNode) -> bool {
        Self::reached(operand, SyntaxKind::TAGGED_EXPR)
            .next()
            .is_some()
    }

    /// A select after the closing brace selects from a vector or string,
    /// so the braces themselves have no assignment context.
    pub(super) fn array_braces(node: &SyntaxNode) -> bool {
        matches!(node.kind(), SyntaxKind::CONCAT | SyntaxKind::REPLICATION)
            && node.child_node(SyntaxKind::SELECT).is_none()
            && node.language().is_systemverilog()
    }

    /// Empty concatenations whose meaning depends on the assignment target
    /// (§10.8, §10.10). A predicate or a nested operand has its own context.
    pub(crate) fn empty_braces_of(operand: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
        Self::reached(operand, SyntaxKind::CONCAT)
            .filter(|node| Self::array_braces(node) && operands_of(node).is_empty())
    }

    /// Whether an array parameter must supply its type before its source
    /// can be evaluated, including for an override in the parent scope.
    pub(crate) fn has_array_concatenation(operand: &SyntaxNode) -> bool {
        Self::context_leaves(operand, None).any(|node| Self::array_braces(&node))
    }

    /// Whether an assignment-like context `expr` is the right-hand side of
    /// reaches an assignment pattern (IEEE 1800-2017 §10.8): at its top,
    /// in its parentheses, in a branch of a conditional or in a corner of a
    /// `min:typ:max`. Such an expression is read in the type of its target,
    /// which the pattern takes.
    pub(crate) fn reaches_assignment_pattern(expr: &SyntaxNode) -> bool {
        Self::reached(expr, SyntaxKind::ASSIGN_PATTERN)
            .next()
            .is_some()
    }

    /// Gives the assignment patterns of `operand` the type of the
    /// assignment-like context it stands in (IEEE 1800-2017 §10.8, §10.9):
    /// the right-hand side of such a context gives its type to the
    /// expression in its parentheses, to both branches of a conditional and
    /// to each corner of a `min:typ:max`, so a pattern that stands there is
    /// one side of the context as a pattern at its top is. Each is read in
    /// that type where the expression is evaluated, under the conversion
    /// rules of `origin`, until the query being answered ends
    /// ([`Self::query`]). A type that already failed is kept as the failed
    /// one: the pattern it reaches fails with it, and reports nothing of its
    /// own.
    pub(super) fn give_pattern_type(
        &mut self,
        operand: &SyntaxNode,
        ty: &DataType,
        origin: PatternOrigin,
    ) {
        for node in Self::reached(operand, SyntaxKind::ASSIGN_PATTERN) {
            let given = self.pattern_type(&node);
            if given.as_ref().map(|(given, _)| given) != Some(ty) {
                self.pattern_targets
                    .borrow_mut()
                    .push((node, ty.clone(), origin));
            }
        }
    }

    /// The type an assignment-like context gave the assignment pattern
    /// `node` through a conditional or a `min:typ:max`, the last one where
    /// it was given more than one, with the conversion rules it is read
    /// under.
    pub(super) fn pattern_type(&self, node: &SyntaxNode) -> Option<(DataType, PatternOrigin)> {
        self.pattern_targets
            .borrow()
            .iter()
            .rev()
            .find(|(known, _, _)| known == node)
            .map(|(_, ty, origin)| (ty.clone(), *origin))
    }

    /// An assignment pattern met where an expression is read on its own
    /// (IEEE 1800-2017 §10.9). One an assignment-like context reaches
    /// through a conditional or a `min:typ:max` is read in the type that
    /// context gave it (§10.8). Any other has no type: a pattern has no
    /// self-determined one, and stands only as a side of an assignment-like
    /// context or after a type, so the design breaks the rule, which is an
    /// error and no gap of this crate.
    pub(super) fn pattern_in_expression(
        &mut self,
        pattern: &ast::AssignPattern,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let Some((target, origin)) = self.pattern_type(pattern.syntax()) else {
            return self.error(pattern.syntax().text_range(), UNTYPED_PATTERN);
        };
        let evaluated = self.evaluate_pattern(pattern, Some(&target), want, origin);
        self.leaf(evaluated.ty, evaluated.value, ctx)
    }

    /// Gives the tagged union expressions of `operand` the type of the
    /// assignment-like context or the cast it stands in (IEEE 1800-2017
    /// §10.8, §11.9). A tagged union reaches each of them, one beside an
    /// expression with a type of its own too. Another type makes no value of
    /// any: only those `operand` gives no type take it, and are reported
    /// against it, where a branch of a conditional may still have the union
    /// of the other.
    pub(super) fn give_context_type(&mut self, operand: &SyntaxNode, ty: &DataType) {
        // A failed target already has a diagnostic. Each expression it
        // reaches must fail with it, even beside a branch of known type.
        if *ty == DataType::Error {
            self.tagged_targets.borrow_mut().extend(
                Self::reached(operand, SyntaxKind::TAGGED_EXPR).map(|node| (node, DataType::Error)),
            );
            return;
        }
        let nodes = match ty {
            DataType::Struct(record) if record.tagged => {
                Self::reached(operand, SyntaxKind::TAGGED_EXPR).collect()
            }
            _ => self.untyped_tagged(&SyntaxElement::Node(operand.clone())),
        };
        self.give_tagged_type(&nodes, ty);
    }

    /// Records the type the context of each tagged union expression of
    /// `nodes` gives it, until the query being answered ends
    /// ([`Self::query`]). A type that already failed gives none.
    pub(super) fn give_tagged_type(&mut self, nodes: &[SyntaxNode], ty: &DataType) {
        if *ty == DataType::Error {
            return;
        }
        for node in nodes {
            if self.tagged_type(node).as_ref() != Some(ty) {
                self.tagged_targets
                    .borrow_mut()
                    .push((node.clone(), ty.clone()));
            }
        }
    }

    /// Answers one query, and forgets the types it gave to tagged union
    /// expressions and to assignment patterns: the type and the value passes
    /// within it share them, and another query of the same syntax may stand
    /// in another context or in none (IEEE 1800-2017 §11.9, §10.9). A query
    /// within another reads what the outer one gave.
    pub(super) fn query<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        let given = self.tagged_targets.borrow().len();
        let patterns = self.pattern_targets.borrow().len();
        let result = read(self);
        self.tagged_targets.borrow_mut().truncate(given);
        self.pattern_targets.borrow_mut().truncate(patterns);
        result
    }

    /// The type the context of a tagged union expression gave it, the last
    /// one where it was given more than one.
    fn tagged_type(&self, node: &SyntaxNode) -> Option<DataType> {
        self.tagged_targets
            .borrow()
            .iter()
            .rev()
            .find(|(known, _)| known == node)
            .map(|(_, ty)| ty.clone())
    }

    /// Whether the context of each of `nodes` gave it a type.
    pub(super) fn holds_tagged_types(&self, nodes: &[SyntaxNode]) -> bool {
        nodes.iter().all(|node| self.tagged_type(node).is_some())
    }

    /// Gives the tagged union expressions of one operand of a pair the type
    /// of the other (IEEE 1800-2017 §11.9). An operand that has a type of its
    /// own is typed; when neither has, neither is given one, and each is
    /// reported where it is read. `false` when the operand that has a type
    /// failed: it has reported why, and the pair is read no further, so the
    /// expressions it left without a type report nothing of their own.
    /// `first` alone is read with the pattern variables `names` in scope, as
    /// the first branch of a conditional is (§12.6.3).
    #[must_use]
    pub(super) fn type_tagged_pair(
        &mut self,
        (first, names): (&SyntaxElement, &LocalNames),
        second: &SyntaxElement,
    ) -> bool {
        let (untyped_first, untyped_second) =
            (self.untyped_tagged(first), self.untyped_tagged(second));
        let (needs, first_has_type) = match (untyped_first.is_empty(), untyped_second.is_empty()) {
            (false, true) => (untyped_first, false),
            (true, false) => (untyped_second, true),
            _ => return true,
        };
        // A branch of a conditional may already hold the type of what is
        // around it.
        if self.holds_tagged_types(&needs) {
            return true;
        }
        let ty = if first_has_type {
            self.with_local_names(names, |inner| inner.element_type(first))
        } else {
            self.element_type(second)
        };
        self.give_tagged_type(&needs, &ty);
        ty != DataType::Error
    }

    /// A tagged union expression needs the type its context gives it
    /// (IEEE 1800-2017 §11.9).
    pub(super) fn tagged_in_expression(
        &mut self,
        tagged: &ast::TaggedExpr,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let Some(target) = self.tagged_type(tagged.syntax()) else {
            return self.error(tagged.syntax().text_range(), UNTYPED_TAGGED);
        };
        let evaluated = self.tagged_value(tagged, Some(&target), want, PatternOrigin::Expression);
        self.leaf(evaluated.ty, evaluated.value, ctx)
    }

    /// A tagged union expression, `tagged Member value`, in the tagged union
    /// its context gives it (IEEE 1800-2017 §7.3.2, §11.9). Keep the active
    /// member as a typed value unless the union has a packed representation.
    pub(super) fn tagged_value(
        &mut self,
        tagged: &ast::TaggedExpr,
        target: Option<&DataType>,
        want: bool,
        origin: PatternOrigin,
    ) -> Evaluated {
        let node = tagged.syntax();
        let Some(target) = target.filter(|target| **target != DataType::Error) else {
            return Self::poison();
        };
        let record = match target {
            DataType::Struct(record) if record.tagged => record,
            _ => {
                return self.error(
                    node.text_range(),
                    format!(
                    "`tagged` makes a value of a tagged union, and the target has type `{target}`"
                ),
                )
            }
        };
        let Some(name) = tagged.member() else {
            return self.error(node.text_range(), "`tagged` names no member");
        };
        let text = name.syntax().text();
        let Some(index) = member_key(name.syntax()).and_then(|name| record.member_index(name))
        else {
            return self.error(
                name.syntax().text_range(),
                format!("`{target}` has no member `{text}`"),
            );
        };
        let member = record.members[index].ty.clone();
        let held = match (tagged.value(), member == DataType::Void) {
            (None, true) => None,
            (Some(_), true) => {
                return self.error(
                    node.text_range(),
                    format!("`{text}` is a `void` member, which takes no value"),
                )
            }
            (None, false) => {
                return self.error(
                    node.text_range(),
                    format!("the member `{text}` needs a value of type `{member}`"),
                )
            }
            (Some(value), false) => {
                let previous = std::mem::replace(&mut self.pattern_origin, origin);
                let held = self.value_for(&value, &member, want, false);
                self.pattern_origin = previous;
                if held.ty == DataType::Error {
                    return held;
                }
                if want && held.value.is_none() {
                    return Evaluated::new(target.clone(), None);
                }
                held.value
            }
        };
        if want && !record.packed {
            let value = Value::Tagged(index, held.map(Box::new));
            if let Err(message) = AggregateSize::of(target, &value).check() {
                return self.error(node.text_range(), message);
            }
            return Evaluated::new(target.clone(), Some(value));
        }
        let value = want.then(|| {
            // In a packed union the tag is above the payload. Fill the
            // undefined bits between them with zero.
            let mut bits = Vec4::filled(record.width(), Bit::Zero);
            if let Some(Value::Int(held, _)) = &held {
                for bit in 0..held.width().min(bits.width()) {
                    bits.set_bit(bit, held.bit(bit));
                }
            }
            let tag = Tag::of(record, index);
            let tag_bits = tag.bits();
            for bit in 0..tag_bits.width() {
                bits.set_bit(tag.lsb() + bit, tag_bits.bit(bit));
            }
            Value::Int(bits, record.sign)
        });
        Evaluated::new(target.clone(), value)
    }

    /// Only a pattern initialized directly by a parameter declaration inherits
    /// that declaration's element conversions and width allowance.
    pub(super) fn evaluate_pattern(
        &mut self,
        pattern: &ast::AssignPattern,
        target: Option<&DataType>,
        want: bool,
        origin: PatternOrigin,
    ) -> Evaluated {
        let previous = std::mem::replace(&mut self.pattern_origin, origin);
        let value = self.assign_pattern(pattern, target, want);
        self.pattern_origin = previous;
        value
    }

    /// An assignment pattern `'{ ... }`, typed by the target an
    /// assignment-like context gives it: an initializer, or the element or
    /// member an entry of a pattern gives a value to (IEEE 1800-2017 §10.9).
    /// A positional
    /// pattern gives a fixed-size unpacked array or an unpacked struct one
    /// value per element or member, in order, a replication `N { ... }`
    /// giving the values of its list `N` times over, and a keyed pattern a
    /// fixed-size unpacked array the value of each `index: value` entry at
    /// the element the index names, of the last matching `type: value`
    /// entry at every other element and the value of a `default` entry
    /// everywhere else, or an unpacked struct the value of each `member:
    /// value` entry at the member it names, of the last matching type key
    /// at each member without a name key, and of a `default`
    /// entry at every other member; each value is converted to the type the
    /// declaration gives it. A type key and a `default` that match no
    /// element or member as a whole reach into it part by part, at every
    /// depth. A packed struct, a packed array, a vector and an integer atom
    /// type take the same patterns, one value per member, per element of the
    /// first packed dimension or per bit of the atom (§6.3.2, §7.4), and the
    /// parts are assembled into one packed value. An associative array
    /// takes a keyed pattern, which gives each `key: value` entry's key an
    /// entry (§7.8), and the empty pattern. A pattern for a value that is
    /// neither an array nor a structure, a `real`, a `string`, an enum, a
    /// scalar or a union, packed, unpacked or tagged, is an error (§10.9),
    /// and so is a pattern with no target: it has no type of its own. A
    /// pattern for a value of a type another scope names is reported as
    /// unsupported where it is written.
    fn assign_pattern(
        &mut self,
        pattern: &ast::AssignPattern,
        target: Option<&DataType>,
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        // A pattern has no self-determined type (IEEE 1800-2017 §10.9):
        // with no target it stands where no assignment-like context gives
        // it one. A target that failed has reported why.
        let Some(target) = target else {
            return self.error(node.text_range(), UNTYPED_PATTERN);
        };
        if *target == DataType::Error {
            return Self::poison();
        }
        let items: Vec<_> = pattern.items().collect();
        // The grammar requires all entries to use the same form.
        let keyed = items
            .first()
            .is_some_and(|item| !matches!(key_of(item), Key::Positional));
        if let PatternOrigin::UnreadWidth { at_least } = self.pattern_origin {
            // The entries stand for bits, whose width is known.
            self.pattern_origin = PatternOrigin::Expression;
            return if keyed {
                self.keyed_bits(pattern, target, &items, at_least)
            } else {
                let bits = std::iter::repeat(target);
                self.positional_pattern(pattern, target, None, bits, &items, false)
            };
        }
        match target {
            DataType::Array(array) => match array.dims.first() {
                Some(ArrayDimension::Fixed(range)) => {
                    let Some(count) = range.checked_len() else {
                        return self.error(node.text_range(), "the array has too many elements");
                    };
                    let element = array.element_type();
                    if keyed {
                        self.keyed_pattern(pattern, target, *range, &element, &items, want)
                    } else {
                        self.positional_pattern(
                            pattern,
                            target,
                            Some(count),
                            std::iter::repeat(&element),
                            &items,
                            want,
                        )
                    }
                }
                // A dynamic array or a queue takes as many elements as a
                // positional pattern has values (IEEE 1800-2017 §10.9,
                // §7.5.1, §7.10.1). Explicit indices instead determine the
                // size of a keyed pattern.
                Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {
                    let element = array.element_type();
                    if keyed {
                        self.indexed_dynamic_pattern(pattern, target, &element, &items, want)
                    } else {
                        self.positional_pattern(
                            pattern,
                            target,
                            None,
                            std::iter::repeat(&element),
                            &items,
                            want,
                        )
                    }
                }
                // An associative array takes a keyed pattern alone: an entry
                // `key: value` gives its key an entry (IEEE 1800-2017
                // §10.9, §7.8), and an empty pattern gives none.
                Some(ArrayDimension::Any | ArrayDimension::Associative(_)) => {
                    let element = array.element_type();
                    if keyed {
                        self.assoc_pattern(pattern, target, array, &element, &items, want)
                    } else if items.is_empty() {
                        Evaluated::new(target.clone(), want.then(|| Value::Assoc(Vec::new(), None)))
                    } else {
                        self.error(
                            node.text_range(),
                            "an assignment pattern for an associative array gives each entry its \
                             key, as `key: value`",
                        )
                    }
                }
                None => self.unsupported(
                    node.text_range(),
                    "an assignment pattern for an array of no dimension",
                ),
            },
            // A union is neither: §10.9.1 and §10.9.2 give a pattern to an
            // array and to a structure, and a tagged union takes a `tagged`
            // expression (§11.9). Verilator 5.054 reports the same.
            union @ DataType::Struct(record) if record.union => {
                self.no_pattern_parts(node.text_range(), union)
            }
            DataType::Struct(record) if keyed => {
                self.member_pattern(pattern, target, record, &items, want)
            }
            DataType::Struct(record) => self.positional_pattern(
                pattern,
                target,
                Some(record.members.len() as u128),
                record.members.iter().map(|member| &member.ty),
                &items,
                want,
            ),
            integral @ (DataType::Vector(_) | DataType::PackedArray(_)) => {
                match packed_dimension(integral) {
                    Some((range, element)) if keyed => {
                        self.keyed_pattern(pattern, target, range, &element, &items, want)
                    }
                    Some((range, element)) => {
                        let Some(count) = range.checked_len() else {
                            return self.error(node.text_range(), "the type has too many elements");
                        };
                        self.positional_pattern(
                            pattern,
                            target,
                            Some(count),
                            std::iter::repeat(&element),
                            &items,
                            want,
                        )
                    }
                    None => self.no_pattern_parts(node.text_range(), integral),
                }
            }
            other @ (DataType::Real(_)
            | DataType::String
            | DataType::Chandle
            | DataType::Event
            | DataType::Enum(_)) => self.no_pattern_parts(node.text_range(), other),
            other => self.unsupported(
                node.text_range(),
                format!("an assignment pattern for a value of type `{other}`"),
            ),
        }
    }

    /// The error of an assignment pattern for a value of type `ty`, which
    /// is neither an array nor a structure (IEEE 1800-2017 §10.9).
    pub(super) fn no_pattern_parts(&mut self, range: TextRange, ty: &DataType) -> Evaluated {
        self.error(
            range,
            format!(
                "an assignment pattern constructs an array or a structure, and `{ty}` is neither"
            ),
        )
    }

    /// A keyed assignment pattern for a fixed-size unpacked array, a
    /// packed array, a vector or an integer atom type (IEEE 1800-2017
    /// §10.9): an `index: value` entry gives its value to the
    /// element the index names in the declared range, the last `type:
    /// value` entry whose type matches the element type gives its value to
    /// every element no index names, and a `default: value` entry to every
    /// element no other entry names. Each value is read in the element
    /// type, as a positional pattern reads it, and the parts of a packed
    /// type are assembled into one value. A key shall be a constant,
    /// known index inside the range, a name that names a type here, or
    /// such a name followed by dimensions; an index shall be named once
    /// and a `default` written once. An entry
    /// that breaks a rule is an error at the entry, and elements that no
    /// entry and no `default` give a value are an error at the pattern.
    /// The entries are read by the scan a struct's pattern shares, each key
    /// resolved to the element it names or to its type.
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
        let mut keyed = match self.keyed_entries(pattern, target, items, count, want, |this, key, named| {
            // A name that names a type here is a type key; every other key
            // is an index.
            match this.named_type_key(key) {
                Ok(Some(ty)) => return Ok(ResolvedKey::Type(ty)),
                Ok(None) => {}
                Err(reported) => return Err(reported),
            }
            let number = match this.pattern_key(key) {
                Index::Known { number } => number,
                Index::Unknown => {
                    return Err(this.error(
                        key.text_range(),
                        format!(
                            "the index `{}` of an entry of an assignment pattern has an `x` or a `z`",
                            key.text()
                        ),
                    ));
                }
                Index::Broken if this.checking_parameter_reads => {
                    return Ok(ResolvedKey::UnknownIndex(element));
                }
                Index::Broken => return Err(Self::poison()),
            };
            let Some(position) = range.position(number) else {
                return Err(this.error(
                    key.text_range(),
                    format!(
                        "the index `{number}` is outside `{range}`, the declared range of `{target}`"
                    ),
                ));
            };
            if named[position] {
                return Err(this.error(
                    key.text_range(),
                    format!(
                        "two entries of the assignment pattern give a value to element `{number}` of `{target}`"
                    ),
                ));
            }
            Ok(ResolvedKey::Slot(position, element))
        }) {
            Ok(keyed) => keyed,
            Err(reported) => return reported,
        };
        if let Err(reported) = self.type_keyed_slots(node, &mut keyed, want, |_| element) {
            return reported;
        }
        // A default that does not take the element as a whole, and a type
        // key that matches no whole element, reach into it part by part.
        let at = &element;
        let (missing, reached) = match self.fill_from_keys(
            node,
            &mut keyed,
            move |slot| {
                (
                    at,
                    format!(
                        "[{}]",
                        range.index_at(slot).expect("a position of the range")
                    ),
                )
            },
            accepts_array_default,
            |plain| missing_message(plain, range, target),
            want,
        ) {
            Ok((missing, reached)) => (missing, reached),
            Err(reported) => return reported,
        };
        let mut values = keyed.values;
        if let Some(item) = keyed.default {
            // A default that reached into the elements was typed as it was
            // applied; nothing else is read for it when no element is left.
            let value = if reached && missing.is_empty() {
                None
            } else {
                match keyed
                    .cache
                    .read(self, item, element, want && !missing.is_empty())
                {
                    Ok(value) => value,
                    Err(reported) => return reported,
                }
            };
            if let Some(value) = value {
                if let Err(message) = keyed.budget.charge_slot(element, value, missing.len()) {
                    return self.error(node.text_range(), message);
                }
                for position in missing {
                    values[position] = Some(value.clone());
                }
            }
        } else if !missing.is_empty() {
            return self.error(node.text_range(), missing_message(&missing, range, target));
        }
        let values = want.then(|| {
            values
                .into_iter()
                .map(|element| element.expect("every element has a value"))
                .collect()
        });
        Evaluated::new(target.clone(), assembled(target, values))
    }

    /// Types a keyed assignment pattern for a vector of elements of type
    /// `bit` whose width is not read ([`PatternOrigin::UnreadWidth`]): the
    /// rules of [`Self::keyed_pattern`] that hold at every width. Whether an
    /// index is past the last bit and whether every bit has a value is left
    /// to where the statement runs. There are `at_least` that many bits.
    fn keyed_bits(
        &mut self,
        pattern: &ast::AssignPattern,
        bit: &DataType,
        items: &[ast::PatternItem],
        at_least: u32,
    ) -> Evaluated {
        let mut named = Vec::new();
        let keyed = self.keyed_entries(pattern, bit, items, 0, false, |this, key, _| {
            if let Some(ty) = this.named_type_key(key)? {
                return Ok(ResolvedKey::Type(ty));
            }
            let text = key.text();
            let problem = match this.pattern_key(key) {
                Index::Known { number } if number < 0 => {
                    format!("the index `{number}` names no bit of a concatenation")
                }
                Index::Known { number } if named.contains(&number) => format!(
                    "two entries of the assignment pattern give a value to element `{number}`"
                ),
                Index::Known { number } => {
                    named.push(number);
                    return Ok(ResolvedKey::UnknownIndex(bit));
                }
                Index::Unknown => format!(
                    "the index `{text}` of an entry of an assignment pattern has an `x` or a `z`"
                ),
                Index::Broken => return Err(Self::poison()),
            };
            Err(this.error(key.text_range(), problem))
        });
        let mut keyed = match keyed {
            Ok(keyed) => keyed,
            Err(reported) => return reported,
        };
        // Of the type keys the last that matches gives the bits no index
        // names its value, and is not read where there is no such bit, as in
        // `type_keyed_slots`. Each index names a bit, so the vector reaches
        // to the greatest; whether it goes on is known where it runs.
        let reach = named.iter().max().map_or(0, |last| last + 1);
        let unnamed = reach.max(i128::from(at_least)) > named.len() as i128;
        let mut typed = keyed.typed.iter().rev();
        let typed = typed.find(|(ty, _)| unnamed && bit.matches_type(ty));
        for item in typed
            .map(|(_, item)| *item)
            .into_iter()
            .chain(keyed.default)
        {
            if let Err(reported) = keyed.cache.read(self, item, bit, false) {
                return reported;
            }
        }
        Evaluated::new(bit.clone(), None)
    }

    /// For a dynamic array or queue the largest explicit index determines the
    /// size (§10.9.1). Keep entries sparse until coverage and the width of the
    /// result are known. Even an index beyond a queue's bound participates in
    /// sizing and checking the pattern before truncation (§7.10.3).
    fn indexed_dynamic_pattern(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        element: &DataType,
        items: &[ast::PatternItem],
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        let capacity = array_capacity(target) as u128;
        let mut entries = BTreeMap::new();
        let mut default = None;
        let mut budget = AggregateSize::default();
        let mut retained_entries = 0;
        for item in items {
            if item.is_default() {
                if default.replace(item).is_some() {
                    return self.error(
                        item.syntax().text_range(),
                        "the assignment pattern has a `default` entry already",
                    );
                }
                continue;
            }
            let key = match self.variable_array_pattern_index(item) {
                Ok(key) => key,
                Err(reported) => return reported,
            };
            let index = match self.pattern_key(&key) {
                Index::Known { number } if number >= 0 => number as u128,
                Index::Known { .. } => {
                    return self.error(
                        key.text_range(),
                        "the array pattern index must be nonnegative",
                    );
                }
                Index::Unknown => {
                    return self.error(
                        key.text_range(),
                        "the array pattern index has an `x` or a `z`",
                    );
                }
                Index::Broken if self.checking_parameter_reads => {
                    self.pattern_value(item, element, false);
                    continue;
                }
                Index::Broken => return Self::poison(),
            };
            let Entry::Vacant(slot) = entries.entry(index) else {
                return self.error(
                    key.text_range(),
                    format!("two entries give a value to element `{index}` of `{target}`"),
                );
            };
            let evaluated = self.pattern_value(item, element, want);
            if evaluated.ty == DataType::Error {
                return evaluated;
            }
            if index < capacity {
                retained_entries += 1;
                if let Some(value) = &evaluated.value {
                    if let Err(message) = budget.charge_slot(element, value, 1) {
                        return self.error(node.text_range(), message);
                    }
                }
                slot.insert(evaluated.value);
            } else {
                slot.insert(None);
            }
        }
        let size = entries.last_key_value().map_or(0, |(index, _)| index + 1);
        let retained = size.min(capacity);
        if retained > u128::from(MAX_WIDTH) {
            return self.error(node.text_range(), "the array has too many elements");
        }
        let holes = size - entries.len() as u128;
        let fallback = if let Some(item) = default {
            let value = match self.array_pattern_default(
                node,
                item,
                element,
                &mut AggregateSize::default(),
                want && holes != 0,
            ) {
                Ok(value) => value,
                Err(reported) => return reported,
            };
            let copies = retained - retained_entries;
            if let Some(value) = &value {
                if let Err(message) = budget.charge_slot(element, value, copies as usize) {
                    return self.error(node.text_range(), message);
                }
            }
            value
        } else if holes != 0 {
            return self.error(node.text_range(), format!("the assignment pattern for `{target}` has no `default` for its missing indices"));
        } else {
            None
        };
        let value = if want {
            let mut explicit = entries.into_iter().peekable();
            (0..retained)
                .map(|index| match explicit.next_if(|(key, _)| *key == index) {
                    Some((_, value)) => value,
                    None => fallback.clone(),
                })
                .collect::<Option<Vec<_>>>()
                .map(Value::Array)
        } else {
            None
        };
        Evaluated::new(target.clone(), value)
    }

    /// A non-default key of a variable-size array pattern must be an index
    /// expression. A bare or dimensioned typedef is a type key just as a
    /// built-in data type is (§10.9.1).
    fn variable_array_pattern_index(
        &mut self,
        item: &ast::PatternItem,
    ) -> Result<SyntaxNode, Evaluated> {
        let index = item.key().and_then(|key| {
            if ast::is_expr(&key) {
                Some(key)
            } else {
                // The parser also uses a DATA_TYPE wrapper for a bare pkg::I.
                key.child_node(SyntaxKind::PATH_EXPR)
                    .filter(|path| path.text_range() == key.text_range())
            }
        });
        let index = index.filter(|key| {
            let Unwrapped::Node(inner) = Self::unwrap(key) else {
                return true;
            };
            let Some(path) = ast::PathExpr::cast(inner) else {
                return true;
            };
            let names: Vec<_> = path.segments().collect();
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            !matches!(self.scope.lookup_type(&names), Some(Binding::Type(_)))
        });
        index.ok_or_else(|| {
            self.error(
                type_key_range(item),
                "a variable-size array pattern requires an index or `default` key",
            )
        })
    }

    /// Convert a default to one element, recursively if needed (§10.9.1).
    fn array_pattern_default(
        &mut self,
        node: &SyntaxNode,
        item: &ast::PatternItem,
        element: &DataType,
        budget: &mut AggregateSize,
        want: bool,
    ) -> Result<Option<Value>, Evaluated> {
        let default = self.pattern_fallback(item, element.has_pattern_subparts())?;
        let mut keys = Keys {
            typed: &[],
            default,
            budget,
            cache: &mut EntryCache::new(element),
            count_parts: true,
            defaulted: false,
        };
        match self.filled_from_keys(node, element, &mut keys, accepts_array_default, want)? {
            Filled::Given(value) => Ok(value),
            Filled::Missing => Err(self.error(
                item.syntax().text_range(),
                format!("the default gives no value to an element of type `{element}`"),
            )),
        }
    }

    /// A keyed assignment pattern for an associative array (IEEE 1800-2017
    /// §10.9, §7.8): an entry `key: value` gives its key an entry, in the
    /// order the entries are written, the key a constant, read as an index
    /// of the array is, in the index type of a declared one and integral
    /// for the wildcard `*`, and the value in the element type, as a write
    /// by key gives one. A key that is not known, and one an entry before
    /// it gave its value, are errors at the key, as in a pattern for a
    /// fixed-size array, and a value that cannot take the element type is
    /// an error at the value. A `default: value` entry gives no key an
    /// entry: its value, read in the element type, is what a read of a
    /// key without an entry takes from then on, in place of the default
    /// value of the element type, and a second one is an error where it
    /// is written. A data type as a key is an error at the key. Each
    /// entry is charged to the width of the constant as a write by key
    /// charges it, and the value of a `default` as an element without a
    /// key.
    fn assoc_pattern(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        array: &ArrayType,
        element: &DataType,
        items: &[ast::PatternItem],
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        let mut entries = Vec::new();
        let mut default = None;
        let mut budget = AggregateSize::default();
        for item in items {
            if item.is_default() {
                if default.is_some() {
                    return self.error(
                        item.syntax().text_range(),
                        "the assignment pattern has a `default` entry already",
                    );
                }
                match self.array_pattern_default(node, item, element, &mut budget, want) {
                    Ok(value) => default = Some(value),
                    Err(reported) => return reported,
                }
                continue;
            }
            let key = match self.variable_array_pattern_index(item) {
                Ok(key) => key,
                Err(reported) => return reported,
            };
            let stored = match self.assoc_key(&key, array, true, true) {
                Ok(key) => key,
                Err(_) if self.checking_parameter_reads => {
                    self.pattern_value(item, element, false);
                    continue;
                }
                Err(reported) => return reported,
            };
            let Some(stored) = stored else {
                return self.error(
                    key.text_range(),
                    format!(
                        "the key `{}` of an entry of an assignment pattern has an `x` or a `z`",
                        key.text()
                    ),
                );
            };
            if entries
                .iter()
                .any(|(seen, _)| Value::key_names(&stored, seen))
            {
                return self.error(
                    key.text_range(),
                    format!(
                        "two entries of the assignment pattern give a value to the key `{}` of `{target}`",
                        key.text()
                    ),
                );
            }
            let evaluated = self.pattern_value(item, element, want);
            if evaluated.ty == DataType::Error {
                return evaluated;
            }
            if let Some(value) = &evaluated.value {
                budget.add_entry(&stored, value, element);
                if let Err(message) = budget.check() {
                    return self.error(node.text_range(), message);
                }
            }
            entries.push((stored, evaluated.value));
        }
        let value = want.then(|| {
            Value::Assoc(
                entries
                    .into_iter()
                    .filter_map(|(key, value)| value.map(|value| (key, value)))
                    .collect(),
                default.flatten().map(Box::new),
            )
        });
        Evaluated::new(target.clone(), value)
    }

    /// A keyed assignment pattern for a struct, packed or not (§10.9.2). Use
    /// the explicit member name first, then the last matching type key,
    /// a type's name, with dimensions or without, then the default. Each
    /// winning expression is read in the destination type and shared among
    /// the members it initializes.
    fn member_pattern(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        record: &StructType,
        items: &[ast::PatternItem],
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        let mut keyed = match self.keyed_entries(pattern, target, items, record.members.len(), want, |this, key, named| {
            if let Some(index) = member_key(key).and_then(|name| record.member_index(name)) {
                if named[index] {
                    return Err(this.error(
                        key.text_range(),
                        format!(
                            "two entries of the assignment pattern give a value to member `{}` of `{target}`",
                            record.members[index].name
                        ),
                    ));
                }
                return Ok(ResolvedKey::Slot(index, &record.members[index].ty));
            }
            match this.named_type_key(key) {
                Ok(Some(ty)) => Ok(ResolvedKey::Type(ty)),
                Ok(None) => Err(this.error(
                    key.text_range(),
                    format!("`{}` does not name a member of `{target}`", key.text()),
                )),
                Err(reported) => Err(reported),
            }
        }) {
            Ok(keyed) => keyed,
            Err(reported) => return reported,
        };
        let member_type = |index: usize| &record.members[index].ty;
        if let Err(reported) = self.type_keyed_slots(node, &mut keyed, want, member_type) {
            return reported;
        }
        // A `default` gives a member of aggregate type a value as a whole
        // only when it is of that member's type; otherwise it, and a type
        // key that matches no member as a whole, reach into the member.
        let missing = match self.fill_from_keys(
            node,
            &mut keyed,
            |slot| (&record.members[slot].ty, record.members[slot].name.clone()),
            DataType::matches_type,
            |plain| missing_members(plain, record, target),
            want,
        ) {
            Ok((missing, _)) => missing,
            Err(reported) => return reported,
        };
        let mut members = keyed.values;
        if let Some(item) = keyed.default {
            // Members of one type read the default once, and each of them
            // takes its value. Charge all copies before making any of them.
            let mut groups: Vec<(&DataType, Vec<usize>)> = Vec::new();
            for index in &missing {
                let ty = &record.members[*index].ty;
                // Members whose queue bounds differ keep their own.
                match groups.iter_mut().find(|(seen, _)| {
                    seen.matches_type(ty) && seen.queue_bounds().eq(ty.queue_bounds())
                }) {
                    Some((_, indices)) => indices.push(*index),
                    None => groups.push((ty, vec![*index])),
                }
            }
            let mut given = Vec::new();
            for (ty, indices) in &groups {
                match keyed.cache.read(self, item, ty, want) {
                    Ok(Some(value)) => {
                        if let Err(message) = keyed.budget.charge_slot(ty, value, indices.len()) {
                            return self.error(node.text_range(), message);
                        }
                        given.push((indices, value.clone()));
                    }
                    Ok(None) => {}
                    Err(reported) => return reported,
                }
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
            members
                .into_iter()
                .map(|member| member.expect("every member has a value"))
                .collect()
        });
        Evaluated::new(target.clone(), assembled(target, values))
    }

    /// Reads the entries of a keyed assignment pattern, `'{ ... }` at
    /// `pattern`, for a value of `target` with `count` slots, in the order
    /// they are written (IEEE 1800-2017 §10.9). `resolve` identifies the
    /// slot and destination type for an index or member name, or the type
    /// for a typedef key. Explicit slot values are checked and charged as
    /// they are read. The default and type-key values are deferred until
    /// their destinations are known.
    fn keyed_entries<'i, 't>(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        items: &'i [ast::PatternItem],
        count: usize,
        want: bool,
        mut resolve: impl FnMut(&mut Self, &SyntaxNode, &[bool]) -> Result<ResolvedKey<'t>, Evaluated>,
    ) -> Result<Keyed<'i>, Evaluated> {
        let node = pattern.syntax();
        let budget = AggregateSize::new(self.pattern_origin.declared_bits(target));
        if let Err(message) = budget.check() {
            return Err(self.error(node.text_range(), message));
        }
        let mut keyed = Keyed {
            named: vec![false; count],
            // Only a value asks for the slots to be held.
            values: if want { vec![None; count] } else { Vec::new() },
            default: None,
            typed: Vec::new(),
            cache: EntryCache::new(target),
            target: target.clone(),
            budget,
        };
        for item in items {
            match key_of(item) {
                Key::Default => {
                    if keyed.default.replace(item).is_some() {
                        return Err(self.error(
                            item.syntax().text_range(),
                            "the assignment pattern has a `default` entry already",
                        ));
                    }
                }
                Key::Expression(key) => {
                    let (slot, ty) = match resolve(self, &key, &keyed.named)? {
                        ResolvedKey::Slot(slot, ty) => (slot, ty),
                        ResolvedKey::UnknownIndex(element) => {
                            self.pattern_value(item, element, false);
                            continue;
                        }
                        ResolvedKey::Type(ty) => {
                            keyed.typed.push((ty, item));
                            continue;
                        }
                    };
                    let evaluated = self.pattern_value(item, ty, want);
                    if evaluated.ty == DataType::Error {
                        return Err(evaluated);
                    }
                    keyed.named[slot] = true;
                    if let Some(value) = evaluated.value {
                        keyed
                            .budget
                            .charge_slot(ty, &value, 1)
                            .map_err(|message| self.error(node.text_range(), message))?;
                        keyed.values[slot] = Some(value);
                    }
                }
                Key::Type => {
                    let ty = self.type_key(item.syntax(), type_key_range(item));
                    if ty == DataType::Error {
                        return Err(Self::poison());
                    }
                    keyed.typed.push((ty, item));
                }
                Key::Positional => unreachable!("the form of the pattern was read"),
            }
        }
        Ok(keyed)
    }

    /// A type key of an assignment pattern (§10.9.2), with or without
    /// packed dimensions. As in a cast, an identifier can also be a value.
    fn named_type_key(&mut self, key: &SyntaxNode) -> Result<Option<DataType>, Evaluated> {
        let Unwrapped::Node(inner) = Self::unwrap(key) else {
            return Ok(None);
        };
        let Some(path) = ast::PathExpr::cast(inner) else {
            return Ok(None);
        };
        let node = path.syntax();
        if node.child_nodes(SyntaxKind::PATH_NAME).count() != 1 {
            return Ok(None);
        }
        let ty = match self.type_binding(node) {
            Ok(Some(Binding::Type(ty))) => ty,
            Ok(_) => return Ok(None),
            Err(message) => return Err(self.error(node.text_range(), message)),
        };
        if path.selects().next().is_none() {
            return Ok(Some(ty));
        }
        let ty = self.referenced_named_type(ty, &path);
        if ty == DataType::Error {
            return Err(Self::poison());
        }
        Ok(Some(ty))
    }

    /// Gives the slots no entry names a value from the type keys of
    /// `keyed` (IEEE 1800-2017 §10.9.2): of the keys whose type matches a
    /// slot's type under §6.22.1, the last written wins, so the keys are
    /// read backwards and each winning entry is read in the destination
    /// type and shared by the slots it initializes. A key no slot takes
    /// is not read. `Err` is what was reported.
    fn type_keyed_slots<'t>(
        &mut self,
        node: &SyntaxNode,
        keyed: &mut Keyed<'_>,
        want: bool,
        slot_type: impl Fn(usize) -> &'t DataType,
    ) -> Result<(), Evaluated> {
        // Walk backwards so only the last matching type key supplies a
        // value. Evaluate each winning entry once and budget all copies.
        for (ty, item) in keyed.typed.iter().rev() {
            let of_type: Vec<usize> = (0..keyed.named.len())
                .filter(|&slot| !keyed.named[slot] && slot_type(slot).matches_type(ty))
                .collect();
            if of_type.is_empty() {
                continue;
            }
            for slot in of_type {
                keyed.named[slot] = true;
                let destination = slot_type(slot);
                let Some(value) = keyed.cache.read(self, item, destination, want)? else {
                    continue;
                };
                keyed
                    .budget
                    .charge_slot(destination, value, 1)
                    .map_err(|message| self.error(node.text_range(), message))?;
                keyed.values[slot] = Some(value.clone());
            }
        }
        Ok(())
    }

    /// Determine whether a default expression initializes an aggregate as a
    /// whole or must be matched against its parts (§10.9.1, §10.9.2).
    fn pattern_fallback<'i>(
        &mut self,
        item: &'i ast::PatternItem,
        has_subparts: bool,
    ) -> Result<Fallback<'i>, Evaluated> {
        let Some(value) = item.value() else {
            return Err(self.error(
                item.syntax().text_range(),
                "an element of an assignment pattern has no value",
            ));
        };
        if !has_subparts || entry_kind(&value) == Some(SyntaxKind::ASSIGN_PATTERN) {
            return Ok(Fallback::Whole(item));
        }
        let ty = self.pattern_expr(&value, None, false).ty;
        if ty == DataType::Error {
            return Err(Self::poison());
        }
        Ok(Fallback::Typed(item, ty))
    }

    /// Gives each slot no entry names, whose type has pattern subparts and
    /// which the `default` does not take as a whole, a value from the type
    /// keys and the `default` of the pattern, applied part by part (IEEE
    /// 1800-2017 §10.9.2). `of_slot` gives the type of a slot and its path
    /// in the value of the target. The slots returned are those left for
    /// the `default` to fill as a whole or, without one, to be reported: a
    /// slot of a type without subparts, and one the `default` takes as a
    /// whole. The flag says whether a slot was filled from the keys, so
    /// that the `default` was typed as it was applied. `Err` is what was
    /// reported.
    fn fill_from_keys<'t>(
        &mut self,
        node: &SyntaxNode,
        keyed: &mut Keyed<'_>,
        of_slot: impl Fn(usize) -> (&'t DataType, String),
        accepts_default: fn(&DataType, &DataType) -> bool,
        plain_missing: impl FnOnce(&[usize]) -> String,
        want: bool,
    ) -> Result<(Vec<usize>, bool), Evaluated> {
        let missing = keyed.missing();
        let reaches = missing
            .iter()
            .any(|&slot| of_slot(slot).0.has_pattern_subparts());
        if !reaches || (keyed.default.is_none() && keyed.typed.is_empty()) {
            return Ok((missing, false));
        }
        let default = match keyed.default {
            Some(item) => self.pattern_fallback(item, reaches)?,
            None => Fallback::None,
        };
        let mut keys = Keys {
            typed: &keyed.typed,
            default,
            count_parts: !keyed.budget.declared,
            budget: &mut keyed.budget,
            cache: &mut keyed.cache,
            defaulted: false,
        };
        let mut rest = Vec::new();
        let mut filled = Vec::new();
        for &slot in &missing {
            let (ty, path) = of_slot(slot);
            // A slot without subparts takes the `default` as a whole.
            if !ty.has_pattern_subparts() || keys.takes_whole(ty, accepts_default) {
                rest.push(slot);
                continue;
            }
            match self.filled_from_keys(node, ty, &mut keys, accepts_default, want) {
                Err(reported) => return Err(reported),
                Ok(Filled::Missing) => {
                    return Err(self.missing_part(
                        node,
                        ty,
                        &keyed.target,
                        path,
                        slot,
                        &missing,
                        keys.typed,
                        &of_slot,
                        plain_missing,
                    ));
                }
                Ok(Filled::Given(value)) => filled.push((slot, value)),
            }
        }
        let reached = !filled.is_empty();
        if want {
            for (slot, value) in filled {
                keyed.values[slot] = value;
            }
        }
        Ok((rest, reached))
    }

    /// The value of a slot of type `ty` that no entry names, from the type
    /// keys and the `default` of the pattern (IEEE 1800-2017 §10.9.2): of
    /// the type keys, the last whose type matches `ty` as a whole; else the
    /// `default` where it takes `ty` as a whole; else the value of each
    /// part of `ty`, read the same way. `Ok(Filled::Missing)` is a part
    /// that no type key and no `default` gives a value to. `Err` is what
    /// was reported.
    fn filled_from_keys(
        &mut self,
        node: &SyntaxNode,
        ty: &DataType,
        keys: &mut Keys<'_, '_>,
        accepts_default: fn(&DataType, &DataType) -> bool,
        want: bool,
    ) -> Result<Filled, Evaluated> {
        if let Some((_, item)) = keys
            .typed
            .iter()
            .rev()
            .find(|(key, _)| ty.matches_type(key))
        {
            return Ok(Filled::Given(self.read_entry(node, item, ty, keys, want)?));
        }
        if ty.has_pattern_subparts() && !keys.takes_whole(ty, accepts_default) {
            // A recursively assembled value occupies one slot in addition
            // to its children. Packed parts become a single integral value.
            if want && keys.count_parts {
                keys.budget
                    .retain(1)
                    .map_err(|message| self.error(node.text_range(), message))?;
            }
            let count_parts = keys.count_parts;
            keys.count_parts &= !ty.is_integral();
            let result = self.fill_parts(node, ty, keys, want);
            keys.count_parts = count_parts;
            return result;
        }
        match keys.default {
            Fallback::Whole(item) | Fallback::Typed(item, _) => {
                keys.defaulted = true;
                Ok(Filled::Given(self.read_entry(node, item, ty, keys, want)?))
            }
            Fallback::None => Ok(Filled::Missing),
        }
    }

    /// The value of an associative array the `default` of a pattern reaches
    /// (IEEE 1800-2017 §10.9.1, §7.9.11): as `'{default: v}` written for it,
    /// no entry, and what the pattern gives an element is what a read of a
    /// key without an entry takes. Where the type keys alone give the element
    /// its value, the array has no such value of its own.
    fn fill_associative(
        &mut self,
        node: &SyntaxNode,
        element: &DataType,
        keys: &mut Keys<'_, '_>,
        want: bool,
    ) -> Result<Filled, Evaluated> {
        // Whether the value is kept is known only once the element has been
        // matched, so it is first checked without being evaluated or charged.
        let outer = std::mem::replace(&mut keys.defaulted, false);
        let checked = self.filled_from_keys(node, element, keys, accepts_array_default, false)?;
        let defaulted = keys.defaulted;
        keys.defaulted |= outer;
        if matches!(checked, Filled::Missing) {
            return Ok(Filled::Missing);
        }
        let mut value = None;
        if want && defaulted {
            // The declared width of the target holds no bit of an associative
            // array, so the value of its `default` is charged as it is read.
            let declared = std::mem::replace(&mut keys.budget.declared, false);
            let filled = self.filled_from_keys(node, element, keys, accepts_array_default, true)?;
            keys.budget.declared = declared;
            let Filled::Given(filled) = filled else {
                return Ok(Filled::Missing);
            };
            value = filled;
        }
        Ok(Filled::Given(
            want.then(|| Value::Assoc(Vec::new(), value.map(Box::new))),
        ))
    }

    /// The value of a type with pattern subparts, part by part, each part
    /// read as a slot no entry names (IEEE 1800-2017 §10.9.2): the members
    /// of a struct, the elements of a fixed-size unpacked array, or the
    /// elements of a packed array or of a vector of several ranges, which
    /// are assembled into one packed value.
    fn fill_parts(
        &mut self,
        node: &SyntaxNode,
        ty: &DataType,
        keys: &mut Keys<'_, '_>,
        want: bool,
    ) -> Result<Filled, Evaluated> {
        let mut parts = Vec::new();
        if let DataType::Struct(record) = ty {
            for member in record.members.iter() {
                match self.filled_from_keys(node, &member.ty, keys, DataType::matches_type, want)? {
                    Filled::Given(value) => parts.push(value),
                    Filled::Missing => return Ok(Filled::Missing),
                }
            }
            let value = if record.packed {
                want.then(|| packed_parts(parts, record.sign, record.width()))
            } else {
                want.then(|| Value::Struct(parts.into_iter().flatten().collect()))
            };
            return Ok(Filled::Given(value));
        }
        let (part, count) = match ty {
            DataType::Array(array) => match array.dims.first() {
                Some(ArrayDimension::Fixed(range)) => {
                    // Every element is held, so the count is bounded as the
                    // bits of a constant are. Where none is stored, the
                    // elements share one type, and one stands for all.
                    let Some(count) = (if !want {
                        Some(1)
                    } else {
                        range
                            .checked_len()
                            .and_then(|count| usize::try_from(count).ok())
                            .filter(|count| *count <= MAX_WIDTH as usize)
                    }) else {
                        return Err(
                            self.error(node.text_range(), "the array has too many elements")
                        );
                    };
                    (array.element_type(), count)
                }
                Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {
                    // The result is empty. Check the element type without
                    // evaluating the entry or charging a copy to the constant.
                    let checked = self.filled_from_keys(
                        node,
                        &array.element_type(),
                        keys,
                        accepts_array_default,
                        false,
                    )?;
                    return Ok(match checked {
                        Filled::Given(_) => Filled::Given(want.then(|| Value::Array(Vec::new()))),
                        Filled::Missing => Filled::Missing,
                    });
                }
                Some(ArrayDimension::Any | ArrayDimension::Associative(_)) => {
                    return self.fill_associative(node, &array.element_type(), keys, want);
                }
                None => return Ok(Filled::Missing),
            },
            DataType::Vector(vector) => (vector.row(), vector.dims[0].width() as usize),
            DataType::PackedArray(array) if !array.dims.is_empty() => {
                (array.row(), array.dims[0].width() as usize)
            }
            _ => return Ok(Filled::Missing),
        };
        for _ in 0..count {
            match self.filled_from_keys(node, &part, keys, accepts_array_default, want)? {
                Filled::Given(value) => parts.push(value),
                Filled::Missing => return Ok(Filled::Missing),
            }
        }
        let value = match ty {
            DataType::Array(_) => want.then(|| Value::Array(parts.into_iter().flatten().collect())),
            DataType::Vector(vector) => {
                let (sign, width) = (vector.sign, vector.width());
                want.then(|| packed_parts(parts, sign, width))
            }
            DataType::PackedArray(array) => {
                let (sign, width) = (array.sign, array.width());
                want.then(|| packed_parts(parts, sign, width))
            }
            _ => return Ok(Filled::Missing),
        };
        Ok(Filled::Given(value))
    }

    /// Read an entry in its destination type and charge each retained copy.
    fn read_entry<'i>(
        &mut self,
        node: &SyntaxNode,
        item: &'i ast::PatternItem,
        destination: &DataType,
        keys: &mut Keys<'_, 'i>,
        want: bool,
    ) -> Result<Option<Value>, Evaluated> {
        let value = keys.cache.read(self, item, destination, want)?;
        if let Some(value) = value {
            keys.budget
                .charge(destination, value, 1, keys.count_parts)
                .map_err(|message| self.error(node.text_range(), message))?;
        }
        Ok(value.cloned())
    }

    /// The error of a pattern without a `default` for the slot `slot`, of
    /// type `ty` at `prefix` in a value of `target`, of which a part takes
    /// no type key: when a slot without subparts that has no value comes
    /// before it, one error that names every such slot, as `plain_missing`
    /// writes it; else the first part of this slot that no type key gives a
    /// value to, by its path from the value.
    #[allow(clippy::too_many_arguments)]
    fn missing_part<'t>(
        &mut self,
        node: &SyntaxNode,
        ty: &DataType,
        target: &DataType,
        prefix: String,
        slot: usize,
        missing: &[usize],
        typed: &[(DataType, &ast::PatternItem)],
        of_slot: &impl Fn(usize) -> (&'t DataType, String),
        plain_missing: impl FnOnce(&[usize]) -> String,
    ) -> Evaluated {
        let plain: Vec<usize> = missing
            .iter()
            .copied()
            .filter(|&slot| !of_slot(slot).0.has_pattern_subparts())
            .collect();
        if plain.iter().any(|&before| before < slot) {
            return self.error(node.text_range(), plain_missing(&plain));
        }
        let part = first_untaken(ty, typed).unwrap_or_default();
        let path = match part.as_bytes().first() {
            Some(b'[') => format!("{prefix}{part}"),
            Some(_) => format!("{prefix}.{part}"),
            None => prefix,
        };
        let what = match path.rsplit('.').next() {
            Some(last) if last.starts_with('[') => "element",
            _ => "member",
        };
        self.error(
            node.text_range(),
            format!(
                "the assignment pattern gives no value to {what} `{path}` of `{target}` and has no `default`"
            ),
        )
    }

    /// A positional assignment pattern at `pattern` for a value of
    /// `target` with `count` elements or members, or with as many as the
    /// pattern has values when `count` is `None`: one value per element or
    /// member from `items`, in order, each typed as `parts` gives it (IEEE
    /// 1800-2017 §10.9). A replication `N { value, ... }` gives the values
    /// of its list `N` times over, where it stands. Each value is read once
    /// for each type it gives a value to, as a keyed pattern reads an
    /// entry, and every copy is charged.
    fn positional_pattern<'a>(
        &mut self,
        pattern: &ast::AssignPattern,
        target: &DataType,
        count: Option<u128>,
        parts: impl Iterator<Item = &'a DataType>,
        items: &[ast::PatternItem],
        want: bool,
    ) -> Evaluated {
        let node = pattern.syntax();
        let placed = match self.placed_values(node, target, items, count, want) {
            Ok(Some(placed)) => placed,
            Ok(None) => return Evaluated::new(target.clone(), None),
            Err(reported) => return reported,
        };
        let mut budget = AggregateSize::new(self.pattern_origin.declared_bits(target));
        if let Err(message) = budget.check() {
            return self.error(node.text_range(), message);
        }
        let mut copies = EntryCache::new(target);
        let mut values = Vec::new();
        let capacity = array_capacity(target);
        for (placed, part) in placed.iter().zip(parts) {
            let value = match placed {
                Placed::Entry(item) => {
                    let evaluated = self.pattern_value(item, part, want);
                    if evaluated.ty == DataType::Error {
                        return evaluated;
                    }
                    evaluated.value.map(Cow::Owned)
                }
                Placed::Copy(value) => {
                    match copies.get(self, value.text_range(), part, want, |this| {
                        this.value_for(value, part, want, false)
                    }) {
                        Ok(value) => value.map(Cow::Borrowed),
                        Err(reported) => return reported,
                    }
                }
            };
            // Check every entry, but charge and copy only the values kept
            // by a bounded queue (§7.10.3).
            if let Some(value) = value.filter(|_| values.len() < capacity) {
                if let Err(message) = budget.charge_slot(part, &value, 1) {
                    return self.error(node.text_range(), message);
                }
                values.push(value.into_owned());
            }
        }
        let values = want.then_some(values);
        Evaluated::new(target.clone(), assembled(target, values))
    }

    /// The values of the positional assignment pattern at `node`, of
    /// `items`, for a value of `target` with `count` elements or members,
    /// or with as many as the pattern has values when `count` is `None`,
    /// each with the entry it is written in: the entries
    /// in order, and a replication as many copies of each value of its list
    /// as its count (IEEE 1800-2017 §10.9). The counts are read before any
    /// value is, each as the count of a replicated concatenation is
    /// (§11.4.12): a constant, known, nonnegative integer, and one that is
    /// not is an error at the count. A count of zero gives no value where
    /// another entry gives one, and is an error at the replication
    /// otherwise. A pattern with other than `count` values is an error at
    /// the pattern. A count that needs an unbound function local defers
    /// placement until invocation. `Err` is what was reported.
    fn placed_values<'i>(
        &mut self,
        node: &SyntaxNode,
        target: &DataType,
        items: &'i [ast::PatternItem],
        count: Option<u128>,
        want: bool,
    ) -> Result<Option<Vec<Placed<'i>>>, Evaluated> {
        // The values are placed only once the pattern is known to have as
        // many as the target has slots: a replication may name more than
        // could be held.
        let mut counts: Vec<Option<u128>> = Vec::with_capacity(items.len());
        let mut total: u128 = 0;
        let mut zero: Option<&SyntaxNode> = None;
        for item in items {
            let Some(replication) = repetition(item) else {
                counts.push(None);
                total = total.saturating_add(1);
                continue;
            };
            let Some(times) = self.replication_count(&replication, want)? else {
                return Ok(None);
            };
            let Some(list) = replication.operand() else {
                // `N{M{...}}` repeats a replication, not a list of values.
                return Err(self.error(
                    item.syntax().text_range(),
                    "a replication in an assignment pattern shall repeat a braced list of values",
                ));
            };
            let values = all_exprs(list.syntax().clone()).count() as u128;
            if values == 0 {
                return Err(self.error(
                    list.syntax().text_range(),
                    "the repeated list in an assignment pattern shall contain at least one expression",
                ));
            }
            let sum = times
                .checked_mul(values)
                .and_then(|values| total.checked_add(values));
            let Some(sum) = sum else {
                return Err(self.error(
                    item.syntax().text_range(),
                    "the replication in the assignment pattern has too many values",
                ));
            };
            total = sum;
            if times == 0 && zero.is_none() {
                zero = Some(item.syntax());
            }
            counts.push(Some(times));
        }
        if let Some(at) = zero.filter(|_| total == 0) {
            return Err(self.error(at.text_range(), "a replication count shall be positive"));
        }
        if count.is_some_and(|count| count != total) {
            let values = total;
            let members = matches!(target, DataType::Struct(_));
            return Err(self.error(
                node.text_range(),
                format!(
                    "the assignment pattern has {values} value{}, and `{target}` has {} {}",
                    if values == 1 { "" } else { "s" },
                    count.unwrap_or_default(),
                    if members { "members" } else { "elements" },
                ),
            ));
        }
        // Every value is held, so the count is bounded as the bits of a
        // constant are.
        if total > u128::from(MAX_WIDTH) {
            return Err(self.error(
                node.text_range(),
                "the assignment pattern has too many values",
            ));
        }
        let mut placed = Vec::new();
        for (item, times) in items.iter().zip(&counts) {
            match times {
                None => placed.push(Placed::Entry(item)),
                Some(times) => {
                    // The operand was read above, so a missing one is an error there.
                    let Some(list) = repetition(item).and_then(|replication| replication.operand())
                    else {
                        continue;
                    };
                    for _ in 0..*times {
                        placed.extend(all_exprs(list.syntax().clone()).map(Placed::Copy));
                    }
                }
            }
        }
        Ok(Some(placed))
    }

    /// The count of a replication of an assignment pattern (IEEE 1800-2017
    /// §10.9), read as the count of a replicated concatenation is
    /// (§11.4.12): a constant, known, nonnegative integer. A local's
    /// value is available only when executing its constant function.
    fn replication_count(
        &mut self,
        replication: &ast::Replication,
        want: bool,
    ) -> Result<Option<u128>, Evaluated> {
        let Some(count) = replication.count() else {
            return Err(self.error(
                replication.syntax().text_range(),
                "the replication has no count",
            ));
        };
        let written = SyntaxElement::Node(count.clone());
        if self.leaves_unread(&written, want) {
            return self.check_unread_bound(&written).map(|()| None);
        }
        let index = if !want && self.checking_body_declarations && self.reads_unvalued_local(&count)
        {
            let Some(index) = self.probe_constant(|probe| probe.index(&count))? else {
                return Ok(None);
            };
            index
        } else {
            self.index(&count)
        };
        match index {
            Index::Known { number, .. } if number >= 0 => Ok(Some(number as u128)),
            Index::Known { .. } => Err(self.error(
                count.text_range(),
                "a replication count shall not be negative",
            )),
            Index::Unknown => {
                Err(self.error(count.text_range(), "a replication count shall be constant"))
            }
            Index::Broken => Err(Self::poison()),
        }
    }

    /// One value of an assignment pattern, positional or keyed, read in
    /// the type of the element or the member it is written for. A pattern
    /// of its own is typed by that element or member and gives it a value
    /// part by part (IEEE 1800-2017 §10.9.2).
    fn pattern_value(&mut self, item: &ast::PatternItem, ty: &DataType, want: bool) -> Evaluated {
        let node = item.syntax();
        let Some(value) = item.value() else {
            return self.error(
                node.text_range(),
                "an element of an assignment pattern has no value",
            );
        };
        self.value_for(&value, ty, want, item.is_default())
    }

    /// One value of an assignment pattern, the value of an entry or one of
    /// the list of a replication, read in the type `ty` of the element or
    /// the member it is written for. A pattern of its own is typed by that
    /// element or member and gives it a value part by part (IEEE 1800-2017
    /// §10.9.2).
    fn value_for(
        &mut self,
        value: &ast::Expr,
        ty: &DataType,
        want: bool,
        default: bool,
    ) -> Evaluated {
        // When checking an already failed initializer, the destination still
        // supplies this entry's type. Its siblings can be checked in theirs.
        let evaluated = self.pattern_entry(value, ty, want, default);
        if self.checking_parameter_reads && !want && evaluated.ty == DataType::Error {
            return Evaluated::new(ty.clone(), None);
        }
        evaluated
    }

    fn pattern_entry(
        &mut self,
        value: &ast::Expr,
        ty: &DataType,
        want: bool,
        default: bool,
    ) -> Evaluated {
        if let Some(inner) = value.node() {
            if let Some(evaluated) =
                self.assignment_pattern_in(inner, Some(ty), want, self.pattern_origin)
            {
                return evaluated;
            }
        }
        // A value that cannot take its type is reported at the value alone,
        // not at a key written before it.
        let (range, text) = match value {
            ast::Expr::Node(kind) => (kind.syntax().text_range(), kind.syntax().text()),
            ast::Expr::Str(token) | ast::Expr::Token(token) => (token.text_range(), token.text()),
        };
        // A default key gives braces no unpacked array context (§10.8).
        let target = (!(default && ty.array().is_some())).then_some(ty);
        let evaluated = self.pattern_expr(value, target, want);
        if evaluated.ty == DataType::Error {
            return Self::poison();
        }
        // As for a scalar parameter, a named string supplies its bytes, but
        // a string concatenation or replication must itself fit a packed
        // target (IEEE 1800-2017 §6.16, §11.4.12).
        let parameter = matches!(self.pattern_origin, PatternOrigin::Parameter);
        let numeric_from_string = parameter
            && evaluated.ty == DataType::String
            && match ty {
                DataType::Vector(_) => !matches!(
                    entry_kind(value),
                    Some(SyntaxKind::CONCAT | SyntaxKind::REPLICATION)
                ),
                DataType::Real(_) => true,
                _ => false,
            };
        if !numeric_from_string && evaluated.incompatible_assignment(ty, want) {
            return self.mismatch(range, text, &evaluated.ty, ty);
        }
        if !want {
            return Evaluated::new(ty.clone(), None);
        }
        let Some(value) = evaluated.value else {
            return Self::poison();
        };
        // Check before string conversion drops unknown bits, as for a scalar
        // string parameter. Report the expression even for a keyed entry.
        if parameter
            && *ty == DataType::String
            && value.bits().is_some_and(|bits| !bits.is_two_state())
        {
            return self.error(range, "a string parameter given a value with x or z bits");
        }
        let converted = if numeric_from_string && ty.is_real() {
            value.cast_to_real(ty)
        } else {
            value.convert_to(ty)
        };
        if !converted.fits(ty) {
            return self.mismatch(range, text, &evaluated.ty, ty);
        }
        Evaluated::new(ty.clone(), Some(converted))
    }

    fn pattern_expr(
        &mut self,
        value: &ast::Expr,
        target: Option<&DataType>,
        want: bool,
    ) -> Evaluated {
        let ctx = target.map_or(SELF, Context::of_target);
        match value {
            ast::Expr::Node(kind) => {
                let evaluated =
                    self.assignment_source(kind.syntax(), target, want, self.pattern_origin);
                self.only_value(evaluated, kind.syntax().text_range())
            }
            ast::Expr::Str(token) => self.string_literal(token, ctx),
            ast::Expr::Token(token) => self.token(token, ctx),
        }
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

/// A tagged union expression that nothing gives a union: its type shall be
/// known from its context (IEEE 1800-2017 §11.9), which is an assignment-like
/// context (§10.8), a cast that writes the type or another expression its
/// type is known from. The words hold where a reader passes no target too,
/// as elaboration reads the initializer of an integral parameter in its
/// width alone: a target of another type names no union either.
const UNTYPED_TAGGED: &str = "`tagged` makes a value of a tagged union, and nothing \
     around it gives the type of the union: write it in a cast";

/// An assignment pattern that nothing gives a type: it has no
/// self-determined one, and stands as a side of an assignment-like context
/// whose other side has a type, or after a type of its own (IEEE 1800-2017
/// §10.9, §10.8). An operand of an operator, of a comparison, of a cast or
/// of a system function, a condition, a `case` item and the initializer of
/// a parameter written without a type are no such context. The words hold
/// where a reader passes no target too.
pub(super) const UNTYPED_PATTERN: &str = "an assignment pattern has no type of its own, and \
     nothing here gives it one: write the type before it, as in `T'{...}`";

/// The one place the grammar gives `new[...]` (IEEE 1800-2017 §7.5.1).
pub(super) const MISPLACED_NEW: &str = "`new[...]` stands only as the whole right-hand side of a \
     declaration assignment or of a blocking assignment to a dynamic array";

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

enum ResolvedKey<'a> {
    Slot(usize, &'a DataType),
    /// An unreadable array index still has an element type for its value.
    UnknownIndex(&'a DataType),
    Type(DataType),
}

/// Winning keyed entries and expressions in replicated lists are shared
/// by source location within one pattern (§10.9). Matching queue types can
/// retain different prefixes, so cache the result for each set of bounds.
struct EntryCache {
    entries: Vec<CachedEntry>,
    has_members: bool,
}

struct CachedEntry {
    at: TextRange,
    evaluated: Evaluated,
    reads: Option<SharedReads>,
}

impl EntryCache {
    fn new(target: &DataType) -> Self {
        // Only distinct struct members can give the same entry different
        // queue bounds. For homogeneous arrays, keep just the final value,
        // so a bounded queue need not hold on to discarded input arrays.
        let base = target.array().map_or(target, ArrayType::base_element);
        Self {
            entries: Vec::new(),
            has_members: matches!(base, DataType::Struct(_)),
        }
    }

    fn read(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        item: &ast::PatternItem,
        ty: &DataType,
        want: bool,
    ) -> Result<Option<&Value>, Evaluated> {
        self.get(evaluator, item.syntax().text_range(), ty, want, |this| {
            this.pattern_value(item, ty, want)
        })
    }

    /// Borrow the result until the budget admits its copy. An earlier
    /// type check alone cannot supply a value to a later slot.
    fn get(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        at: TextRange,
        ty: &DataType,
        want: bool,
        evaluate: impl FnOnce(&mut Evaluator<'_>) -> Evaluated,
    ) -> Result<Option<&Value>, Evaluated> {
        let matches = |entry: &CachedEntry| entry.at == at && entry.evaluated.ty.matches_type(ty);
        let index = self.entries.iter().position(|entry| {
            matches(entry)
                && entry.evaluated.ty.queue_bounds().eq(ty.queue_bounds())
                && (!want || entry.evaluated.value.is_some())
        });
        let index = match index {
            Some(index) => index,
            None => {
                // Rebuild the contextual result for a different bound, but
                // read the same items and predicates only once. A surrounding
                // entry already sharing its reads covers nested patterns.
                let share = want
                    && self.has_members
                    && ty.queue_bounds().next().is_some()
                    && evaluator.shared_reads.is_none();
                if share {
                    let reads = self
                        .entries
                        .iter()
                        .filter(|entry| matches(entry))
                        .find_map(|entry| entry.reads.clone())
                        .unwrap_or_default();
                    evaluator.shared_reads = Some(reads);
                }
                let evaluated = evaluate(evaluator);
                let reads = if share {
                    evaluator.shared_reads.take()
                } else {
                    None
                };
                if evaluated.ty == DataType::Error {
                    return Err(evaluated);
                }
                let index = self.entries.len();
                self.entries.push(CachedEntry {
                    at,
                    evaluated,
                    reads,
                });
                index
            }
        };
        Ok(self.entries[index]
            .evaluated
            .value
            .as_ref()
            .filter(|_| want))
    }
}

/// The slots read during the entry scan and the entries to apply afterward.
struct Keyed<'a> {
    /// Whether each slot is named by an entry, whether or not a value is
    /// asked for.
    named: Vec<bool>,
    /// The value each named slot takes, when a value is asked for.
    values: Vec<Option<Value>>,
    /// The `default` entry, when the pattern writes one.
    default: Option<&'a ast::PatternItem>,
    /// Type keys in source order.
    typed: Vec<(DataType, &'a ast::PatternItem)>,
    cache: EntryCache,
    /// The type the pattern gives a value to.
    target: DataType,
    budget: AggregateSize,
}

impl Keyed<'_> {
    /// The slots that still need a value, in order.
    fn missing(&self) -> Vec<usize> {
        self.named
            .iter()
            .enumerate()
            .filter_map(|(slot, named)| (!*named).then_some(slot))
            .collect()
    }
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

/// A value of a positional assignment pattern, with the entry it is
/// written in.
enum Placed<'i> {
    /// The value of an entry.
    Entry(&'i ast::PatternItem),
    /// A value of the list of a replication, one of the copies it gives.
    Copy(ast::Expr),
}

/// The replication of the entry `item` of a positional assignment pattern,
/// `N { value, ... }` (IEEE 1800-2017 §10.9), when the entry is one: its
/// count and the list it repeats. A replicated concatenation, `{N { ... }}`,
/// is a value of its own: the braces of its list stand directly inside it,
/// where the count of a replicated entry stands directly inside the
/// pattern's braces. A replication written without braces of its own whose
/// repeated list is itself a replication, `N { M { ... } }`, is also one
/// here, and has no list of values to repeat: it has no operand, and the
/// caller reports it.
fn repetition(item: &ast::PatternItem) -> Option<ast::Replication> {
    let value = item.value()?;
    let inner = value.node()?;
    (inner.kind() == SyntaxKind::REPLICATION
        && !inner
            .children_with_tokens()
            .any(|child| child.kind() == SyntaxKind::LBRACE))
    .then(|| ast::Replication::from_syntax(inner.clone()))
}

/// The outer expression of a pattern entry, through grouping parentheses.
fn entry_kind(value: &ast::Expr) -> Option<SyntaxKind> {
    let mut node = value.node()?.clone();
    while node.kind() == SyntaxKind::PAREN_EXPR {
        let inner = ast::ParenExpr::from_syntax(node).inner()?;
        let Unwrapped::Node(inner) = Evaluator::unwrap(&inner) else {
            return None;
        };
        node = inner;
    }
    Some(node.kind())
}

/// A bare identifier can name a struct member, a typedef, or an array index.
pub(super) fn member_key(key: &SyntaxNode) -> Option<&str> {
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
    Some(key.text_at(name.first_token()?.text_range()))
}

/// Whether an array element takes a `default` by assignment conversion
/// after the exact type match in `takes_whole` has failed. A packed struct
/// is a structure under §10.9.1 and §10.9.2, not a simple bit vector
/// (§6.11.1). Its members take the keys individually.
fn accepts_array_default(target: &DataType, source: &DataType) -> bool {
    match target {
        DataType::Vector(_) | DataType::PackedArray(_) => source.is_integral() || source.is_real(),
        DataType::Array(_) => target.accepts_aggregate_assignment(source),
        _ => false,
    }
}

/// What the type keys and the `default` of a pattern give a slot no entry
/// names.
enum Filled {
    /// No type key and no `default` gives a value to a part of the slot.
    Missing,
    /// The value of the slot, when one is asked for.
    Given(Option<Value>),
}

/// The `default` entry of a pattern, for the slots it fills.
enum Fallback<'a> {
    /// The pattern writes no `default`.
    None,
    /// Read the value in the destination type. The slot has no subparts,
    /// or the value is a nested assignment pattern.
    Whole(&'a ast::PatternItem),
    /// A `default` whose value is an expression, and the type of that
    /// expression.
    Typed(&'a ast::PatternItem, DataType),
}

/// The entries of a keyed pattern that give a value to the slots no index
/// or member name names, and what reading them has charged.
struct Keys<'k, 'i> {
    /// Type keys in source order.
    typed: &'k [(DataType, &'i ast::PatternItem)],
    default: Fallback<'i>,
    budget: &'k mut AggregateSize,
    cache: &'k mut EntryCache,
    /// Whether the slot is retained separately in a variable-size value.
    count_parts: bool,
    /// Whether the `default` has given a part its value.
    defaulted: bool,
}

impl Keys<'_, '_> {
    /// Whether the `default` gives a slot of type `ty` a value as a whole
    /// (IEEE 1800-2017 §10.9.2): a pattern does; an expression does when it
    /// is of the slot's type, or takes it by assignment conversion and no
    /// type key matches a part of the slot.
    fn takes_whole(
        &self,
        ty: &DataType,
        accepts_default: fn(&DataType, &DataType) -> bool,
    ) -> bool {
        match &self.default {
            Fallback::None => false,
            Fallback::Whole(_) => true,
            Fallback::Typed(_, at) => {
                ty.matches_type(at)
                    || (accepts_default(ty, at)
                        && !self
                            .typed
                            .iter()
                            .any(|(key, _)| ty.pattern_subpart_matches(key)))
            }
        }
    }
}

/// The number of leading elements an array target can retain (§7.10.3).
fn array_capacity(target: &DataType) -> usize {
    match target.array().and_then(|array| array.dims.first()) {
        Some(ArrayDimension::Queue { bound: Some(bound) }) => {
            ArrayDimension::bounded_queue_capacity(*bound)
        }
        _ => usize::MAX,
    }
}

/// The value of a pattern's `target` from the value of each of its parts, in
/// order: the members of an unpacked struct, the elements of an unpacked
/// array, or the packed value of a packed struct, a packed array, a vector
/// or an integer atom type (IEEE 1800-2017 §7.2.1, §7.4.3).
fn assembled(target: &DataType, values: Option<Vec<Value>>) -> Option<Value> {
    let values = values?;
    if target.is_integral() {
        let parts = values.into_iter().map(Some).collect();
        return Some(packed_parts(
            parts,
            target.sign().unwrap_or(Sign::Unsigned),
            target.bit_width().unwrap_or(0),
        ));
    }
    Some(match target {
        DataType::Struct(_) => Value::Struct(values),
        _ => Value::Array(values),
    })
}

/// The outermost packed dimension of an integral type that is not a struct,
/// and the type of one of its elements (IEEE 1800-2017 §6.3.2, §7.4.1): the
/// first range of a vector or of a packed array, or the implicit range of an
/// integer atom type, whose elements are one bit of the atom's state. `None`
/// for a scalar of one bit, which has no element.
pub(super) fn packed_dimension(ty: &DataType) -> Option<(Range, DataType)> {
    match ty {
        DataType::Vector(vector) => match vector.dims.first() {
            Some(range) => Some((*range, vector.row())),
            None if vector.element.width() > 1 => Some((
                Range::new(i128::from(vector.element.width()) - 1, 0),
                DataType::vector_of(1, Sign::Unsigned, ty.is_two_state()),
            )),
            None => None,
        },
        DataType::PackedArray(array) => array.dims.first().map(|range| (*range, array.row())),
        _ => None,
    }
}

/// The packed value of the parts of a packed struct, array or vector of
/// `width` bits and signedness `sign`, the first part the most significant
/// (IEEE 1800-2017 §7.2.1, §7.4.3); a part that holds no bits leaves the
/// value unknown.
fn packed_parts(parts: Vec<Option<Value>>, sign: Sign, width: u32) -> Value {
    let bits: Option<Vec<&Vec4>> = parts.iter().map(|part| part.as_ref()?.bits()).collect();
    match bits {
        Some(bits) => Value::from_bits(Vec4::concat(&bits), sign),
        None => Value::unknown(width, sign),
    }
}

/// The first part of a value of type `ty` that no type key of `typed`
/// gives a value to, as a path from the value: `a.y`, `c[1]` or `[0][1]`.
/// The empty path is the value itself. `None` when every part takes a type
/// key.
fn first_untaken(ty: &DataType, typed: &[(DataType, &ast::PatternItem)]) -> Option<String> {
    // A type key that takes the part as a whole gives every subpart a value.
    if typed.iter().any(|(key, _)| ty.matches_type(key)) {
        return None;
    }
    if !ty.has_pattern_subparts() {
        return Some(String::new());
    }
    let path = |prefix: &str, part: String| match part.as_bytes().first() {
        Some(b'[') => format!("{prefix}{part}"),
        Some(_) => format!("{prefix}.{part}"),
        None => prefix.to_owned(),
    };
    // The first element is the one at the declared left bound.
    let first = |range: Option<Range>| format!("[{}]", range.map_or(0, |range| range.left));
    let (prefix, part) = match ty {
        DataType::Struct(record) => {
            return record.members.iter().find_map(|member| {
                first_untaken(&member.ty, typed).map(|part| path(&member.name, part))
            });
        }
        DataType::Array(array) => (
            first(match array.dims.first() {
                Some(ArrayDimension::Fixed(range)) => Some(*range),
                _ => None,
            }),
            array.element_type(),
        ),
        DataType::Vector(vector) => (first(vector.dims.first().copied()), vector.row()),
        DataType::PackedArray(array) if !array.dims.is_empty() => {
            (first(array.dims.first().copied()), array.row())
        }
        _ => return None,
    };
    Some(path(&prefix, first_untaken(&part, typed)?))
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

/// The singular elements of an unpacked array value, in order.
fn flatten_elements<'a>(value: &'a Value, into: &mut Vec<&'a Value>) {
    match value {
        Value::Array(elements) => {
            for element in elements {
                flatten_elements(element, into);
            }
        }
        Value::Assoc(entries, _) => {
            for (_, element) in entries {
                flatten_elements(element, into);
            }
        }
        other => into.push(other),
    }
}

/// What a cast converts to, as [`Evaluator::written_cast`] reads it.
pub(crate) enum WrittenCast {
    Size(u32),
    /// `signed'` where true, `unsigned'` where false.
    Signing(bool),
    Const,
    Type(DataType),
}

/// A signing or `const` cast takes its width or type from its operand.
fn operand_cast(node: &SyntaxNode) -> Option<WrittenCast> {
    node.children_with_tokens()
        .take_while(|element| element.kind() != SyntaxKind::APOSTROPHE)
        .find_map(|element| {
            let kind = match element {
                SyntaxElement::Token(token) => token.kind(),
                SyntaxElement::Node(node) => node.first_token()?.kind(),
            };
            match kind {
                SyntaxKind::KW_signed => Some(WrittenCast::Signing(true)),
                SyntaxKind::KW_unsigned => Some(WrittenCast::Signing(false)),
                SyntaxKind::KW_const => Some(WrittenCast::Const),
                _ => None,
            }
        })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use std::cell::Cell;

    use iapyx_syntax::Language;

    use super::*;
    use crate::typing::diagnostics::Diagnostics;
    use crate::typing::scope::MapScope;

    thread_local! {
        /// The operands `untyped_within` has looked at on this thread.
        pub(super) static UNTYPED_STEPS: Cell<usize> = const { Cell::new(0) };
    }

    /// The operands looked at for a tagged union expression while a chain of
    /// `arms` conditionals with no such expression is typed and evaluated.
    fn untyped_steps_of_a_chain(arms: usize) -> usize {
        let chain: String = (0..arms)
            .map(|arm| format!("7 == {arm} ? {arm} : "))
            .collect();
        let parse = Language::SystemVerilog
            .parse(&format!("module m;\nlocalparam P = {chain}0;\nendmodule\n"));
        assert!(parse.is_ok());
        let conditional = parse
            .syntax()
            .descendants()
            .find(|node| node.kind() == SyntaxKind::CONDITIONAL_EXPR)
            .unwrap();
        let mut diagnostics = Diagnostics::new();
        let scope = MapScope::new();
        UNTYPED_STEPS.set(0);
        let evaluated = Evaluator::new(&scope, &mut diagnostics).evaluate(&conditional, None);
        assert!(evaluated.is_some());
        assert!(diagnostics.is_empty(), "{:?}", diagnostics.messages());
        UNTYPED_STEPS.get()
    }

    /// Each arm added to a chain of conditionals adds the same number of steps
    /// to the search for tagged union expressions, however long the chain is:
    /// plain Verilog pays for the search too.
    #[test]
    fn a_chain_of_conditionals_is_not_searched_again_from_every_arm() {
        let [short, middle, long] = [20, 40, 60].map(untyped_steps_of_a_chain);
        assert!(short < middle);
        assert_eq!(
            long - middle,
            middle - short,
            "{short} steps for 20 arms, {middle} for 40, {long} for 60"
        );
    }

    /// Every width up to `limit` a stream can have, by counting elements.
    fn widths(stream: &StreamWidth, limit: u128) -> BTreeSet<u128> {
        let mut sums = BTreeSet::from([stream.least]);
        for (element, most) in &stream.parts {
            let element = widths(element, limit);
            let mut last = sums.clone();
            for _ in 0..(*most).min(limit) {
                last = last
                    .iter()
                    .flat_map(|sum| element.iter().map(move |bits| sum + bits))
                    .filter(|sum| *sum <= limit)
                    .collect();
                sums.extend(&last);
            }
        }
        sums.retain(|sum| *sum <= limit);
        sums
    }

    /// The widths a destination takes are those of whole elements on both
    /// sides (IEEE 1800-2017 §6.24.3), and a payload stands only beside the
    /// fixed bits of its element.
    #[test]
    fn a_stream_fits_where_some_count_of_its_elements_does() {
        const LIMIT: u128 = 60;
        let element = |least, parts: &[(u128, u128)]| {
            parts
                .iter()
                .fold(StreamWidth::exact(least), |mut width, &(bits, count)| {
                    width.add_elements(StreamWidth::exact(bits), count);
                    width
                })
        };
        let any = u128::MAX;
        let elements = [
            element(2, &[]),
            element(3, &[]),
            element(2, &[(1, any)]),
            element(2, &[(4, 1)]),
            element(5, &[(3, 2), (4, 1)]),
            element(0, &[(3, 2)]),
            element(3, &[(4, any)]).repeated(1, 2).unwrap(),
            element(1, &[(6, 1)]).repeated(0, 2).unwrap(),
        ];
        let mut streams = Vec::new();
        for (index, first) in elements.iter().enumerate() {
            for (minimum, maximum) in [(0, 0), (0, 1), (0, 3), (1, 4), (2, 2), (0, any)] {
                let first = first.clone().repeated(minimum, maximum).unwrap();
                let second = elements[(index + 3) % elements.len()].clone();
                streams.push(first.clone().and(StreamWidth::exact(7)).unwrap());
                streams.push(first.clone().and(second.repeated(0, 2).unwrap()).unwrap());
                streams.push(first);
            }
        }
        for stream in &streams {
            let widths = widths(stream, LIMIT);
            for fixed in 0..24 {
                for element in [None, Some(1), Some(2), Some(5), Some(6)] {
                    let target = StreamTarget { fixed, element };
                    let fits = widths.iter().any(|width| {
                        *width >= fixed && (width - fixed).is_multiple_of(element.unwrap_or(0))
                    });
                    assert_eq!(
                        target.takes_stream(stream),
                        fits,
                        "{stream:?} into {fixed} and {element:?}"
                    );
                }
            }
        }
    }
}
