//! The data types of the two standards: IEEE 1364-2005 clause 3 and IEEE
//! 1800-2017 clauses 6 and 7.
//!
//! A type here is what typing an expression needs of it. An integral type
//! has a bit width and a signedness; a real, a string or an aggregate has
//! neither. The integer atom types keep their name, because `int` and
//! `logic signed [31:0]` print differently although they type the same, and
//! a packed struct or an enum keeps its members, because a select of one
//! has the member's type.

use std::fmt;
use std::sync::Arc;

use iapyx_value::{Sign, Vec4};

use crate::typing::scope::identifier_key;

/// A declared range `[left:right]` of a dimension, as written: descending
/// as `[7:0]` usually, or ascending (IEEE 1364-2005 §3.4, §3.10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Range {
    pub left: i128,
    pub right: i128,
}

impl Range {
    pub const fn new(left: i128, right: i128) -> Self {
        Self { left, right }
    }

    /// Exact cardinality, unless the range spans all 2^128 index values.
    pub(crate) fn checked_len(&self) -> Option<u128> {
        self.left.abs_diff(self.right).checked_add(1)
    }

    /// The width for packed-width arithmetic, saturating at its representation limit.
    pub fn width(&self) -> u32 {
        u32::try_from(self.left.abs_diff(self.right))
            .unwrap_or(u32::MAX)
            .saturating_add(1)
    }

    /// Whether the left bound is the smaller one.
    pub fn is_ascending(&self) -> bool {
        self.left < self.right
    }

    /// The bounds of a constant indexed slice in declaration order (§7.4.6).
    /// The span is the positive width minus one. `+:` starts at the low index.
    pub(crate) fn indexed_slice(self, base: i128, span: i128, plus: bool) -> Self {
        // Keep the full width even when an out-of-range endpoint exceeds i128.
        let low = if plus {
            base.min(i128::MAX - span)
        } else {
            base.saturating_sub(span)
        };
        let high = low + span;
        if self.is_ascending() {
            Range::new(low, high)
        } else {
            Range::new(high, low)
        }
    }

    /// The position of an index in the order of the range, counting from
    /// its left bound: `Some(0)` for the left bound itself, and `None` for
    /// an index outside the range (IEEE 1364-2005 §3.10: the left bound is
    /// the first element, whichever way the range runs).
    pub fn position(&self, index: i128) -> Option<usize> {
        if !(self.left.min(self.right)..=self.left.max(self.right)).contains(&index) {
            return None;
        }
        usize::try_from(self.left.abs_diff(index)).ok()
    }

    /// The index at a position in the order of the range, counting from
    /// its left bound: the inverse of [`position`](Self::position).
    pub(crate) fn index_at(&self, position: usize) -> Option<i128> {
        let position = i128::try_from(position).ok()?;
        if self.is_ascending() {
            self.left.checked_add(position)
        } else {
            self.left.checked_sub(position)
        }
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}:{}]", self.left, self.right)
    }
}

/// The element of an integral type: a one-bit `bit` or `logic` (also `reg`
/// and every net type), or one of the integer atom types (IEEE 1364-2005
/// §3.3; IEEE 1800-2017 §6.3.1, §6.3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementType {
    /// `bit`: two-state.
    Bit,
    /// `logic`, `reg` and the net types: four-state.
    Logic,
    Byte,
    Shortint,
    Int,
    Longint,
    Integer,
    Time,
}

impl ElementType {
    /// Every element type, in the order of the grammar.
    pub const ALL: [ElementType; 8] = [
        Self::Bit,
        Self::Logic,
        Self::Byte,
        Self::Shortint,
        Self::Int,
        Self::Longint,
        Self::Integer,
        Self::Time,
    ];

    /// The bits of one element.
    pub const fn width(self) -> u32 {
        match self {
            Self::Bit | Self::Logic => 1,
            Self::Byte => 8,
            Self::Shortint => 16,
            Self::Int | Self::Integer => 32,
            Self::Longint | Self::Time => 64,
        }
    }

    /// Whether an element holds `x` and `z`: the one-bit `logic`, `reg` and
    /// nets, `integer` and `time` do; `bit`, `byte`, `shortint`, `int` and
    /// `longint` do not (IEEE 1800-2017 §6.3.2).
    pub const fn is_two_state(self) -> bool {
        matches!(
            self,
            Self::Bit | Self::Byte | Self::Shortint | Self::Int | Self::Longint
        )
    }

    /// The signedness of the element when none is written: `time` and the
    /// one-bit types are unsigned, the other atom types signed (IEEE
    /// 1364-2005 §3.11; IEEE 1800-2017 §6.3.2).
    pub const fn default_sign(self) -> Sign {
        match self {
            Self::Bit | Self::Logic | Self::Time => Sign::Unsigned,
            _ => Sign::Signed,
        }
    }

    /// The keyword that spells the element type.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bit => "bit",
            Self::Logic => "logic",
            Self::Byte => "byte",
            Self::Shortint => "shortint",
            Self::Int => "int",
            Self::Longint => "longint",
            Self::Integer => "integer",
            Self::Time => "time",
        }
    }

    /// The element a data type keyword spells.
    pub fn from_keyword(text: &str) -> Option<Self> {
        Some(match text {
            "bit" => Self::Bit,
            "logic" | "reg" => Self::Logic,
            "byte" => Self::Byte,
            "shortint" => Self::Shortint,
            "int" => Self::Int,
            "longint" => Self::Longint,
            "integer" => Self::Integer,
            "time" => Self::Time,
            _ => return None,
        })
    }
}

