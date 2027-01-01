//! A constant value: an integral value of a width and a signedness, a real,
//! a string, or an aggregate of them: the elements of an unpacked array, the
//! members of an unpacked struct, the active member of an unpacked tagged
//! union or the entries of an associative array.
//!
//! The bits of an integral value are a [`Vec4`] of `iapyx-value`, so `x`
//! and `z` travel through constant expressions the way they do through the
//! operators of the standard. Numeric conversion to a real treats each
//! unknown integral bit as zero (IEEE 1800-2017 §6.12.2).

use std::borrow::Cow;

use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::{ArrayDimension, DataType, RealType, StructType};
use crate::typing::evaluator::checked_total;
use crate::typing::literal::MAX_WIDTH;

/// A constant value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// The bits of an integral value, read as two's complement when the sign
    /// is signed.
    Int(Vec4, Sign),
    /// A real; NaN when the value is unknown.
    Real(f64),
    /// A SystemVerilog string stores bytes.
    Str(Vec<u8>),
    /// The elements of a constant of an unpacked array type, in the order
    /// of its outermost range from its left bound on; an element that has
    /// a range of its own is an array of its own.
    Array(Vec<Value>),
    /// The members of a constant of an unpacked struct type, in the order
    /// of the declaration.
    Struct(Vec<Value>),
    /// An unpacked tagged union (IEEE 1800-2017 §7.3.2). The index names
    /// the active member in declaration order. Only a `void` member has
    /// no payload. Packed unions keep their tag in the integral value.
    Tagged(usize, Option<Box<Value>>),
    /// The entries of a constant of an associative array type, each a key
    /// in the index type and the element it names (IEEE 1800-2017 §7.8), in
    /// the order a write first gave each key an element; none until one
    /// does. Beside them, the value a `default` entry of an assignment
    /// pattern gave the array, when the pattern that gave the array its
    /// value wrote one (§10.9): what a read of a key without an entry
    /// takes in place of the default value of the element type. It is no
    /// entry, so no key names it and no method counts it.
    Assoc(Vec<(Value, Value)>, Option<Box<Value>>),
}

/// One budget for constructing an aggregate and updating it in a function.
/// A declared width reserves its fixed storage. Otherwise count the values
/// held below the root as well as their bits, since an empty queue or a
/// single `void` tag can occupy a slot without contributing any bits.
#[derive(Clone, Default)]
pub(super) struct AggregateSize {
    bits: u128,
    parts: u128,
    pub(super) declared: bool,
}

impl AggregateSize {
    pub(super) fn new(width: Option<u128>) -> Self {
        Self {
            bits: width.unwrap_or(0),
            parts: 0,
            declared: width.is_some(),
        }
    }

    pub(super) fn of(ty: &DataType, value: &Value) -> Self {
        let mut size = Self::new(ty.value_bits());
        size.bits += value.unaccounted_bits_of(ty, size.declared);
        if !size.declared {
            size.parts = value.allocated_parts() - 1;
        }
        size
    }

    pub(super) fn check(&self) -> Result<(), String> {
        checked_total(self.bits, "the constant")?;
        if self.parts > u128::from(MAX_WIDTH) {
            return Err("the array has too many elements".into());
        }
        Ok(())
    }

    pub(super) fn retain(&mut self, parts: u128) -> Result<(), String> {
        self.parts += parts;
        self.check()
    }

    pub(super) fn charge_slot(
        &mut self,
        ty: &DataType,
        value: &Value,
        copies: usize,
    ) -> Result<(), String> {
        self.charge(ty, value, copies, !self.declared)
    }

    /// Packed subparts of an entry are assembled into one value, so only
    /// the containing slot counts toward the allocation limit.
    pub(super) fn charge(
        &mut self,
        ty: &DataType,
        value: &Value,
        copies: usize,
        count_parts: bool,
    ) -> Result<(), String> {
        self.bits += value.unaccounted_bits_of(ty, self.declared) * copies as u128;
        if count_parts {
            self.parts += value.allocated_parts() * copies as u128;
        }
        self.check()
    }

    /// A compound write can shrink a newly created default, or replace
    /// several elements at once. Check its final size after all changes.
    pub(super) fn add(&mut self, ty: &DataType, value: &Value) {
        self.bits += value.unaccounted_bits_of(ty, self.declared);
        if !self.declared {
            self.parts += value.allocated_parts();
        }
    }

    pub(super) fn remove(&mut self, ty: &DataType, value: &Value) {
        self.bits -= value.unaccounted_bits_of(ty, self.declared);
        if !self.declared {
            self.parts -= value.allocated_parts();
        }
    }

    pub(super) fn add_entry(&mut self, key: &Value, value: &Value, ty: &DataType) {
        self.bits += Value::entry_bits(key, value, ty);
        self.parts += key.allocated_parts() + value.allocated_parts();
    }

    pub(super) fn remove_entry(&mut self, key: &Value, value: &Value, ty: &DataType) {
        self.bits -= Value::entry_bits(key, value, ty);
        self.parts -= key.allocated_parts() + value.allocated_parts();
    }
}

impl Value {
    /// The low `width` bits of `value` (IEEE 1364-2005 §5.4.1 truncates a
    /// value assigned to a narrower variable).
    pub fn int(value: i128, width: u32, sign: Sign) -> Value {
        Value::Int(Vec4::from_u128(width, value as u128), sign)
    }

    /// The bits with their sign.
    pub fn from_bits(bits: Vec4, sign: Sign) -> Value {
        Value::Int(bits, sign)
    }

    /// One bit: `1` for `true` and `0` for `false`, unsigned.
    pub fn bit(value: bool) -> Value {
        Value::int(i128::from(value), 1, Sign::Unsigned)
    }

    /// The single bit of a comparison or a reduction: `x` for [`Bit::X`].
    pub fn from_bit(bit: Bit) -> Value {
        match bit {
            Bit::Zero => Value::bit(false),
            Bit::One => Value::bit(true),
            Bit::X => Value::unknown(1, Sign::Unsigned),
            Bit::Z => Value::unknown(1, Sign::Unsigned),
        }
    }

    /// Every bit `x`: the value of what is not known.
    pub fn unknown(width: u32, sign: Sign) -> Value {
        Value::Int(Vec4::unknown(width), sign)
    }

    /// Every bit the same: what `'0`, `'1`, `'x` and `'z` fill a context with.
    pub fn filled(bit: Bit, width: u32, sign: Sign) -> Value {
        Value::Int(Vec4::filled(width, bit), sign)
    }

    pub fn real(value: f64) -> Value {
        Value::Real(value)
    }

    /// The bits of a string: each byte eight bits, the first character the
    /// most significant, unsigned (IEEE 1364-2005 §2.6.1; IEEE 1800-2017
    /// §5.9).
    pub fn string_bits(text: &str) -> Vec4 {
        Self::byte_string_bits(text.as_bytes())
    }

    pub(crate) fn byte_string_bits(bytes: &[u8]) -> Vec4 {
        let bits: Vec<Bit> = bytes
            .iter()
            .flat_map(|byte| {
                (0..8)
                    .rev()
                    .map(move |bit| Bit::from_bool(byte >> bit & 1 == 1))
            })
            .collect();
        Vec4::from_bits(&bits)
    }

    /// A string constant from UTF-8 text.
    pub fn string(text: &str) -> Value {
        Value::Str(text.as_bytes().to_vec())
    }

    /// The bits of an integral value.
    pub fn bits(&self) -> Option<&Vec4> {
        match self {
            Value::Int(bits, _) => Some(bits),
            Value::Real(_)
            | Value::Str(_)
            | Value::Array(_)
            | Value::Struct(_)
            | Value::Tagged(..)
            | Value::Assoc(..) => None,
        }
    }

    /// The real value, or the integral value converted with its own sign.
    /// Each `x` or `z` bit reads as zero (IEEE 1800-2017 §6.12.2).
    /// Returns `None` for strings and aggregates.
    pub fn as_real(&self) -> Option<f64> {
        match self {
            Value::Real(real) => Some(*real),
            Value::Int(bits, sign) => Some(real_of_bits(&bits_for_real(bits), *sign)),
            Value::Str(_)
            | Value::Array(_)
            | Value::Struct(_)
            | Value::Tagged(..)
            | Value::Assoc(..) => None,
        }
    }

