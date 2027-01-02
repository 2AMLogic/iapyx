//! Taking a stream of bits apart into the parts of a type, which a
//! bit-stream cast does (IEEE 1800-2017 §6.24.3).

use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::constructs::stream_target;
use crate::typing::data_type::{ArrayDimension, DataType, StructType};
use crate::typing::value::{bytes_of, AggregateSize, Value};

/// The value of type `ty` that holds `bits`, the most significant first.
/// The elements of an array from its left bound and the members of a struct
/// in the order declared take their bits one after the other, each converted
/// to its own type. The parts of a fixed size leave some bits over: the
/// first dynamically sized part takes them all and the later ones stay
/// empty. A queue keeps no element past its bound (§7.10.5).
///
/// The caller has checked with [`stream_target`] that the bits fill the
/// type. `Err` says which limit of the evaluator the value is past, or that
/// the bits run out after all.
pub(super) fn unpack(ty: &DataType, bits: &[Bit]) -> Result<Value, String> {
    let fixed = stream_target(ty).map_or(0, |target| target.fixed);
    let mut stream = Stream {
        bits,
        spare: bits.len().saturating_sub(count(fixed)?),
        size: AggregateSize::new(ty.value_bits()),
    };
    stream.size.check()?;
    let value = stream.take(ty)?;
    AggregateSize::of(ty, &value).check()?;
    Ok(value)
}

/// A number of elements or bits the stream holds.
fn count(number: u128) -> Result<usize, String> {
    usize::try_from(number).map_err(|_| "the array has too many elements".to_owned())
}

struct Stream<'a> {
    /// The bits no part has taken yet.
    bits: &'a [Bit],
    /// How many of them the first dynamically sized part takes: none once
    /// it has.
    spare: usize,
    /// What the value holds so far. A part of no bits, as an empty string,
    /// is counted too, so the stream does not bound their number.
    size: AggregateSize,
}

impl Stream<'_> {
    fn bits(&mut self, width: usize) -> Result<Vec4, String> {
        let (taken, left) = self
            .bits
            .split_at_checked(width)
            .ok_or("the operand of the cast holds too few bits")?;
        self.bits = left;
        Ok(Vec4::from_bits(taken))
    }

    fn take(&mut self, ty: &DataType) -> Result<Value, String> {
        match ty {
            DataType::Array(array) => {
                let element = array.element_type();
                let (length, kept) = match array.dims.first() {
                    Some(ArrayDimension::Fixed(range)) => {
                        let length = count(range.checked_len().unwrap_or(u128::MAX))?;
                        (length, length)
                    }
                    Some(ArrayDimension::Queue { bound: Some(bound) }) => (
                        self.grow(&element)?,
                        ArrayDimension::bounded_queue_capacity(*bound),
                    ),
                    _ => (self.grow(&element)?, usize::MAX),
                };
                let mut elements = self.parts(std::iter::repeat_n(&element, length))?;
                elements.truncate(kept);
                Ok(Value::Array(elements))
            }
            DataType::Struct(StructType {
                packed: false,
                members,
                ..
            }) => {
                let members = members.iter().map(|member| &member.ty);
                Ok(Value::Struct(self.parts(members)?))
            }
            DataType::String => {
                let width = std::mem::take(&mut self.spare);
                Ok(Value::Str(bytes_of(&self.bits(width)?)))
            }
            ty => {
                let width = ty.bit_width().unwrap_or(0) as usize;
                Ok(Value::Int(self.bits(width)?, Sign::Unsigned).convert_to(ty))
            }
        }
    }

    fn parts<'t>(
        &mut self,
        types: impl Iterator<Item = &'t DataType>,
    ) -> Result<Vec<Value>, String> {
        types
            .map(|ty| {
                if !self.size.declared {
                    self.size.retain(1)?;
                }
                self.take(ty)
            })
            .collect()
    }

    /// How many elements of type `element` the next dynamically sized array
    /// has. An element with no bits of a fixed size takes every bit itself.
    fn grow(&mut self, element: &DataType) -> Result<usize, String> {
        if self.spare == 0 {
            return Ok(0);
        }
        let width = count(stream_target(element).map_or(0, |target| target.fixed))?;
        if width == 0 {
            return Ok(1);
        }
        Ok(std::mem::take(&mut self.spare) / width)
    }
}