impl fmt::Display for ElementType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// An integral type that is one element repeated by packed dimensions: a
/// `logic [7:0]`, a `bit`, an `int`, or an `int [3:0]` (IEEE 1800-2017
/// §7.4.1). A scalar has no dimension.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VectorType {
    pub element: ElementType,
    pub sign: Sign,
    pub dims: Vec<Range>,
}

impl VectorType {
    /// The one-bit four-state scalar `logic`, unsigned.
    pub const LOGIC: Self = Self {
        element: ElementType::Logic,
        sign: Sign::Unsigned,
        dims: Vec::new(),
    };

    /// The scalar `element`, with the signedness it has when none is written.
    pub fn scalar(element: ElementType) -> Self {
        Self {
            element,
            sign: element.default_sign(),
            dims: Vec::new(),
        }
    }

    /// The one-bit four-state type of `width` bits, `[width-1:0]`.
    pub fn of_width(width: u32, sign: Sign) -> Self {
        Self::of_element(width, sign, ElementType::Logic)
    }

    /// The one-bit type of `width` bits, `[width-1:0]`, whose element is
    /// `element`.
    pub fn of_element(width: u32, sign: Sign, element: ElementType) -> Self {
        let dims = if width > 1 {
            vec![Range::new(width as i128 - 1, 0)]
        } else {
            Vec::new()
        };
        Self {
            element,
            sign,
            dims,
        }
    }

    /// The packed dimensions, then the implicit innermost range of an
    /// integer atom (§6.3.2), which type matching (§6.22.1) and a `foreach`
    /// (§12.7.3) both read.
    pub(crate) fn matching_ranges(&self) -> impl Iterator<Item = Range> + '_ {
        let width = self.element.width();
        self.dims
            .iter()
            .copied()
            .chain((width > 1).then(|| Range::new(i128::from(width) - 1, 0)))
    }

    /// The type of one index into a vector's outermost packed dimension.
    /// Like a vector index in an expression, the result is unsigned (§11.5.1).
    pub(crate) fn row(&self) -> DataType {
        DataType::Vector(Self {
            element: self.element,
            sign: Sign::Unsigned,
            dims: self.dims[1..].to_vec(),
        })
    }

    /// The number of bits: the element's width times every dimension.
    pub fn width(&self) -> u32 {
        self.dims
            .iter()
            .map(Range::width)
            .fold(self.element.width(), |bits, dim| bits.saturating_mul(dim))
    }
}

impl fmt::Display for VectorType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.element)?;
        if self.sign != self.element.default_sign() {
            write!(
                f,
                " {}",
                if self.sign.is_signed() {
                    "signed"
                } else {
                    "unsigned"
                }
            )?;
        }
        for dim in &self.dims {
            write!(f, " {dim}")?;
        }
        Ok(())
    }
}

/// A real type: `real` and `realtime` are doubles, `shortreal` a single
/// (IEEE 1364-2005 §3.9, §3.10; IEEE 1800-2017 §6.3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RealType {
    Real,
    Shortreal,
    Realtime,
}

impl RealType {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Real => "real",
            Self::Shortreal => "shortreal",
            Self::Realtime => "realtime",
        }
    }
}

impl fmt::Display for RealType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One member of a struct or a union.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub ty: DataType,
    /// The least significant bit of the member in a packed struct.
    pub offset: u32,
}

/// A struct or a union, packed or not (IEEE 1364-2005 has neither; IEEE
/// 1800-2017 §7.2, §7.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructType {
    pub packed: bool,
    pub union: bool,
    /// A `union tagged`, which holds which of its members it was given
    /// (§7.3.2).
    pub tagged: bool,
    pub sign: Sign,
    /// A declaration owns one member list. Its typedef aliases share it.
    pub members: Arc<[Member]>,
}

impl StructType {
    /// The bits of a packed struct, the sum of its members' widths, or of a
    /// packed union, the common width of its members. A packed tagged union
    /// holds its tag above the widest of its members (§7.3.2).
    pub fn width(&self) -> u32 {
        let mut widths = self
            .members
            .iter()
            .filter_map(|member| member.ty.bit_width());
        if self.tagged {
            widths.max().unwrap_or(0).saturating_add(self.tag_bits())
        } else if self.union {
            widths.next().unwrap_or(0)
        } else {
            widths.fold(0, |sum, width| sum.saturating_add(width))
        }
    }

    /// The bits of the tag of a tagged union: as few as number its members,
    /// none for a union of one (§7.3.2).
    pub(super) fn tag_bits(&self) -> u32 {
        if !self.tagged {
            return 0;
        }
        let last = self.members.len().saturating_sub(1);
        usize::BITS - last.leading_zeros()
    }

    /// The member of a name.
    pub fn member(&self, name: &str) -> Option<&Member> {
        self.member_index(name).map(|index| &self.members[index])
    }

    pub(super) fn member_index(&self, name: &str) -> Option<usize> {
        let key = identifier_key(name);
        self.members
            .iter()
            .position(|member| identifier_key(&member.name) == key)
    }
}

/// One name of an enum and its encoding in the base type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumName {
    pub name: String,
    pub value: Vec4,
}

/// An enum: its base type and its names in order (IEEE 1800-2017 §6.19).
/// The value of a name is read in the base type; the first name is 0 and
/// each name without a value is one more than the one before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumType {
    pub base: Box<DataType>,
    /// A declaration owns one name list. Its typedef aliases share it.
    pub names: Arc<[EnumName]>,
}

impl EnumType {
    pub fn width(&self) -> u32 {
        self.base.bit_width().unwrap_or(32)
    }

    pub fn sign(&self) -> Sign {
        self.base.sign().unwrap_or(Sign::Unsigned)
    }
}

