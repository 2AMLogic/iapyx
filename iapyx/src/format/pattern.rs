//! Assignment-pattern formatting (IEEE 1800-2017 §21.2.1.7).
//! Keep array elements in declaration order and name each structure member.

use std::fmt::Write;

use iapyx_value::{Sign, Vec4};

use super::{decimal, digits, Argument, Base, Problem};
use crate::design::Design;
use crate::typing::methods::compare_assoc_keys;
use crate::typing::{ArrayDimension, DataType, EnumType, Value};

pub(super) fn render(
    argument: &Argument,
    bits: Option<&Vec4>,
    sign: Sign,
    compact: bool,
) -> Result<String, Problem> {
    let mut out = String::new();
    match argument {
        Argument::Aggregate(value, ty) => write_value(&mut out, value, Some(ty))?,
        Argument::Enum(bits, ty) => write_integer(&mut out, bits, sign, Some(ty), compact),
        Argument::Str(bytes) => Design::write_quoted(&mut out, bytes),
        Argument::Real(real) | Argument::Realtime(real) => Design::write_real(&mut out, *real),
        _ => write_integer(
            &mut out,
            bits.ok_or(Problem::Incompatible)?,
            sign,
            None,
            compact,
        ),
    }
    Ok(out)
}

fn write_integer(out: &mut String, bits: &Vec4, sign: Sign, ty: Option<&EnumType>, compact: bool) {
    if let Some(label) = ty.and_then(|ty| ty.names.iter().find(|label| label.value == *bits)) {
        Design::write_identifier(out, &label.name);
    } else if !bits.is_two_state() {
        // A hexadecimal digit could lose which individual bits are X or Z.
        let _ = write!(out, "{}'b{bits}", bits.width());
    } else if compact {
        let hex = digits(Base::Hex, bits);
        let trimmed = hex.trim_start_matches('0');
        out.push_str("'h");
        out.push_str(if trimmed.is_empty() { "0" } else { trimmed });
    } else {
        out.push_str(&decimal(bits, sign));
    }
}

fn write_value(out: &mut String, value: &Value, ty: Option<&DataType>) -> Result<(), Problem> {
    match (value, ty) {
        (Value::Int(bits, sign), ty) => {
            let enumeration = match ty {
                Some(DataType::Enum(ty)) => Some(ty),
                _ => None,
            };
            write_integer(out, bits, *sign, enumeration, true);
        }
        (Value::Real(real), _) => Design::write_real(out, *real),
        (Value::Str(bytes), _) => Design::write_quoted(out, bytes),
        (Value::Array(values), Some(DataType::Array(array))) => {
            let element = array.element_type();
            out.push_str("'{");
            for (i, value) in values.iter().enumerate() {
                separator(out, i);
                write_value(out, value, Some(&element))?;
            }
            out.push('}');
        }
        (Value::Tagged(index, held), Some(DataType::Struct(record))) if record.tagged => {
            let member = record.members.get(*index).ok_or(Problem::Incompatible)?;
            out.push_str("tagged ");
            Design::write_identifier(out, &member.name);
            if let Some(value) = held {
                out.push(' ');
                write_value(out, value, Some(&member.ty))?;
            }
        }
        (Value::Struct(values), Some(DataType::Struct(record)))
            if !record.union && values.len() == record.members.len() =>
        {
            out.push_str("'{");
            for (i, (member, value)) in record.members.iter().zip(values).enumerate() {
                separator(out, i);
                Design::write_identifier(out, &member.name);
                out.push(':');
                write_value(out, value, Some(&member.ty))?;
            }
            out.push('}');
        }
        (Value::Assoc(entries, default), Some(DataType::Array(array))) => {
            let index = match array.dims.first() {
                Some(ArrayDimension::Associative(ty)) => Some(ty.as_ref()),
                Some(ArrayDimension::Any) => None,
                _ => return Err(Problem::Incompatible),
            };
            let sign = array.key_sign();
            let element = array.element_type();
            let mut ordered: Vec<_> = entries.iter().collect();
            ordered.sort_by(|a, b| compare_assoc_keys(&a.0, &b.0, sign));
            out.push_str("'{");
            for (i, (key, value)) in ordered.into_iter().enumerate() {
                separator(out, i);
                write_value(out, key, index)?;
                out.push(':');
                write_value(out, value, Some(&element))?;
            }
            if let Some(value) = default {
                separator(out, entries.len());
                out.push_str("default:");
                write_value(out, value, Some(&element))?;
            }
            out.push('}');
        }
        _ => return Err(Problem::Incompatible),
    }
    Ok(())
}

fn separator(out: &mut String, index: usize) {
    if index != 0 {
        out.push_str(", ");
    }
}