    /// The string's bytes.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Str(bytes) => Some(bytes),
            Value::Int(_, _)
            | Value::Real(_)
            | Value::Array(_)
            | Value::Struct(_)
            | Value::Tagged(..)
            | Value::Assoc(..) => None,
        }
    }

    /// The string as text when its bytes are valid UTF-8.
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(self.as_bytes()?).ok()
    }

    /// The part of the value's width not already reserved by a declared
    /// width. Without one, every stored bit counts; otherwise only the
    /// string payload beyond the reserved byte per string counts.
    pub(crate) fn unaccounted_bits(&self, declared: bool) -> u128 {
        if !declared {
            return self.stored_bits();
        }
        match self {
            Value::Str(bytes) => bytes.len().saturating_sub(1) as u128 * 8,
            Value::Array(parts) | Value::Struct(parts) => {
                parts.iter().map(|part| part.unaccounted_bits(true)).sum()
            }
            Value::Tagged(_, held) => held
                .as_deref()
                .map_or(0, |value| value.unaccounted_bits(true)),
            Value::Assoc(entries, default) => entries
                .iter()
                .map(|(key, value)| key.unaccounted_bits(true) + value.unaccounted_bits(true))
                .chain(default.iter().map(|value| value.unaccounted_bits(true)))
                .sum(),
            Value::Int(_, _) | Value::Real(_) => 0,
        }
    }

    /// As `unaccounted_bits`, with each part charged at the width of the
    /// type `ty` gives it: a `shortreal` stores 32 bits, not 64. A part the
    /// type does not describe falls back to `unaccounted_bits`.
    pub(crate) fn unaccounted_bits_of(&self, ty: &DataType, declared: bool) -> u128 {
        if declared {
            return self.unaccounted_bits(true);
        }
        match (self, ty) {
            (Value::Real(_), DataType::Real(_)) => ty.value_bits().unwrap_or(64),
            (Value::Tagged(index, held), DataType::Struct(record)) => {
                u128::from(record.tag_bits())
                    + match (record.members.get(*index), held) {
                        (Some(member), Some(value)) => value.unaccounted_bits_of(&member.ty, false),
                        _ => 0,
                    }
            }
            (Value::Array(parts), DataType::Array(array)) => {
                let element = array.element_type();
                parts
                    .iter()
                    .map(|part| part.unaccounted_bits_of(&element, false))
                    .sum()
            }
            // An entry stores its key at its own width and its element as an
            // element of any array does, and so does the value of a
            // `default`, which has no key.
            (Value::Assoc(entries, default), DataType::Array(array)) => {
                let element = array.element_type();
                entries
                    .iter()
                    .map(|(key, value)| Self::entry_bits(key, value, &element))
                    .chain(
                        default
                            .iter()
                            .map(|value| value.unaccounted_bits_of(&element, false)),
                    )
                    .sum()
            }
            (
                Value::Struct(parts),
                DataType::Struct(StructType {
                    packed: false,
                    members,
                    ..
                }),
            ) if parts.len() == members.len() => parts
                .iter()
                .zip(members.iter())
                .map(|(part, member)| part.unaccounted_bits_of(&member.ty, false))
                .sum(),
            _ => self.stored_bits(),
        }
    }

    /// The number of values materialized by a copy, including its nested
    /// elements. Empty aggregates occupy a slot even when they store no bits.
    pub(super) fn allocated_parts(&self) -> u128 {
        1 + match self {
            Value::Array(parts) | Value::Struct(parts) => {
                parts.iter().map(Value::allocated_parts).sum::<u128>()
            }
            Value::Tagged(_, held) => held.as_deref().map_or(0, Value::allocated_parts),
            Value::Assoc(entries, default) => entries
                .iter()
                .map(|(key, value)| key.allocated_parts() + value.allocated_parts())
                .chain(default.iter().map(|value| value.allocated_parts()))
                .sum(),
            Value::Int(_, _) | Value::Real(_) | Value::Str(_) => 0,
        }
    }

    /// The bits the value stores: its integral width, 64 for a real, and a
    /// byte for each of a string, at least one, with the parts of an
    /// aggregate added up.
    pub(crate) fn stored_bits(&self) -> u128 {
        match self {
            Value::Int(bits, _) => u128::from(bits.width()),
            Value::Real(_) => 64,
            Value::Str(bytes) => bytes.len().max(1) as u128 * 8,
            Value::Array(parts) | Value::Struct(parts) => {
                parts.iter().map(Value::stored_bits).sum()
            }
            Value::Tagged(_, held) => held.as_deref().map_or(0, Value::stored_bits),
            Value::Assoc(entries, default) => entries
                .iter()
                .map(|(key, value)| key.stored_bits() + value.stored_bits())
                .chain(default.iter().map(|value| value.stored_bits()))
                .sum(),
        }
    }

    /// Whether the value is not known: an integral value with an `x` or a
    /// `z`, a real that is NaN, or an aggregate with a part that is not
    /// known.
    pub fn is_unknown(&self) -> bool {
        match self {
            Value::Int(bits, _) => !bits.is_two_state(),
            Value::Real(real) => real.is_nan(),
            Value::Str(_) => false,
            Value::Array(parts) | Value::Struct(parts) => parts.iter().any(Value::is_unknown),
            Value::Tagged(_, held) => held.as_deref().is_some_and(Value::is_unknown),
            // A key that is not known names no entry, so it is not one.
            Value::Assoc(entries, _) => entries.iter().any(|(_, value)| value.is_unknown()),
        }
    }

    /// Integral keys compare by their unsigned bits, ignoring leading zeros
    /// (IEEE 1800-2017 §7.8.1). A declared index type has already converted
    /// both keys to the same width. A string key compares its bytes.
    pub(crate) fn key_names(key: &Value, stored: &Value) -> bool {
        match (key, stored) {
            (Value::Int(left, _), Value::Int(right, _)) if left.width() == right.width() => {
                left == right
            }
            (Value::Int(left, _), Value::Int(right, _)) => {
                left.case_eq(right, Sign::Unsigned) == Bit::One
            }
            _ => key == stored,
        }
    }

    /// The storage charged for one associative entry, including its key.
    pub(crate) fn entry_bits(key: &Value, value: &Value, element: &DataType) -> u128 {
        key.stored_bits() + value.unaccounted_bits_of(element, false)
    }

    /// The element the key of an associative array names among its
    /// `entries`, when a write gave the key one.
    pub(crate) fn entry<'a>(entries: &'a [(Value, Value)], key: &Value) -> Option<&'a Value> {
        entries
            .iter()
            .find(|(stored, _)| Self::key_names(key, stored))
            .map(|(_, value)| value)
    }

    /// What a read of the key of an associative array takes: the element
    /// the key names among `entries`, or else the value the `default` of
    /// an assignment pattern gave the array for a key without an entry.
    /// `None` where the array has neither, and the read takes the default
    /// value of the element type; a key that is not known names no entry.
    pub(crate) fn entry_or_default<'a>(
        entries: &'a [(Value, Value)],
        default: &'a Option<Box<Value>>,
        key: Option<&Value>,
    ) -> Option<&'a Value> {
        key.and_then(|key| Self::entry(entries, key))
            .or(default.as_deref())
    }

    /// The position of the entry `key` names among `entries`, when a write
    /// gave the key one.
    pub(crate) fn entry_position(entries: &[(Value, Value)], key: &Value) -> Option<usize> {
        entries
            .iter()
            .position(|(stored, _)| Self::key_names(key, stored))
    }

    /// The width of an integral value.
    pub fn width(&self) -> Option<u32> {
        self.bits().map(Vec4::width)
    }

    /// The signedness of an integral value.
    pub fn sign(&self) -> Option<Sign> {
        match self {
            Value::Int(_, sign) => Some(*sign),
            Value::Real(_)
            | Value::Str(_)
            | Value::Array(_)
            | Value::Struct(_)
            | Value::Tagged(..)
            | Value::Assoc(..) => None,
        }
    }

    /// The bits of an integral value as an unsigned number, when every bit
    /// is known and they fit in 128.
    pub fn to_u128(&self) -> Option<u128> {
        self.bits()?.to_u128()
    }

    /// The integral value as a signed number, read with its own sign, when
    /// every bit is known and it fits in 128.
    pub fn to_i128(&self) -> Option<i128> {
        let bits = self.bits()?;
        match self {
            Value::Int(_, Sign::Signed) => signed_i128(bits),
            _ => Some(bits.to_u128()? as i128),
        }
    }

    /// Whether the value is true (a real NaN is nonzero, so true): `None` when an unknown bit decides it
    /// (IEEE 1364-2005 §5.1.4), and for an aggregate, which no condition
    /// reads.
    pub fn truth(&self) -> Option<bool> {
        match self {
            Value::Int(bits, _) => bits.truth(),
            Value::Real(real) => Some(*real != 0.0),
            Value::Str(bytes) => Some(bytes.iter().any(|&byte| byte != 0)),
            Value::Array(_) | Value::Struct(_) | Value::Tagged(..) | Value::Assoc(..) => None,
        }
    }

    /// The bits of an unknown integral value, or `None` when they are all
    /// known: what an operator that an unknown bit makes unknown returns.
    pub fn unknown_bits(&self) -> Option<Vec4> {
        match self {
            Value::Int(bits, _) => (!bits.is_two_state()).then(|| bits.clone()),
            Value::Real(_)
            | Value::Str(_)
            | Value::Array(_)
            | Value::Struct(_)
            | Value::Tagged(..)
            | Value::Assoc(..) => None,
        }
    }

    /// The integral value extended or truncated to `width` bits: the sign
    /// bit fills when `fill` is signed, zeros otherwise (IEEE 1364-2005
    /// §5.4.1). The value keeps its own signedness. A real, a string or an
    /// aggregate is returned as it is.
    pub fn resized(&self, width: u32, fill: Sign) -> Value {
        match self {
            Value::Int(bits, sign) => Value::Int(bits.resized(width, fill), *sign),
            Value::Real(_)
            | Value::Str(_)
            | Value::Array(_)
            | Value::Struct(_)
            | Value::Tagged(..)
            | Value::Assoc(..) => self.clone(),
        }
    }

    /// The value assigned to a variable of type `target` (IEEE 1364-2005
    /// §5.4.1, §5.4.2; IEEE 1800-2017 §6.3.2, §6.12, §11.8.2): an integral
    /// value is extended by its own signedness and truncated, a real is
    /// rounded half away from zero and written in two's complement in the
    /// target's width, at every width ([`Vec4::from_real`]), an `x` or a
    /// `z` becomes `0` in a two-state type, a string is its bytes, and an
    /// aggregate takes its parts one by one, an associative array each key
    /// in its index type and each element in the element type. A value that
    /// cannot take the type is returned as it is, for the caller to report.
    pub fn convert_to(&self, target: &DataType) -> Value {
        match target {
            DataType::Vector(vector) => {
                self.convert_integral(vector.width(), vector.sign, target.is_two_state())
            }
            DataType::PackedArray(array) => {
                self.convert_integral(array.width(), array.sign, target.is_two_state())
            }
            DataType::Struct(record) if record.packed => {
                self.convert_integral(record.width(), record.sign, target.is_two_state())
            }
            DataType::Struct(record) => match self {
                Value::Tagged(index, held) if self.fits(target) => Value::Tagged(
                    *index,
                    held.as_ref()
                        .map(|value| Box::new(value.convert_to(&record.members[*index].ty))),
                ),
                Value::Struct(members) if self.fits(target) => Value::Struct(
                    members
                        .iter()
                        .zip(record.members.iter())
                        .map(|(value, member)| value.convert_to(&member.ty))
                        .collect(),
                ),
                _ => self.clone(),
            },
            DataType::Array(array) => match self {
                Value::Array(elements) if self.fits(target) => {
                    let element = array.element_type();
                    // A bounded queue keeps no element past its bound, an
                    // index (IEEE 1800-2017 §7.10.3).
                    let kept = match array.dims.first() {
                        Some(ArrayDimension::Queue { bound: Some(bound) }) => {
                            ArrayDimension::bounded_queue_capacity(*bound)
                        }
                        _ => usize::MAX,
                    };
                    Value::Array(
                        elements
                            .iter()
                            .take(kept)
                            .map(|value| value.convert_to(&element))
                            .collect(),
                    )
                }
                Value::Assoc(entries, default) if self.fits(target) => {
                    let index = match array.dims.first() {
                        Some(ArrayDimension::Associative(index)) => Some((**index).clone()),
                        _ => None,
                    };
                    let element = array.element_type();
                    Value::Assoc(
                        entries
                            .iter()
                            .map(|(key, value)| {
                                let key = index
                                    .as_ref()
                                    .map_or_else(|| key.clone(), |index| key.convert_to(index));
                                (key, value.convert_to(&element))
                            })
                            .collect(),
                        default
                            .as_ref()
                            .map(|value| Box::new(value.convert_to(&element))),
                    )
                }
                _ => self.clone(),
            },
            DataType::Enum(enumeration) => self.convert_to(&enumeration.base),
            DataType::Real(_) if self.is_aggregate() => self.clone(),
            DataType::Real(RealType::Shortreal) => {
                let rounded = match self {
                    Value::Int(bits, sign) => shortreal_of_bits(&bits_for_real(bits), *sign),
                    Value::Real(real) => narrow_single(*real),
                    Value::Str(_)
                    | Value::Array(_)
                    | Value::Struct(_)
                    | Value::Tagged(..)
                    | Value::Assoc(..) => f32::NAN,
                };
                Value::Real(widen_single(rounded))
            }
            DataType::Real(_) => Value::Real(self.as_real().unwrap_or(f64::NAN)),
            DataType::String => match self {
                Value::Int(bits, _) => Value::Str(bytes_of(bits)),
                Value::Str(_)
                | Value::Real(_)
                | Value::Array(_)
                | Value::Struct(_)
                | Value::Tagged(..)
                | Value::Assoc(..) => self.clone(),
            },
            DataType::Chandle
            | DataType::Event
            | DataType::Void
            | DataType::Named(_)
            | DataType::Error => self.clone(),
        }
    }

    fn convert_integral(&self, width: u32, sign: Sign, two_state: bool) -> Value {
        match self {
            Value::Int(bits, own) => Value::Int(convert_bits(bits, width, *own, two_state), sign),
            Value::Real(real) => Value::Int(Vec4::from_real(width, *real, two_state), sign),
            Value::Str(bytes) => Value::Int(convert_string_bits(bytes, width), sign),
            Value::Array(_) | Value::Struct(_) | Value::Tagged(..) | Value::Assoc(..) => {
                self.clone()
            }
        }
    }

    /// The value a cast to a real type gives of this one (IEEE 1800-2017
    /// §6.24.1): an integral value by its known bits, an `x` or a `z` reading
    /// 0 (IEEE 1364-2005 §4.8.2), and a string by its bytes, the unsigned
    /// constant it stands for (IEEE 1364-2005 §2.6.1), as Icarus Verilog 13.0
    /// and Verilator 5.054 read `real'(8'hx1)`, `real'(X)` and `real'(S)`.
    /// Any other value is converted as an assignment converts it.
    pub(crate) fn cast_to_real(&self, target: &DataType) -> Value {
        match self {
            Value::Str(bytes) => Value::Int(
                convert_string_bits(bytes, 8 * bytes.len().max(1) as u32),
                Sign::Unsigned,
            )
            .convert_to(target),
            other => other.convert_to(target),
        }
    }

    /// The member at a declared index. A tagged union allows access only
    /// to the active member (§7.3.2, §11.9). A `void` select is already
    /// rejected when resolving the member's type.
    pub(super) fn member(&self, index: usize) -> Result<&Value, &'static str> {
        match self {
            Value::Struct(members) => members.get(index),
            Value::Tagged(active, held) if *active == index => held.as_deref(),
            Value::Tagged(..) => return Err("the tagged union holds another member"),
            _ => None,
        }
        .ok_or("the selected member has no value")
    }

    pub(super) fn member_mut(&mut self, index: usize) -> Result<&mut Value, &'static str> {
        match self {
            Value::Struct(members) => members.get_mut(index),
            Value::Tagged(active, held) if *active == index => held.as_deref_mut(),
            Value::Tagged(..) => return Err("the tagged union holds another member"),
            _ => None,
        }
        .ok_or("the selected member has no value")
    }

    /// Whether the value is an unpacked aggregate.
    pub fn is_aggregate(&self) -> bool {
        matches!(
            self,
            Value::Array(_) | Value::Struct(_) | Value::Tagged(..) | Value::Assoc(..)
        )
    }

    /// Whether the value can take the type `target`, as an assignment gives
    /// it one (IEEE 1800-2017 §10.8): an integral value, a real or a string
    /// takes an integral type, a real takes a real type, a string takes a
    /// string type, and an aggregate takes an aggregate whose dimensions
    /// and members its parts fit one by one. A type that is not resolved
    /// here takes any value.
    pub fn fits(&self, target: &DataType) -> bool {
        if matches!(target, DataType::Named(_) | DataType::Error) {
            return true;
        }
        match self {
            Value::Int(_, _) => {
                target.bit_width().is_some() || target.is_real() || *target == DataType::String
            }
            Value::Real(_) => target.bit_width().is_some() || target.is_real(),
            Value::Str(_) => target.bit_width().is_some() || *target == DataType::String,
            Value::Array(elements) => match target {
                DataType::Array(array) => {
                    let count = u128::try_from(elements.len()).ok();
                    match array.dims.first() {
                        Some(ArrayDimension::Fixed(range)) => {
                            if range.checked_len() != count {
                                return false;
                            }
                        }
                        // A dynamic array or a queue holds any number of
                        // elements (IEEE 1800-2017 §7.5, §7.10). A bounded
                        // queue given more keeps the first `bound + 1` of
                        // them (§7.10.3), as `convert_to` does.
                        Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {}
                        _ => return false,
                    }
                    let element = array.element_type();
                    elements.iter().all(|value| value.fits(&element))
                }
                _ => false,
            },
            // An associative array takes entries whose keys have its index
            // type, any integral key for the wildcard `*` (IEEE 1800-2017
            // §7.8), and whose elements fit its element type, as the value
            // of its `default` does.
            Value::Assoc(entries, default) => match target {
                DataType::Array(array) => {
                    let keys_fit = match array.dims.first() {
                        Some(ArrayDimension::Any) => {
                            entries.iter().all(|(key, _)| key.bits().is_some())
                        }
                        Some(ArrayDimension::Associative(index)) => {
                            entries.iter().all(|(key, _)| key_fits(key, index))
                        }
                        _ => false,
                    };
                    let element = array.element_type();
                    keys_fit
                        && entries.iter().all(|(_, value)| value.fits(&element))
                        && default.iter().all(|value| value.fits(&element))
                }
                _ => false,
            },
            Value::Tagged(index, held) => match target {
                DataType::Struct(record) if !record.packed && record.tagged => {
                    record.members.get(*index).is_some_and(|member| match held {
                        None => member.ty == DataType::Void,
                        Some(value) => value.fits(&member.ty),
                    })
                }
                _ => false,
            },
            Value::Struct(members) => match target {
                DataType::Struct(record) => {
                    !record.packed
                        && !record.union
                        && members.len() == record.members.len()
                        && members
                            .iter()
                            .zip(record.members.iter())
                            .all(|(value, member)| value.fits(&member.ty))
                }
                _ => false,
            },
        }
    }

    /// The default value of a type (IEEE 1800-2017 Table 6-7): `x` in a
    /// four-state integral type, `0` in a two-state one, 0.0 in a real, the
    /// empty string, and an aggregate of the defaults of its parts; a
    /// dynamic array, a queue and an associative array hold no element.
    /// `None` where no value of the type is read: a type that is none, or
    /// an aggregate wider than [`MAX_WIDTH`], which is not allocated.
    pub(crate) fn initial(ty: &DataType) -> Option<Value> {
        Self::checked_initial(ty).ok()
    }

    /// Construct a default when a read requires it, preserving the allocation
    /// limit diagnostic for the caller to report at the select.
    pub(crate) fn checked_initial(ty: &DataType) -> Result<Value, String> {
        if let Some(width) = ty.bit_width() {
            let bit = if ty.is_two_state() { Bit::Zero } else { Bit::X };
            return Ok(Value::filled(bit, width, ty.sign().unwrap_or_default()));
        }
        let no_default = || format!("the type `{ty}` has no representable default constant value");
        if ty.is_aggregate() {
            let declared = ty.value_bits();
            let bits = declared
                .or_else(|| initial_stored_bits(ty))
                .ok_or_else(no_default)?;
            checked_total(bits, "the default value")?;
            if initial_parts(ty, declared.is_some())
                .is_none_or(|parts| parts > u128::from(MAX_WIDTH))
            {
                return Err(format!(
                    "the default value exceeds the allocation limit of {MAX_WIDTH} parts"
                ));
            }
        }
        match ty {
            DataType::Real(_) => Ok(Value::Real(0.0)),
            DataType::String => Ok(Value::Str(Vec::new())),
            DataType::Array(array) => match array.dims.first() {
                Some(ArrayDimension::Fixed(range)) => {
                    let count = range
                        .checked_len()
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or_else(no_default)?;
                    let element = Self::checked_initial(&array.element_type())?;
                    Ok(Value::Array(vec![element; count]))
                }
                // A variable-size dimension starts empty (§7.5.1, §7.8, §7.10.1).
                Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {
                    Ok(Value::Array(Vec::new()))
                }
                Some(ArrayDimension::Any | ArrayDimension::Associative(_)) => {
                    Ok(Value::Assoc(Vec::new(), None))
                }
                _ => Err(no_default()),
            },
            DataType::Struct(record) if record.tagged => {
                let first = &record.members.first().ok_or_else(no_default)?.ty;
                let held = (first != &DataType::Void)
                    .then(|| Self::checked_initial(first).map(Box::new))
                    .transpose()?;
                Ok(Value::Tagged(0, held))
            }
            DataType::Struct(record) if !record.packed && !record.union => Ok(Value::Struct(
                record
                    .members
                    .iter()
                    .map(|member| Self::checked_initial(&member.ty))
                    .collect::<Result<_, _>>()?,
            )),
            _ => Err(no_default()),
        }
    }

    /// Whether the integral value fills every one of its bits with `bit`.
    pub fn is_filled_with(&self, bit: Bit) -> bool {
        match self {
            Value::Int(bits, _) => (0..bits.width()).all(|i| bits.bit(i) == bit),
            Value::Real(_)
            | Value::Str(_)
            | Value::Array(_)
            | Value::Struct(_)
            | Value::Tagged(..)
            | Value::Assoc(..) => false,
        }
    }
}