/// A dimension after a declared name, which makes an unpacked array (IEEE
/// 1800-2017 §7.4.2, §7.5, §7.8, §7.10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrayDimension {
    /// `[left:right]`: a fixed number of elements.
    Fixed(Range),
    /// `[]`: as many as the array holds.
    Dynamic,
    /// `[$]` or `[$:bound]`.
    Queue { bound: Option<i128> },
    /// `[*]`, an associative array indexed by any integral value.
    Any,
    /// `[type]`, an associative array indexed by that type.
    Associative(Box<DataType>),
}

impl ArrayDimension {
    /// A bounded queue's bound is its last index. A bound beyond the
    /// host's index range can retain every representable element.
    pub(super) fn bounded_queue_capacity(bound: i128) -> usize {
        bound.saturating_add(1).clamp(0, usize::MAX as i128) as usize
    }

    pub(crate) fn matches_dimension(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Associative(a), Self::Associative(b)) => a.matches_type(b),
            (Self::Queue { .. }, Self::Queue { .. }) => true,
            _ => self == other,
        }
    }

    pub(crate) fn equivalent(&self, from: &Self) -> bool {
        match (self, from) {
            (Self::Fixed(a), Self::Fixed(b)) => {
                a.left.abs_diff(a.right) == b.left.abs_diff(b.right)
            }
            (Self::Associative(a), Self::Associative(b)) => a.equivalent_element(b),
            // Matching dimensions are equivalent (§6.22.2(a)). Queue
            // bounds apply when writing the destination (§7.10.5).
            _ => self.matches_dimension(from),
        }
    }

    /// The outer dimension may change between fixed, dynamic and queue
    /// forms in an assignment (§7.6). A fixed target needs a matching
    /// length, which can only be checked statically for a fixed source.
    fn accepts_assignment(&self, from: &Self) -> bool {
        match (self, from) {
            (
                Self::Dynamic | Self::Queue { .. },
                Self::Fixed(_) | Self::Dynamic | Self::Queue { .. },
            )
            | (Self::Fixed(_), Self::Dynamic | Self::Queue { .. }) => true,
            _ => self.equivalent(from),
        }
    }
}

impl fmt::Display for ArrayDimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(range) => write!(f, "{range}"),
            Self::Dynamic => write!(f, "[]"),
            Self::Queue { bound: None } => write!(f, "[$]"),
            Self::Queue { bound: Some(bound) } => write!(f, "[$:{bound}]"),
            Self::Any => write!(f, "[*]"),
            Self::Associative(index) => write!(f, "[{index}]"),
        }
    }
}

/// An unpacked array: an element type and its dimensions (IEEE 1364-2005
/// §3.10 has the fixed form; IEEE 1800-2017 §7.4 the rest).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrayType {
    pub element: Box<DataType>,
    pub dims: Vec<ArrayDimension>,
}

impl ArrayType {
    /// Typedefs can split the unpacked dimensions across several array
    /// types. Compare the declared bounds in order through those aliases.
    pub(crate) fn shape(&self) -> (impl Iterator<Item = &ArrayDimension>, &DataType) {
        let layers = std::iter::successors(Some(self), |array| array.element.array());
        let base = &*layers
            .clone()
            .last()
            .expect("starts with this array")
            .element;
        (layers.flat_map(|array| &array.dims), base)
    }

    /// The type of the elements once every dimension, through typedef
    /// layers, is indexed away.
    pub fn base_element(&self) -> &DataType {
        self.shape().1
    }

    /// How many unpacked dimensions the array has, through typedef layers.
    pub(super) fn dimension_count(&self) -> usize {
        self.shape().0.count()
    }

    /// The number of elements of a fixed-size array; `None` when any
    /// dimension is not fixed.
    pub fn element_count(&self) -> Option<u128> {
        let mut count = 1u128;
        for dim in &self.dims {
            match dim {
                ArrayDimension::Fixed(range) => count = count.checked_mul(range.checked_len()?)?,
                _ => return None,
            }
        }
        Some(count)
    }

    /// The type after one index: the element with the remaining dimensions.
    pub fn element_type(&self) -> DataType {
        if self.dims.len() <= 1 {
            (*self.element).clone()
        } else {
            DataType::Array(Self {
                element: self.element.clone(),
                dims: self.dims[1..].to_vec(),
            })
        }
    }

    /// The signedness the integral keys of an associative array are ordered
    /// with: that of the index type, and unsigned for the wildcard index,
    /// whatever the keys written to it (IEEE 1800-2017 §7.8.1, §7.8.4).
    pub(crate) fn key_sign(&self) -> Sign {
        match self.dims.first() {
            Some(ArrayDimension::Associative(index)) => index.sign().unwrap_or(Sign::Unsigned),
            _ => Sign::Unsigned,
        }
    }
}

/// A packed array that retains its element type, including the declaration
/// of a struct, union or enum, or the separate signing of a vector element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedArrayType {
    pub element: Box<DataType>,
    pub dims: Vec<Range>,
    pub sign: Sign,
}

impl PackedArrayType {
    /// The type of one element of the outermost dimension: an unsigned
    /// select while dimensions remain (IEEE 1800-2017 §11.5.1), else the
    /// element type itself.
    pub(crate) fn row(&self) -> DataType {
        if self.dims.len() > 1 {
            DataType::PackedArray(Self {
                element: self.element.clone(),
                sign: Sign::Unsigned,
                dims: self.dims[1..].to_vec(),
            })
        } else {
            (*self.element).clone()
        }
    }