/// Whether a key of an associative array has the index type `index`, as a
/// write converts it: the bytes of a `string` index, the width and the
/// signedness of an integral one (IEEE 1800-2017 §7.8).
fn key_fits(key: &Value, index: &DataType) -> bool {
    match key {
        Value::Str(_) => *index == DataType::String,
        Value::Int(bits, sign) if index.is_integral() => {
            Some(bits.width()) == index.bit_width() && Some(*sign) == index.sign()
        }
        _ => matches!(index, DataType::Named(_) | DataType::Error),
    }
}

/// The stored width of an initializer whose type has no declared width.
/// A variable-size dimension starts empty; every fixed part still counts.
fn initial_stored_bits(ty: &DataType) -> Option<u128> {
    match ty {
        DataType::Real(_) => ty.value_bits(),
        DataType::Array(array) => match array.dims.first()? {
            ArrayDimension::Fixed(range) => range
                .checked_len()?
                .checked_mul(initial_stored_bits(&array.element_type())?),
            // A variable-size dimension starts empty.
            ArrayDimension::Dynamic
            | ArrayDimension::Queue { .. }
            | ArrayDimension::Any
            | ArrayDimension::Associative(_) => Some(0),
        },
        DataType::Struct(record) if !record.packed && record.tagged => {
            let first = &record.members.first()?.ty;
            let bits = if *first == DataType::Void {
                0
            } else {
                initial_stored_bits(first)?
            };
            u128::from(record.tag_bits()).checked_add(bits)
        }
        DataType::Struct(StructType {
            packed: false,
            union: false,
            tagged: false,
            members,
            ..
        }) => members.iter().try_fold(0u128, |total, member| {
            total.checked_add(initial_stored_bits(&member.ty)?)
        }),
        _ => ty.value_bits(),
    }
}

/// The slots below the root of a default, before allocating any of them.
/// A fixed-width array reserves its elements by their declared width.
/// In a variable-size value, count the nested array containers too, as
/// `Value::allocated_parts` does when the value is copied.
fn initial_parts(ty: &DataType, declared: bool) -> Option<u128> {
    let child = |ty: &DataType| {
        let slot = !declared || !matches!(ty, DataType::Array(_));
        initial_parts(ty, declared)?.checked_add(u128::from(slot))
    };
    match ty {
        DataType::Array(array) => match array.dims.first()? {
            ArrayDimension::Fixed(range) => range
                .checked_len()?
                .checked_mul(child(&array.element_type())?),
            _ => Some(0),
        },
        DataType::Struct(record) if !record.packed && record.tagged => {
            let first = &record.members.first()?.ty;
            if *first == DataType::Void {
                Some(0)
            } else {
                child(first)
            }
        }
        DataType::Struct(StructType {
            packed: false,
            union: false,
            tagged: false,
            members,
            ..
        }) => members
            .iter()
            .try_fold(0u128, |total, member| total.checked_add(child(&member.ty)?)),
        _ => Some(0),
    }
}

/// Integral-to-real conversion treats each unknown bit as zero before
/// interpreting the sign or rounding to either precision (IEEE 1800-2017 §6.12.2).
fn bits_for_real(bits: &Vec4) -> Cow<'_, Vec4> {
    if bits.is_two_state() {
        Cow::Borrowed(bits)
    } else {
        Cow::Owned(collapse_unknown(bits))
    }
}