    /// A scalar bit or logic typedef may carry its own signing. One packed
    /// dimension over that scalar is a simple bit vector (§6.11.1).
    fn scalar_bit_element(&self) -> Option<ElementType> {
        let DataType::Vector(vector) = self.element.as_ref() else {
            return None;
        };
        (vector.dims.is_empty() && matches!(vector.element, ElementType::Bit | ElementType::Logic))
            .then_some(vector.element)
    }

    pub fn width(&self) -> u32 {
        self.dims
            .iter()
            .fold(self.element.bit_width().unwrap_or(0), |bits, dim| {
                bits.saturating_mul(dim.width())
            })
    }
}

/// A data type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataType {
    /// An integral type of one element and packed dimensions.
    Vector(VectorType),
    PackedArray(PackedArrayType),
    Real(RealType),
    String,
    Chandle,
    Event,
    Void,
    Struct(StructType),
    Enum(EnumType),
    Array(ArrayType),
    /// A type named by a path the resolver did not resolve: a type
    /// parameter before its substitution, or a name that is not a type here.
    Named(Vec<String>),
    /// A type that could not be read; a diagnostic was reported.
    Error,
}

impl DataType {
    /// Whether the type could not be read, or is an aggregate with a part
    /// that could not: a diagnostic was reported of it, and a query of the
    /// whole says nothing more. Aliases of one typedef share its members,
    /// which are read once however often the typedef is repeated.
    pub(crate) fn is_failed(&self) -> bool {
        let mut read = std::collections::HashSet::new();
        let mut pending = vec![self];
        while let Some(ty) = pending.pop() {
            match ty {
                Self::Error => return true,
                Self::Array(array) => pending.push(&array.element),
                Self::Struct(record) if read.insert(record.members.as_ptr()) => {
                    pending.extend(record.members.iter().map(|member| &member.ty));
                }
                _ => {}
            }
        }
        false
    }

    /// The scalar `bit`.
    pub fn bit() -> Self {
        Self::Vector(VectorType::scalar(ElementType::Bit))
    }

    /// The scalar `logic`.
    pub fn logic() -> Self {
        Self::Vector(VectorType::LOGIC)
    }

    /// A four-state vector of `width` bits.
    pub fn vector(width: u32, sign: Sign) -> Self {
        Self::Vector(VectorType::of_width(width, sign))
    }

    /// A vector of `width` bits whose element is `bit` when `two_state` is
    /// set and `logic` otherwise: the type of an operator's result over
    /// integral operands.
    pub fn vector_of(width: u32, sign: Sign, two_state: bool) -> Self {
        Self::Vector(VectorType::of_element(
            width,
            sign,
            if two_state {
                ElementType::Bit
            } else {
                ElementType::Logic
            },
        ))
    }

    /// A vector like [`Self::vector_of`] that declares its one packed
    /// dimension, `[width-1:0]`, at every width, so one bit is `[0:0]` and
    /// no scalar: the result of `$signed` and `$unsigned` (IEEE 1800-2017
    /// §11.7) and of a signing cast (§6.24.1).
    pub(crate) fn packed_vector_of(width: u32, sign: Sign, two_state: bool) -> Self {
        Self::Vector(VectorType {
            element: if two_state {
                ElementType::Bit
            } else {
                ElementType::Logic
            },
            sign,
            dims: vec![Range::new(i128::from(width) - 1, 0)],
        })
    }

    /// The one-bit result of a comparison, a reduction or a logical
    /// operator: `bit` when `two_state` is set and `logic` otherwise.
    pub fn flag_of(two_state: bool) -> Self {
        if two_state {
            Self::bit()
        } else {
            Self::logic()
        }
    }

    /// `integer`: 32 bits, signed, four-state (IEEE 1364-2005 §3.11).
    pub fn integer() -> Self {
        Self::Vector(VectorType::scalar(ElementType::Integer))
    }

    /// `time`: 64 bits, unsigned, four-state (IEEE 1364-2005 §3.12).
    pub fn time() -> Self {
        Self::Vector(VectorType::scalar(ElementType::Time))
    }

    /// `int`: 32 bits, signed, two-state (IEEE 1800-2017 §6.3.2).
    pub fn int() -> Self {
        Self::Vector(VectorType::scalar(ElementType::Int))
    }

    /// `real` (IEEE 1364-2005 §3.9).
    pub fn real() -> Self {
        Self::Real(RealType::Real)
    }

    /// `realtime` (IEEE 1364-2005 §3.10).
    pub fn realtime() -> Self {
        Self::Real(RealType::Realtime)
    }

    /// `shortreal` (IEEE 1800-2017 §6.3.3).
    pub fn shortreal() -> Self {
        Self::Real(RealType::Shortreal)
    }

    /// The bits of an integral type.
    pub fn bit_width(&self) -> Option<u32> {
        match self {
            Self::Vector(vector) => Some(vector.width()),
            Self::PackedArray(array) => Some(array.width()),
            Self::Struct(record) if record.packed => Some(record.width()),
            Self::Enum(enumeration) => Some(enumeration.width()),
            _ => None,
        }
    }

    /// Whether the type is integral.
    pub fn is_integral(&self) -> bool {
        matches!(
            self,
            Self::Vector(_)
                | Self::PackedArray(_)
                | Self::Struct(StructType { packed: true, .. })
                | Self::Enum(_)
        )
    }

    /// Whether the type is a real.
    pub fn is_real(&self) -> bool {
        matches!(self, Self::Real(_))
    }

    /// Whether the type is an aggregate a constant holds part by part: an
    /// unpacked array or a struct that is not packed (IEEE 1800-2017 §6.4).
    pub fn is_aggregate(&self) -> bool {
        matches!(
            self,
            Self::Array(_) | Self::Struct(StructType { packed: false, .. })
        )
    }