/// A `shortreal` in the binary64 that holds its value. A NaN keeps its
/// sign and its fraction, the bit that makes it signaling among them: the
/// processor's conversion quiets one, and `$shortrealtobits` gives back the
/// bits `$bitstoshortreal` was given (IEEE 1800-2017 §20.5).
pub(crate) fn widen_single(single: f32) -> f64 {
    if !single.is_nan() {
        return f64::from(single);
    }
    let bits = u64::from(single.to_bits());
    let sign = (bits >> 31) << 63;
    let fraction = (bits & 0x007f_ffff) << 29;
    f64::from_bits(sign | 0x7ff0_0000_0000_0000 | fraction)
}

/// The `shortreal` nearest a real, and for a NaN the inverse of
/// [`widen_single`]. A NaN whose fraction has no bit a `shortreal` keeps
/// becomes a quiet one, so that it stays a NaN.
pub(crate) fn narrow_single(real: f64) -> f32 {
    if !real.is_nan() {
        return real as f32;
    }
    let bits = real.to_bits();
    let sign = ((bits >> 63) as u32) << 31;
    let fraction = match ((bits >> 29) as u32) & 0x007f_ffff {
        0 => 0x0040_0000,
        fraction => fraction,
    };
    f32::from_bits(sign | 0x7f80_0000 | fraction)
}

/// Round a known integer directly to binary32. Rounding via binary64 can lose
/// the bit that decides which side of a binary32 midpoint the integer is on.
fn shortreal_of_bits(bits: &Vec4, sign: Sign) -> f32 {
    let negative = sign.is_signed() && bits.width() > 0 && bits.bit(bits.width() - 1) == Bit::One;
    let absolute;
    let magnitude = if negative {
        absolute = bits.neg(bits.width(), sign);
        &absolute
    } else {
        bits
    };
    // Every finite binary32 magnitude fits in an unsigned 128-bit integer.
    let value = if (128..magnitude.width()).any(|i| magnitude.bit(i) == Bit::One) {
        f32::INFINITY
    } else {
        magnitude
            .resized(magnitude.width().min(128), Sign::Unsigned)
            .to_u128()
            .unwrap_or(0) as f32
    };
    if negative {
        -value
    } else {
        value
    }
}

/// Convert a known integer's magnitude to binary64 after taking its sign
/// in two's complement. The caller handles unknown bits.
pub(crate) fn real_of_bits(bits: &Vec4, sign: Sign) -> f64 {
    if sign.is_signed() && bits.width() > 0 && bits.bit(bits.width() - 1) == Bit::One {
        return -unsigned_real(&bits.neg(bits.width(), sign));
    }
    unsigned_real(bits)
}

/// Convert a known unsigned magnitude to binary64, rounding once.
pub(crate) fn unsigned_real(bits: &Vec4) -> f64 {
    if let Some(value) = bits.to_u128() {
        return value as f64;
    }
    let words = bits.one_plane();
    let Some(last) = words.iter().rposition(|&word| word != 0) else {
        return 0.0;
    };
    let width = last as u32 * 64 + (64 - words[last].leading_zeros());
    if width > 1024 {
        return f64::INFINITY;
    }
    // Retain the leading 53 bits and round once, using the next bit and
    // every bit below it to distinguish a tie from a value above halfway.
    let discarded = width.saturating_sub(f64::MANTISSA_DIGITS);
    let mut significand = (discarded..width).rev().fold(0u64, |value, i| {
        (value << 1) | u64::from(bits.bit(i) == Bit::One)
    });
    if discarded > 0
        && bits.bit(discarded - 1) == Bit::One
        && (significand & 1 == 1 || (0..discarded - 1).any(|i| bits.bit(i) == Bit::One))
    {
        significand += 1;
    }
    significand as f64 * 2f64.powi(discarded as i32)
}

/// The bits of an integral value as a type `width` bits wide takes them
/// (IEEE 1364-2005 §5.4, §5.5.1): extended or truncated as `sign`, the
/// value's own signedness, says, then with every `x` and `z` made `0` for a
/// two-state type (IEEE 1800-2017 §6.3.2). The caller attaches the
/// signedness of the type.
pub(crate) fn convert_bits(bits: &Vec4, width: u32, sign: Sign, two_state: bool) -> Vec4 {
    let mut converted = bits.resized(width, sign);
    if two_state && !converted.is_two_state() {
        converted = collapse_unknown(&converted);
    }
    converted
}

/// The bits of a string as a type `width` bits wide takes them (IEEE
/// 1364-2005 §2.6.1; IEEE 1800-2017 §5.9): its bytes, the ones the width
/// cannot hold dropped at the left, extended with zeros at the left when
/// short. The caller attaches the signedness of the type.
pub(crate) fn convert_string_bits(bytes: &[u8], width: u32) -> Vec4 {
    let keep = (width as usize).div_ceil(8);
    let start = bytes.len().saturating_sub(keep);
    Value::byte_string_bits(&bytes[start..]).resized(width, Sign::Unsigned)
}

/// Every `x` and `z` becomes a `0`, each known bit kept (IEEE 1800-2017
/// §6.3.2: a two-state type holds no other value).
pub(crate) fn collapse_unknown(bits: &Vec4) -> Vec4 {
    let ones: Vec<u64> = bits
        .one_plane()
        .iter()
        .zip(bits.zero_plane())
        .map(|(one, zero)| one & !zero)
        .collect();
    let zeros: Vec<u64> = ones.iter().map(|one| !one).collect();
    Vec4::from_planes(bits.width(), &zeros, &ones)
}

/// The bytes of an integral value, most significant first, without the
/// zero bytes a string does not hold (IEEE 1800-2017 §6.16): a byte that
/// is 0 gives no character. A bit that is not 1 reads as 0.
pub(crate) fn bytes_of(bits: &Vec4) -> Vec<u8> {
    // Bytes are aligned at bit zero, so a short group stands at the high end
    // and is padded with zeros there.
    (0..bits.width().div_ceil(8))
        .rev()
        .map(|group| {
            let low = group * 8;
            let high = (low + 8).min(bits.width());
            (low..high).rev().fold(0u8, |byte, index| {
                byte << 1 | u8::from(bits.bit(index) == Bit::One)
            })
        })
        .filter(|byte| *byte != 0)
        .collect()
}