    /// Matching types for assignment-pattern keys (IEEE 1800-2017 §6.22.1).
    pub(crate) fn matches_type(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Vector(a), Self::Vector(b)) => {
                a.sign == b.sign
                    && a.element.is_two_state() == b.element.is_two_state()
                    && a.matching_ranges().eq(b.matching_ranges())
            }
            (Self::PackedArray(a), Self::PackedArray(b)) => {
                a.sign == b.sign && a.dims == b.dims && a.element.matches_type(&b.element)
            }
            (Self::PackedArray(array), Self::Vector(vector))
            | (Self::Vector(vector), Self::PackedArray(array)) => {
                // A predefined-width integer matches a simple bit vector by
                // the vector's signing, state and range (§6.22.1(e)). Any
                // enclosing packed dimensions must also match (§6.22.1(f)).
                vector.element.width() > 1
                    && array.sign == vector.sign
                    && array.scalar_bit_element().is_some_and(|element| {
                        element.is_two_state() == vector.element.is_two_state()
                    })
                    && array.dims.iter().copied().eq(vector.matching_ranges())
            }
            (
                Self::Real(RealType::Real | RealType::Realtime),
                Self::Real(RealType::Real | RealType::Realtime),
            ) => true,
            (Self::Struct(a), Self::Struct(b)) => {
                a.sign == b.sign && Arc::ptr_eq(&a.members, &b.members)
            }
            (Self::Enum(a), Self::Enum(b)) => Arc::ptr_eq(&a.names, &b.names),
            (Self::Array(a), Self::Array(b)) => {
                let (mut left, left_base) = a.shape();
                let (mut right, right_base) = b.shape();
                left.all(|x| right.next().is_some_and(|y| x.matches_dimension(y)))
                    && right.next().is_none()
                    && left_base.matches_type(right_base)
            }
            _ => self == other,
        }
    }

    /// Matching array types can have different queue bounds (§7.10).
    /// Include every queue dimension, even through a typedef.
    pub(super) fn queue_bounds(&self) -> impl Iterator<Item = Option<i128>> + '_ {
        self.array()
            .into_iter()
            .flat_map(|array| array.shape().0)
            .filter_map(|dim| match dim {
                ArrayDimension::Queue { bound } => Some(*bound),
                _ => None,
            })
    }

    /// An unmatched member of this type can require recursive application
    /// of type and default keys (§10.9.2). A simple bit vector is a leaf.
    pub(crate) fn has_pattern_subparts(&self) -> bool {
        match self {
            Self::Struct(record) => !record.union,
            Self::Array(_) => true,
            Self::PackedArray(array) => {
                array.dims.len() != 1 || array.scalar_bit_element().is_none()
            }
            Self::Vector(vector) => vector.matching_ranges().nth(1).is_some(),
            _ => false,
        }
    }

    /// Whether a type key matches something inside this type (§10.9.2).
    /// Each array dimension repeats one type, so only one element is checked.
    pub(crate) fn pattern_subpart_matches(&self, key: &Self) -> bool {
        if !self.has_pattern_subparts() {
            return false;
        }
        let matches = |part: &Self| part.matches_type(key) || part.pattern_subpart_matches(key);
        match self {
            Self::Struct(record) => record.members.iter().any(|member| matches(&member.ty)),
            Self::Array(array) => matches(&array.element_type()),
            Self::Vector(vector) => matches(&vector.row()),
            Self::PackedArray(array) => matches(&array.row()),
            _ => false,
        }
    }

    /// Equivalent element types for an unpacked aggregate assignment
    /// (§6.22.2). Fixed array dimensions correspond by length.
    pub(crate) fn equivalent_element(&self, from: &Self) -> bool {
        match (self, from) {
            (Self::Named(_) | Self::Error, _) | (_, Self::Named(_) | Self::Error) => true,
            (Self::Array(a), Self::Array(b)) => matches!(
                (a.dims.first(), b.dims.first()),
                (Some(x), Some(y))
                    if x.equivalent(y) && a.element_type().equivalent_element(&b.element_type())
            ),
            (Self::Enum(_), _) | (_, Self::Enum(_)) => self.matches_type(from),
            (a, b) if a.is_integral() && b.is_integral() => {
                a.bit_width() == b.bit_width()
                    && a.sign() == b.sign()
                    && a.is_two_state() == b.is_two_state()
            }
            (
                Self::Real(RealType::Real | RealType::Realtime),
                Self::Real(RealType::Real | RealType::Realtime),
            ) => true,
            (Self::Struct(_), Self::Struct(_)) => self.matches_type(from),
            _ => self == from,
        }
    }

    /// A packed concatenation joins integral operands (IEEE 1800 §11.4.12).
    /// A type already in error has its own diagnostic.
    pub(crate) fn packed_concat_operand_error(&self) -> Option<String> {
        (!self.is_integral() && *self != Self::Error).then(|| {
            format!("an operand of a concatenation shall be integral, and this is a {self}")
        })
    }

    /// Type errors for an operand of a static cast to this type (IEEE 1800
    /// §6.24.1). A void call gives no value (§13.4.1). A string takes a
    /// string or an integral value (§6.16, §6.22.4). A real takes no
    /// unpacked aggregate, as Verilator 5.054 also reports.
    pub(crate) fn cast_operand_error(&self, operand: &Self) -> Option<String> {
        let found = match operand {
            Self::Error => return None,
            Self::Void => "a void".to_owned(),
            ty if self.is_real() && ty.is_aggregate() => ty.to_string(),
            ty if *self == Self::String && !ty.is_integral() && *ty != Self::String => {
                return Some(format!(
                    "the operand of a cast to `string` shall be an integral value or a string, and this is {ty}"
                ));
            }
            _ => return None,
        };
        Some(format!(
            "the operand of a cast to `{self}` shall be an integral value, a real or \
             a string, and this is {found}"
        ))
    }

    /// Assignment compatibility of the types before conversion (IEEE
    /// 1800-2017 §6.16, §6.19.3, §6.22).
    pub(crate) fn incompatible_assignment_from(&self, source: &Self) -> bool {
        if *source == DataType::Error {
            return false;
        }
        if (matches!(self, DataType::Enum(_)) && !self.matches_type(source))
            || (*self == DataType::String && source.is_real())
            || (*source == DataType::String && (self.is_integral() || self.is_real()))
        {
            return true;
        }
        // A chandle and an event can only be assigned within their own
        // type, even when no value is read (§6.14, §15.5). A void call
        // or cast gives no other type a value (§13.4).
        let exclusive = |ty: &Self| matches!(ty, Self::Chandle | Self::Event | Self::Void);
        if (exclusive(self) || exclusive(source))
            && !matches!(source, Self::Named(_))
            && self != source
        {
            return true;
        }
        if (self.is_aggregate() || source.is_aggregate())
            && !self.accepts_aggregate_assignment(source)
        {
            return true;
        }
        false
    }

    /// Declared compatibility for an aggregate assignment (§6.22, §7.6).
    /// Array element types must be equivalent, even when the outer
    /// dimensions allow different array kinds.
    pub(crate) fn accepts_aggregate_assignment(&self, from: &Self) -> bool {
        if let (Self::Array(target), Self::Array(source)) = (self, from) {
            return match (target.dims.first(), source.dims.first()) {
                (Some(a), Some(b)) => {
                    a.accepts_assignment(b)
                        && target
                            .element_type()
                            .equivalent_element(&source.element_type())
                }
                _ => false,
            };
        }
        self.equivalent_element(from)
    }

    /// The bits a value of the type holds: the width of an integral type,
    /// 64 or 32 of a real, 8 of a string, and the sum over the parts of an
    /// aggregate. `None` when an aggregate has a dimension that is not
    /// fixed, or a part that is no value here. A constant is bounded by it
    /// as a vector is by [`MAX_WIDTH`](crate::typing::literal::MAX_WIDTH).
    pub fn value_bits(&self) -> Option<u128> {
        match self {
            Self::Array(array) => {
                let ArrayDimension::Fixed(range) = array.dims.first()? else {
                    return None;
                };
                range
                    .checked_len()?
                    .checked_mul(array.element_type().value_bits()?)
            }
            // An unpacked tagged union stores only its active member.
            // Charge that member when the value is known.
            Self::Struct(record) if !record.packed && record.tagged => None,
            Self::Struct(StructType {
                packed: false,
                members,
                ..
            }) => members.iter().try_fold(0u128, |bits, member| {
                bits.checked_add(member.ty.value_bits()?)
            }),
            Self::Real(RealType::Shortreal) => Some(32),
            Self::Real(_) => Some(64),
            Self::String => Some(8),
            _ => self.bit_width().map(Into::into),
        }
    }

    /// The signedness of an integral type.
    pub fn sign(&self) -> Option<Sign> {
        match self {
            Self::Vector(vector) => Some(vector.sign),
            Self::PackedArray(array) => Some(array.sign),
            Self::Struct(record) if record.packed => Some(record.sign),
            Self::Enum(enumeration) => Some(enumeration.sign()),
            _ => None,
        }
    }

    /// Whether the type holds only `0` and `1`: a two-state element with
    /// two-state packed members.
    pub fn is_two_state(&self) -> bool {
        match self {
            Self::Vector(vector) => vector.element.is_two_state(),
            Self::PackedArray(array) => array.element.is_two_state(),
            Self::Struct(record) if record.packed => {
                record.members.iter().all(|m| m.ty.is_two_state())
            }
            Self::Enum(enumeration) => enumeration.base.is_two_state(),
            Self::Real(_) | Self::String | Self::Chandle | Self::Event | Self::Void => true,
            Self::Array(_) | Self::Named(_) | Self::Error | Self::Struct(_) => false,
        }
    }

    /// Whether every part of the type holds only `0` and `1`:
    /// [`Self::is_two_state`] for a type that is not an unpacked aggregate,
    /// and for one, whether each of its elements or members does.
    pub(crate) fn wholly_two_state(&self) -> bool {
        match self {
            Self::Array(array) => array.element.wholly_two_state(),
            Self::Struct(record) => record
                .members
                .iter()
                .all(|member| member.ty.wholly_two_state()),
            _ => self.is_two_state(),
        }
    }

    /// The type with another signedness, when it is integral.
    pub fn with_sign(&self, sign: Sign) -> DataType {
        match self {
            Self::Vector(vector) => Self::Vector(VectorType {
                sign,
                ..vector.clone()
            }),
            Self::PackedArray(array) => Self::PackedArray(PackedArrayType {
                sign,
                ..array.clone()
            }),
            Self::Struct(record) if record.packed => Self::Struct(StructType {
                sign,
                ..record.clone()
            }),
            Self::Enum(enumeration) => Self::Enum(EnumType {
                base: Box::new(enumeration.base.with_sign(sign)),
                names: enumeration.names.clone(),
            }),
            other => other.clone(),
        }
    }

    /// The four-state vector of the same bits and signedness, when the type
    /// is a vector of a two-state element: the type of a value of it that
    /// holds an unknown bit. The implicit range of an integer atom element
    /// (§6.3.2) is written out, so `int` gives `logic signed [31:0]`. `None`
    /// for any other type.
    pub fn four_state_vector(&self) -> Option<Self> {
        match self {
            Self::Vector(vector) if vector.element.is_two_state() => {
                let bits = vector.element.width();
                let mut dims = vector.dims.clone();
                if bits > 1 {
                    dims.push(Range::new(i128::from(bits) - 1, 0));
                }
                Some(Self::Vector(VectorType {
                    element: ElementType::Logic,
                    sign: vector.sign,
                    dims,
                }))
            }
            _ => None,
        }
    }

    /// The first unpacked dimension, when the type is an array.
    pub fn array(&self) -> Option<&ArrayType> {
        match self {
            Self::Array(array) => Some(array),
            _ => None,
        }
    }

    /// The member of a name, for a struct or a union.
    pub fn member(&self, name: &str) -> Option<&Member> {
        match self {
            Self::Struct(record) => record.member(name),
            _ => None,
        }
    }

    /// The packed dimensions, for the array query functions on a vector.
    pub fn packed_dims(&self) -> &[Range] {
        match self {
            Self::Vector(vector) => &vector.dims,
            _ => &[],
        }
    }
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vector(vector) => write!(f, "{vector}"),
            Self::PackedArray(array) => {
                write!(f, "{}", array.element)?;
                for dim in &array.dims {
                    write!(f, " {dim}")?;
                }
                Ok(())
            }
            Self::Real(real) => write!(f, "{real}"),
            Self::String => write!(f, "string"),
            Self::Chandle => write!(f, "chandle"),
            Self::Event => write!(f, "event"),
            Self::Void => write!(f, "void"),
            Self::Struct(record) => {
                write!(f, "{}", if record.union { "union" } else { "struct" })?;
                if record.tagged {
                    f.write_str(" tagged")?;
                }
                if record.packed {
                    f.write_str(" packed")?;
                }
                if record.sign.is_signed() {
                    f.write_str(" signed")?;
                }
                f.write_str(" { ")?;
                for (index, member) in record.members.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{} {}", member.ty, member.name)?;
                }
                f.write_str(" }")
            }
            Self::Enum(enumeration) => {
                write!(f, "enum {} {{ ", enumeration.base)?;
                for (index, name) in enumeration.names.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    f.write_str(&name.name)?;
                }
                f.write_str(" }")
            }
            Self::Array(array) => {
                // The standard's spelling of a data type without a name:
                // `int $ [2:0]`, the `$` standing where a name would.
                let (dimensions, element) = array.shape();
                write!(f, "{element} $")?;
                for dim in dimensions {
                    write!(f, " {dim}")?;
                }
                Ok(())
            }
            Self::Named(path) => write!(f, "{}", path.join("::")),
            Self::Error => write!(f, "error"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ArrayDimension, ArrayType, DataType, ElementType, EnumName, EnumType, Member, Range,
        RealType, Sign, StructType, Vec4, VectorType,
    };

    fn record(union: bool, packed: bool, members: Vec<(&str, DataType)>) -> DataType {
        let mut offset = 0;
        let members = members
            .into_iter()
            .map(|(name, ty)| {
                let member = Member {
                    name: name.to_owned(),
                    ty: ty.clone(),
                    offset: if union { 0 } else { offset },
                };
                offset += ty.bit_width().unwrap_or(0);
                member
            })
            .collect();
        DataType::Struct(StructType {
            packed,
            union,
            tagged: false,
            sign: Sign::Unsigned,
            members,
        })
    }

    #[test]
    fn widths_of_vectors_structs_and_enums() {
        assert_eq!(DataType::logic().bit_width(), Some(1));
        assert_eq!(DataType::integer().bit_width(), Some(32));
        assert_eq!(DataType::integer().sign(), Some(Sign::Signed));
        assert_eq!(DataType::time().bit_width(), Some(64));
        assert_eq!(DataType::time().sign(), Some(Sign::Unsigned));
        assert_eq!(DataType::int().bit_width(), Some(32));
        assert_eq!(DataType::real().bit_width(), None);
        assert!(DataType::real().is_real());
        let packed = record(
            false,
            true,
            vec![
                ("a", DataType::vector(3, Sign::Unsigned)),
                ("b", DataType::vector(5, Sign::Unsigned)),
            ],
        );
        assert_eq!(packed.bit_width(), Some(8));
        let union = record(
            true,
            true,
            vec![
                ("a", DataType::vector(5, Sign::Signed)),
                ("b", DataType::vector(5, Sign::Unsigned)),
            ],
        );
        assert_eq!(union.bit_width(), Some(5));
        let loose = record(
            false,
            false,
            vec![("a", DataType::vector(3, Sign::Unsigned))],
        );
        assert_eq!(loose.bit_width(), None);
        assert!(!loose.is_integral());
        let enumeration = DataType::Enum(EnumType {
            base: Box::new(DataType::vector(3, Sign::Unsigned)),
            names: vec![EnumName {
                name: "A".into(),
                value: Vec4::zero(3),
            }]
            .into(),
        });
        assert_eq!(enumeration.bit_width(), Some(3));
        assert_eq!(enumeration.sign(), Some(Sign::Unsigned));
    }

    #[test]
    fn two_state_types() {
        assert!(DataType::bit().is_two_state());
        assert!(DataType::int().is_two_state());
        assert!(!DataType::logic().is_two_state());
        assert!(!DataType::integer().is_two_state());
        assert!(!DataType::time().is_two_state());
        let packed = record(
            false,
            true,
            vec![("a", DataType::bit()), ("b", DataType::logic())],
        );
        assert!(!packed.is_two_state());
        let bits = record(
            false,
            true,
            vec![("a", DataType::bit()), ("b", DataType::int())],
        );
        assert!(bits.is_two_state());
    }

    #[test]
    fn ranges_arrays_and_display() {
        assert_eq!(Range::new(i128::MIN, i128::MAX).checked_len(), None);
        assert_eq!(
            Range::new(i128::MAX, i128::MIN + 1).checked_len(),
            Some(u128::MAX)
        );
        assert_eq!(Range::new(7, 0).width(), 8);
        assert_eq!(Range::new(0, 7).width(), 8);
        assert_eq!(Range::new(-3, 3).width(), 7);
        assert!(!Range::new(7, 0).is_ascending());
        assert!(Range::new(0, 7).is_ascending());
        // A position counts from the left bound, whichever way the range
        // runs, and an index outside the range has none.
        assert_eq!(Range::new(7, 0).position(7), Some(0));
        assert_eq!(Range::new(7, 0).position(0), Some(7));
        assert_eq!(Range::new(7, 0).position(8), None);
        assert_eq!(Range::new(7, 0).position(-1), None);
        assert_eq!(Range::new(0, 7).position(0), Some(0));
        assert_eq!(Range::new(0, 7).position(7), Some(7));
        assert_eq!(Range::new(0, 7).position(8), None);
        assert_eq!(Range::new(0, 7).position(-1), None);
        assert_eq!(Range::new(4, 7).position(5), Some(1));
        assert_eq!(Range::new(7, 4).position(5), Some(2));
        assert_eq!(Range::new(-3, 3).position(-3), Some(0));
        assert_eq!(Range::new(3, -3).position(-3), Some(6));
        assert_eq!(Range::new(2, 2).position(2), Some(0));
        assert_eq!(Range::new(2, 2).position(3), None);
        assert_eq!(Range::new(2, 2).position(1), None);
        // The index at a position counts back to the left bound the same way.
        for range in [
            Range::new(7, 0),
            Range::new(0, 7),
            Range::new(4, 7),
            Range::new(7, 4),
            Range::new(-3, 3),
            Range::new(3, -3),
            Range::new(2, 2),
        ] {
            for position in 0..range.checked_len().unwrap() {
                let index = range.index_at(position as usize).unwrap();
                assert_eq!(range.position(index), Some(position as usize), "{range}");
            }
        }
        assert_eq!(Range::new(7, 0).index_at(0), Some(7));
        assert_eq!(Range::new(0, 7).index_at(7), Some(7));
        assert_eq!(Range::new(3, -3).index_at(6), Some(-3));
        // An index past the ends of i128 has no position to name.
        assert_eq!(Range::new(i128::MAX - 1, i128::MAX).index_at(2), None);
        assert_eq!(Range::new(i128::MIN + 1, i128::MIN).index_at(2), None);
        let array = ArrayType {
            element: Box::new(DataType::int()),
            dims: vec![
                ArrayDimension::Fixed(Range::new(0, 3)),
                ArrayDimension::Fixed(Range::new(2, 0)),
            ],
        };
        assert_eq!(array.element_count(), Some(12));
        assert_eq!(array.element_type().to_string(), "int $ [2:0]");
        assert_eq!(
            DataType::Array(array.clone()).to_string(),
            "int $ [0:3] [2:0]"
        );
        // The bits of an aggregate's values bound it as a vector is bounded.
        assert!(DataType::Array(array.clone()).is_aggregate());
        assert!(!DataType::Array(array.clone()).is_integral());
        assert_eq!(DataType::Array(array.clone()).value_bits(), Some(12 * 32));
        assert_eq!(DataType::int().value_bits(), Some(32));
        assert_eq!(DataType::real().value_bits(), Some(64));
        assert_eq!(DataType::shortreal().value_bits(), Some(32));
        assert_eq!(DataType::String.value_bits(), Some(8));
        assert_eq!(
            record(
                false,
                false,
                vec![
                    ("a", DataType::int()),
                    ("b", DataType::vector(8, Sign::Unsigned)),
                    ("r", DataType::real()),
                ]
            )
            .value_bits(),
            Some(32 + 8 + 64)
        );
        assert_eq!(
            DataType::Array(ArrayType {
                element: Box::new(DataType::int()),
                dims: vec![ArrayDimension::Queue { bound: None }],
            })
            .value_bits(),
            None
        );
        assert_eq!(DataType::Chandle.value_bits(), None);
        let queue = ArrayType {
            element: Box::new(DataType::int()),
            dims: vec![
                ArrayDimension::Queue { bound: Some(7) },
                ArrayDimension::Dynamic,
                ArrayDimension::Any,
            ],
        };
        assert_eq!(queue.element_count(), None);
        assert_eq!(DataType::Array(queue).to_string(), "int $ [$:7] [] [*]");
        assert_eq!(
            VectorType::of_width(12, Sign::Signed).to_string(),
            "logic signed [11:0]"
        );
        assert_eq!(VectorType::scalar(ElementType::Int).to_string(), "int");
        assert_eq!(
            VectorType {
                element: ElementType::Int,
                sign: Sign::Unsigned,
                dims: vec![Range::new(3, 0)]
            }
            .to_string(),
            "int unsigned [3:0]"
        );
        assert_eq!(
            DataType::Vector(VectorType::scalar(ElementType::Longint)).to_string(),
            "longint"
        );
        assert_eq!(RealType::Shortreal.to_string(), "shortreal");
        assert_eq!(ElementType::from_keyword("reg"), Some(ElementType::Logic));
        assert_eq!(ElementType::from_keyword("wire"), None);
        assert_eq!(ElementType::ALL.len(), 8);
    }
}