/// The bits of a signed integral value as an `i128`, read as two's
/// complement in their own width (IEEE 1364-2005 §5.5.1): the sign bit
/// fills the bits above the value, and a value of 128 bits keeps its bits,
/// its top bit the sign. `None` for an `x` or a `z` bit or a value wider
/// than 128 bits ([`Vec4::to_u128`]). The caller reads an unsigned value
/// by its bits itself.
pub(crate) fn signed_i128(bits: &Vec4) -> Option<i128> {
    let unsigned = bits.to_u128()?;
    let width = bits.width();
    if width == 128 {
        return Some(unsigned as i128);
    }
    if width > 0 && unsigned >> (width - 1) & 1 == 1 {
        Some((unsigned | (!0u128 << width)) as i128)
    } else {
        Some(unsigned as i128)
    }
}

impl core::fmt::Display for Value {
    /// What `%b` prints for an integral value inside its width, `width'b`
    /// and its bits; a real as Rust prints it; a string in quotes; an
    /// aggregate as the assignment pattern that writes its values.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Value::Int(bits, _) => write!(f, "{}'b{}", bits.width(), bits),
            Value::Real(real) => write!(f, "{real}"),
            Value::Str(bytes) => match std::str::from_utf8(bytes) {
                Ok(text) => write!(f, "{text:?}"),
                Err(_) => {
                    let escaped: String = bytes
                        .iter()
                        .flat_map(|&byte| std::ascii::escape_default(byte).map(char::from))
                        .collect();
                    write!(f, "\"{escaped}\"")
                }
            },
            Value::Array(elements) | Value::Struct(elements) => {
                let values: Vec<String> = elements.iter().map(Value::to_string).collect();
                write!(f, "'{{{}}}", values.join(", "))
            }
            Value::Tagged(index, held) => {
                write!(f, "tagged #{index}")?;
                if let Some(value) = held {
                    write!(f, " {value}")?;
                }
                Ok(())
            }
            Value::Assoc(entries, default) => {
                let entries: Vec<String> = entries
                    .iter()
                    .map(|(key, value)| format!("{key}: {value}"))
                    .chain(default.iter().map(|value| format!("default: {value}")))
                    .collect();
                write!(f, "'{{{}}}", entries.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{collapse_unknown, convert_bits, convert_string_bits, initial_parts, Value};
    use crate::typing::data_type::{ArrayDimension, ArrayType, DataType, Range, RealType};
    use iapyx_value::{Bit, Sign};

    #[test]
    fn a_default_reserves_rows_only_when_the_aggregate_has_no_fixed_width() {
        let matrix = DataType::Array(ArrayType {
            element: Box::new(DataType::logic()),
            dims: vec![ArrayDimension::Fixed(Range::new(0, 1023)); 2],
        });
        assert_eq!(initial_parts(&matrix, true), Some(1_048_576));
        assert_eq!(initial_parts(&matrix, false), Some(1_048_576 + 1024));
    }

    #[test]
    fn integers_keep_their_width_and_sign() {
        let value = Value::int(-1, 8, Sign::Signed);
        assert_eq!(value.to_string(), "8'b11111111");
        assert_eq!(value.to_i128(), Some(-1));
        assert_eq!(value.to_u128(), Some(255));
        assert_eq!(Value::int(300, 8, Sign::Unsigned).to_i128(), Some(44));
        assert_eq!(Value::int(5, 200, Sign::Unsigned).to_i128(), None);
        assert_eq!(Value::int(-1, 128, Sign::Signed).to_i128(), Some(-1));
        assert_eq!(Value::unknown(4, Sign::Signed).to_i128(), None);
        assert!(Value::unknown(4, Sign::Signed).is_unknown());
        assert_eq!(Value::unknown(4, Sign::Signed).width(), Some(4));
        assert_eq!(Value::unknown(4, Sign::Signed).sign(), Some(Sign::Signed));
        // The sign bit is read at every width a value may have: -1 is every
        // bit set, at one bit as at 128, and a value of no bit is 0.
        for width in [1, 31, 32, 63, 64, 65, 126, 127, 128] {
            assert_eq!(
                Value::int(-1, width, Sign::Signed).to_i128(),
                Some(-1),
                "signed, {width} bits"
            );
        }
        for width in [0, 1, 126, 127, 128] {
            assert_eq!(
                Value::int(0, width, Sign::Signed).to_i128(),
                Some(0),
                "signed, {width} bits"
            );
        }
        assert_eq!(
            Value::int(-(1 << 126), 127, Sign::Signed).to_i128(),
            Some(-(1 << 126))
        );
        assert_eq!(
            Value::int(i128::MIN, 128, Sign::Signed).to_i128(),
            Some(i128::MIN)
        );
        assert_eq!(
            Value::int(i128::MAX, 128, Sign::Signed).to_i128(),
            Some(i128::MAX)
        );
        // An unsigned value is read by its bits whatever its top bit: a
        // value of 128 bits is read as the `i128` of the same bits.
        assert_eq!(Value::int(-1, 8, Sign::Unsigned).to_i128(), Some(255));
        assert_eq!(
            Value::int(-1, 127, Sign::Unsigned).to_i128(),
            Some(i128::MAX)
        );
        assert_eq!(Value::int(-1, 128, Sign::Unsigned).to_i128(), Some(-1));
        assert_eq!(Value::int(0, 0, Sign::Unsigned).to_i128(), Some(0));
        // An unknown bit or a width past 128 gives no number.
        for width in [1, 127, 128] {
            assert_eq!(
                Value::unknown(width, Sign::Signed).to_i128(),
                None,
                "unknown, {width} bits"
            );
        }
        assert_eq!(Value::int(-1, 129, Sign::Signed).to_i128(), None);
        assert_eq!(Value::int(-1, 129, Sign::Unsigned).to_i128(), None);
        assert_eq!(Value::unknown(129, Sign::Signed).to_i128(), None);
    }

    #[test]
    fn extension_follows_the_fill_sign() {
        let negative = Value::int(-1, 8, Sign::Signed);
        assert_eq!(negative.resized(16, Sign::Signed).to_i128(), Some(-1));
        assert_eq!(negative.resized(16, Sign::Unsigned).to_i128(), Some(255));
        assert_eq!(negative.resized(4, Sign::Signed).to_string(), "4'b1111");
        assert_eq!(
            Value::unknown(8, Sign::Unsigned)
                .resized(12, Sign::Signed)
                .to_string(),
            "12'bxxxxxxxxxxxx"
        );
    }

    #[test]
    fn assignment_conversions() {
        let target = DataType::vector(16, Sign::Unsigned);
        assert_eq!(
            Value::int(-1, 8, Sign::Signed)
                .convert_to(&target)
                .to_string(),
            "16'b1111111111111111"
        );
        assert_eq!(
            Value::real(-2.5).convert_to(&target).to_string(),
            "16'b1111111111111101"
        );
        assert_eq!(
            Value::real(2.5).convert_to(&target).to_string(),
            "16'b0000000000000011"
        );
        assert_eq!(
            Value::real(3.7).convert_to(&target).to_string(),
            "16'b0000000000000100"
        );
        assert_eq!(
            Value::real(f64::NAN).convert_to(&target).to_string(),
            "16'bxxxxxxxxxxxxxxxx"
        );
        assert_eq!(
            Value::real(f64::NAN).convert_to(&DataType::int()).to_i128(),
            Some(0)
        );
        assert_eq!(
            Value::string("ab").convert_to(&target).to_string(),
            "16'b0110000101100010"
        );
        assert_eq!(
            Value::int(65, 16, Sign::Unsigned)
                .convert_to(&DataType::String)
                .as_str(),
            Some("A")
        );
        assert_eq!(
            Value::real(2.5).convert_to(&DataType::real()).as_real(),
            Some(2.5)
        );
        assert_eq!(
            Value::int(-1, 8, Sign::Signed)
                .convert_to(&DataType::real())
                .as_real(),
            Some(-1.0)
        );
        assert_eq!(
            Value::int(255, 8, Sign::Unsigned)
                .convert_to(&DataType::real())
                .as_real(),
            Some(255.0)
        );
        // An unknown bit reads 0 in a real (IEEE 1364-2005 §4.8.2), the
        // sign bit kept: `1001x000` signed is -112.
        assert_eq!(
            Value::unknown(8, Sign::Signed)
                .convert_to(&DataType::real())
                .as_real(),
            Some(0.0)
        );
        assert_eq!(
            Value::Int(iapyx_value::Vec4::parse("1001x000").unwrap(), Sign::Signed)
                .convert_to(&DataType::real())
                .as_real(),
            Some(-112.0)
        );
        assert_eq!(
            Value::int(-1, 32, Sign::Signed)
                .convert_to(&DataType::Vector(
                    crate::typing::data_type::VectorType::scalar(
                        crate::typing::data_type::ElementType::Int
                    )
                ))
                .to_i128(),
            Some(-1)
        );
        let two_state = Value::unknown(8, Sign::Unsigned).convert_to(&DataType::int());
        assert_eq!(two_state.to_i128(), Some(0));
        let single = DataType::Real(RealType::Shortreal);
        assert_eq!(
            Value::real(0.1).convert_to(&single).as_real(),
            Some(0.1f32 as f64)
        );
    }

    #[test]
    fn a_string_takes_the_low_bits_of_an_integral_type() {
        let unsigned = |width: u32| DataType::vector(width, Sign::Unsigned);
        assert_eq!(
            Value::string("abcd").convert_to(&unsigned(8)).to_string(),
            "8'b01100100"
        );
        assert_eq!(
            Value::string("abcd").convert_to(&unsigned(12)).to_string(),
            "12'b001101100100"
        );
        assert_eq!(
            Value::string("A").convert_to(&unsigned(16)).to_string(),
            "16'b0000000001000001"
        );
        assert_eq!(
            Value::string("").convert_to(&unsigned(16)).to_string(),
            "16'b0000000000000000"
        );
        assert_eq!(
            Value::Str(vec![0x80])
                .convert_to(&DataType::vector(8, Sign::Signed))
                .to_i128(),
            Some(-128)
        );
        assert_eq!(
            Value::Str(vec![0x80]).convert_to(&unsigned(8)).to_i128(),
            Some(128)
        );
    }

    #[test]
    fn converted_bits_follow_the_value_sign_and_the_two_state_rule() {
        let value = Value::from_bits(iapyx_value::Vec4::parse("1x01").unwrap(), Sign::Signed);
        let bits = value.bits().unwrap();
        assert_eq!(
            convert_bits(bits, 8, Sign::Signed, false).to_string(),
            "11111x01"
        );
        assert_eq!(
            convert_bits(bits, 8, Sign::Signed, true).to_string(),
            "11111001"
        );
        assert_eq!(
            convert_bits(bits, 8, Sign::Unsigned, true).to_string(),
            "00001001"
        );
        assert_eq!(convert_bits(bits, 3, Sign::Signed, true).to_string(), "001");
    }

    #[test]
    fn collapsed_unknown_bits_keep_the_known_ones_in_every_lane() {
        let mixed = iapyx_value::Vec4::parse(&format!("xz{}x{}z0", "1".repeat(30), "1".repeat(30)))
            .unwrap();
        assert_eq!(mixed.width(), 65);
        assert_eq!(mixed.lanes(), 2);
        assert!(!mixed.is_two_state());
        let collapsed = collapse_unknown(&mixed);
        assert_eq!(collapsed.width(), 65);
        assert!(collapsed.is_two_state());
        assert_eq!(
            collapsed.to_string(),
            format!("00{}0{}00", "1".repeat(30), "1".repeat(30))
        );
        let ones = (2..=62)
            .filter(|&i| i != 32)
            .fold(0u64, |ones, i| ones | (1 << i));
        assert_eq!(collapsed.one_plane(), [ones, 0].as_slice());
        assert_eq!(collapsed.zero_plane(), [!ones, 1].as_slice());
    }

    #[test]
    fn collapsed_unknown_bits_cover_an_unknown_sign_bit_and_no_bits() {
        for sign_bit in ["x", "z"] {
            let unknown_sign = iapyx_value::Vec4::parse(&format!("{sign_bit}1")).unwrap();
            assert_eq!(
                convert_bits(&unknown_sign, 8, Sign::Signed, false).to_string(),
                format!("{sign_bit}{}1", sign_bit.repeat(6))
            );
            assert_eq!(
                convert_bits(&unknown_sign, 8, Sign::Signed, true).to_string(),
                "00000001"
            );
            assert_eq!(
                convert_bits(&unknown_sign, 8, Sign::Unsigned, true).to_string(),
                "00000001"
            );
            assert_eq!(
                convert_bits(&unknown_sign, 1, Sign::Signed, true).to_string(),
                "1"
            );
        }
        let empty = collapse_unknown(&iapyx_value::Vec4::zero(0));
        assert_eq!(empty.width(), 0);
        assert!(empty.is_two_state());
        assert_eq!(empty, iapyx_value::Vec4::zero(0));
        assert_eq!(convert_bits(&empty, 0, Sign::Signed, true), empty);
    }

    #[test]
    fn converted_string_bits_keep_the_low_bits_and_extend_with_zeros() {
        let strings: [&[u8]; 11] = [
            b"",
            b"\0",
            b"\x80",
            b"\xff",
            b"A",
            b"ab",
            b"abc",
            b"\0\x01\x80\xff\0",
            b"0123456789abcdef",
            b"0123456789abcdefg",
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdef",
        ];
        for bytes in strings {
            for width in 0..=130 {
                let converted = convert_string_bits(bytes, width);
                assert_eq!(converted.width(), width, "{bytes:?} in {width} bits");
                assert_eq!(
                    converted,
                    Value::byte_string_bits(bytes).resized(width, Sign::Unsigned),
                    "{bytes:?} in {width} bits"
                );
                for i in 0..width {
                    let expected = match bytes.len().checked_sub(1 + i as usize / 8) {
                        Some(index) => Bit::from_bool(bytes[index] >> (i % 8) & 1 == 1),
                        None => Bit::Zero,
                    };
                    assert_eq!(
                        converted.bit(i),
                        expected,
                        "{bytes:?} in {width} bits, bit {i}"
                    );
                }
            }
        }
    }

    #[test]
    fn truth_and_strings() {
        assert_eq!(Value::bit(true).truth(), Some(true));
        assert_eq!(Value::int(0, 4, Sign::Signed).truth(), Some(false));
        assert_eq!(Value::unknown(4, Sign::Signed).truth(), None);
        assert_eq!(
            Value::from_bits(iapyx_value::Vec4::parse("1x").unwrap(), Sign::Unsigned).truth(),
            Some(true)
        );
        assert_eq!(Value::from_bit(Bit::X).to_string(), "1'bx");
        assert_eq!(Value::real(0.0).truth(), Some(false));
        assert_eq!(Value::real(f64::NAN).truth(), Some(true));
        assert_eq!(Value::string("A").truth(), Some(true));
        assert_eq!(Value::string_bits("A").to_string(), "01000001");
        assert_eq!(Value::string("A").to_string(), "\"A\"");
        assert_eq!(
            Value::filled(Bit::One, 3, Sign::Unsigned).to_string(),
            "3'b111"
        );
        assert!(Value::filled(Bit::One, 3, Sign::Unsigned).is_filled_with(Bit::One));
        assert_eq!(Value::int(5, 8, Sign::Unsigned).unknown_bits(), None);
        assert!(Value::real(1.0).unknown_bits().is_none());
    }

    #[test]
    fn aggregates_convert_fit_and_initialize() {
        use super::MAX_WIDTH;
        use crate::typing::data_type::{ArrayDimension, ArrayType, Member, Range, StructType};
        let pair = DataType::Array(ArrayType {
            element: Box::new(DataType::vector(8, Sign::Signed)),
            dims: vec![ArrayDimension::Fixed(Range::new(0, 1))],
        });
        let values = Value::Array(vec![Value::int(300, 32, Sign::Signed), Value::real(-1.5)]);
        let converted = values.convert_to(&pair);
        assert_eq!(
            converted.to_string(),
            // The real rounds half away from zero to -2 (§5.4.1).
            format!(
                "'{{{}, {}}}",
                Value::int(44, 8, Sign::Signed),
                Value::int(-2, 8, Sign::Signed)
            )
        );
        assert!(converted.fits(&pair));
        assert!(values.fits(&pair));
        // As many elements as the first fixed dimension declares, each of
        // the element's type; anything else is refused.
        assert!(!Value::Array(vec![Value::int(1, 32, Sign::Signed)]).fits(&pair));
        assert!(!Value::Array(vec![converted.clone(), converted.clone()]).fits(&pair));
        assert!(!Value::int(1, 32, Sign::Signed).fits(&pair));
        assert!(!converted.fits(&DataType::int()));
        assert_eq!(converted.convert_to(&DataType::real()), converted);
        assert_eq!(converted.convert_to(&DataType::shortreal()), converted);
        assert!(!converted.fits(&DataType::Struct(StructType {
            packed: false,
            union: false,
            tagged: false,
            sign: Sign::Unsigned,
            members: vec![].into(),
        })));
        assert!(!Value::Struct(vec![]).fits(&pair));
        assert_eq!(
            Value::int(1, 32, Sign::Signed).convert_to(&pair).width(),
            Some(32)
        );
        let record = DataType::Struct(StructType {
            packed: false,
            union: false,
            tagged: false,
            sign: Sign::Unsigned,
            members: vec![
                Member {
                    name: "a".to_owned(),
                    ty: DataType::vector(8, Sign::Signed),
                    offset: 0,
                },
                Member {
                    name: "b".to_owned(),
                    ty: DataType::real(),
                    offset: 0,
                },
            ]
            .into(),
        });
        let members = Value::Struct(vec![
            Value::int(300, 32, Sign::Signed),
            Value::int(3, 32, Sign::Signed),
        ]);
        assert!(members.fits(&record));
        assert_eq!(
            members.convert_to(&record),
            Value::Struct(vec![Value::int(44, 8, Sign::Signed), Value::real(3.0),])
        );
        assert!(!members.fits(&pair));
        assert_eq!(
            members.to_string(),
            format!(
                "'{{{}, {}}}",
                Value::int(300, 32, Sign::Signed),
                Value::int(3, 32, Sign::Signed)
            )
        );
        // The defaults of Table 6-7, an aggregate of the defaults of its parts.
        assert_eq!(
            Value::initial(&pair).map(|value| value.to_string()),
            Some(format!(
                "'{{{}, {}}}",
                Value::unknown(8, Sign::Signed),
                Value::unknown(8, Sign::Signed)
            ))
        );
        assert!(Value::initial(&pair).unwrap().is_unknown());
        assert!(!converted.is_unknown());
        let of_int = DataType::Array(ArrayType {
            element: Box::new(DataType::int()),
            dims: vec![ArrayDimension::Fixed(Range::new(0, 1))],
        });
        assert_eq!(
            Value::initial(&of_int),
            Some(Value::Array(vec![
                Value::int(0, 32, Sign::Signed),
                Value::int(0, 32, Sign::Signed)
            ]))
        );
        assert_eq!(
            Value::initial(&record),
            Some(Value::Struct(vec![
                Value::unknown(8, Sign::Signed),
                Value::real(0.0),
            ]))
        );
        // A dynamic array, a queue and an associative array that nothing has
        // given an element hold none (IEEE 1800-2017 §7.5.1, §7.8, §7.10.1).
        let dynamic = |dims| {
            DataType::Array(ArrayType {
                element: Box::new(DataType::int()),
                dims,
            })
        };
        assert_eq!(
            Value::initial(&dynamic(vec![ArrayDimension::Dynamic])),
            Some(Value::Array(Vec::new()))
        );
        assert_eq!(
            Value::initial(&dynamic(vec![ArrayDimension::Queue { bound: None }])),
            Some(Value::Array(Vec::new()))
        );
        assert_eq!(
            Value::initial(&dynamic(vec![ArrayDimension::Any])),
            Some(Value::Assoc(Vec::new(), None))
        );
        assert_eq!(
            Value::initial(&dynamic(vec![ArrayDimension::Associative(Box::new(
                DataType::String
            ))])),
            Some(Value::Assoc(Vec::new(), None))
        );
        // The entries of an associative array fit its index type and its
        // element type. Integral keys compare by their unsigned bits.
        let assoc = dynamic(vec![ArrayDimension::Associative(Box::new(DataType::int()))]);
        let any = dynamic(vec![ArrayDimension::Any]);
        let key = |number: i128| Value::int(number, 32, Sign::Signed);
        let list = vec![(key(3), key(30)), (key(-1), key(40))];
        let entries = Value::Assoc(list.clone(), None);
        assert!(entries.fits(&assoc));
        assert!(entries.fits(&any));
        assert!(!entries.fits(&dynamic(vec![ArrayDimension::Dynamic])));
        assert!(!Value::Array(vec![key(30), key(40)]).fits(&assoc));
        assert!(!Value::Assoc(vec![(Value::string("k"), key(1))], None).fits(&assoc));
        assert!(!Value::Assoc(vec![(Value::string("k"), key(1))], None).fits(&any));
        assert_eq!(entries.convert_to(&assoc), entries);
        assert_eq!(entries.unaccounted_bits(false), 128);
        assert_eq!(entries.stored_bits(), 128);
        assert!(!entries.is_unknown());
        assert_eq!(entries.width(), None);
        assert_eq!(entries.truth(), None);
        assert_eq!(
            Value::entry(&list, &key(3)).and_then(Value::to_i128),
            Some(30)
        );
        assert_eq!(Value::entry(&list, &key(4)), None);
        assert_eq!(Value::entry_position(&list, &key(-1)), Some(1));
        assert!(Value::key_names(&key(3), &Value::int(3, 8, Sign::Unsigned)));
        assert!(Value::key_names(
            &key(255),
            &Value::int(-1, 8, Sign::Signed)
        ));
        assert!(!Value::key_names(
            &key(-1),
            &Value::int(-1, 8, Sign::Signed)
        ));
        assert!(!Value::key_names(
            &key(-1),
            &Value::int(255, 8, Sign::Unsigned)
        ));
        assert!(!Value::key_names(&key(3), &Value::string("3")));
        assert_eq!(
            entries.to_string(),
            format!("'{{{}: {}, {}: {}}}", key(3), key(30), key(-1), key(40))
        );
        // Any number of elements takes a dynamic array or a queue, a
        // bounded queue too (it keeps the first `bound + 1`), and a fixed
        // array its own.
        let elements = |count: usize| Value::Array(vec![Value::int(0, 32, Sign::Signed); count]);
        assert!(elements(3).fits(&dynamic(vec![ArrayDimension::Dynamic])));
        assert!(elements(0).fits(&dynamic(vec![ArrayDimension::Queue { bound: None }])));
        assert!(elements(2).fits(&dynamic(vec![ArrayDimension::Queue { bound: Some(2) }])));
        assert!(elements(3).fits(&dynamic(vec![ArrayDimension::Queue { bound: Some(1) }])));
        assert!(!elements(3).fits(&dynamic(vec![ArrayDimension::Any])));
        // An aggregate wider than the widest vector is not allocated.
        assert_eq!(
            Value::initial(&DataType::Array(ArrayType {
                element: Box::new(DataType::int()),
                dims: vec![ArrayDimension::Fixed(Range::new(
                    0,
                    i128::from(MAX_WIDTH / 32 + 1),
                ))],
            })),
            None
        );
        assert_eq!(Value::Array(vec![Value::real(f64::NAN)]).truth(), None);
        assert!(Value::Array(vec![Value::real(f64::NAN)]).is_unknown());
        assert_eq!(Value::Array(vec![]).width(), None);
        assert_eq!(Value::Array(vec![]).sign(), None);
    }
}
