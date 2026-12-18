//! The built-in methods of a string and of an enum value, read in a
//! constant expression (IEEE 1800-2017 §6.16.3 to §6.16.12, §6.19.4).
//!
//! A method is called on a value: `s.len()`, `s.compare(t)`, `e.next`,
//! `e.next(2)`. Each argument is read in the type of the method's formal
//! argument and converted to it, as an argument of a function is. The
//! methods that change their string, `putc` and the `itoa`, `hextoa`,
//! `octtoa`, `bintoa` and `realtoa` methods, give no value and are not
//! read.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::{Sign, Vec4};

use crate::typing::data_type::{DataType, ElementType, EnumType, VectorType};
use crate::typing::evaluator::{Context, Evaluated, Evaluator, SELF};
use crate::typing::value::Value;

/// A method of a string value (IEEE 1800-2017 §6.16.3 to §6.16.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StringMethod {
    Len,
    Getc,
    Toupper,
    Tolower,
    Compare,
    Icompare,
    Substr,
    Atoi,
    Atohex,
    Atooct,
    Atobin,
    Atoreal,
}

/// A method of an enum value (IEEE 1800-2017 §6.19.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnumMethod {
    First,
    Last,
    Next,
    Prev,
    Num,
    Name,
}

/// A built-in method of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    String(StringMethod),
    Enum(EnumMethod),
}

/// A formal argument of a method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Formal {
    Int,
    String,
}

impl Formal {
    fn data_type(self) -> DataType {
        match self {
            Formal::Int => DataType::int(),
            Formal::String => DataType::String,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Formal::Int => "an `int`",
            Formal::String => "a `string`",
        }
    }
}

impl StringMethod {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "len" => Self::Len,
            "getc" => Self::Getc,
            "toupper" => Self::Toupper,
            "tolower" => Self::Tolower,
            "compare" => Self::Compare,
            "icompare" => Self::Icompare,
            "substr" => Self::Substr,
            "atoi" => Self::Atoi,
            "atohex" => Self::Atohex,
            "atooct" => Self::Atooct,
            "atobin" => Self::Atobin,
            "atoreal" => Self::Atoreal,
            _ => return None,
        })
    }
}

impl EnumMethod {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "first" => Self::First,
            "last" => Self::Last,
            "next" => Self::Next,
            "prev" => Self::Prev,
            "num" => Self::Num,
            "name" => Self::Name,
            _ => return None,
        })
    }
}

/// Whether `name` is a method of a string that gives no value: `putc`
/// (IEEE 1800-2017 §6.16.4) or a method that writes its string into an
/// argument, `itoa`, `hextoa`, `octtoa`, `bintoa` and `realtoa` (§6.16.13).
/// It is not read, and is reported as unsupported where it is written.
pub(crate) fn unread_string_method(name: &str) -> bool {
    matches!(
        name,
        "putc" | "itoa" | "hextoa" | "octtoa" | "bintoa" | "realtoa"
    )
}

/// The method of a value of type `ty` that `name` writes, when it is one.
pub(crate) fn method_of(ty: &DataType, name: &str) -> Option<Method> {
    match ty {
        DataType::String => StringMethod::from_name(name).map(Method::String),
        DataType::Enum(_) => EnumMethod::from_name(name).map(Method::Enum),
        _ => None,
    }
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Method::String(StringMethod::Len) => "len",
            Method::String(StringMethod::Getc) => "getc",
            Method::String(StringMethod::Toupper) => "toupper",
            Method::String(StringMethod::Tolower) => "tolower",
            Method::String(StringMethod::Compare) => "compare",
            Method::String(StringMethod::Icompare) => "icompare",
            Method::String(StringMethod::Substr) => "substr",
            Method::String(StringMethod::Atoi) => "atoi",
            Method::String(StringMethod::Atohex) => "atohex",
            Method::String(StringMethod::Atooct) => "atooct",
            Method::String(StringMethod::Atobin) => "atobin",
            Method::String(StringMethod::Atoreal) => "atoreal",
            Method::Enum(EnumMethod::First) => "first",
            Method::Enum(EnumMethod::Last) => "last",
            Method::Enum(EnumMethod::Next) => "next",
            Method::Enum(EnumMethod::Prev) => "prev",
            Method::Enum(EnumMethod::Num) => "num",
            Method::Enum(EnumMethod::Name) => "name",
        }
    }

    /// What the method is called on, for the diagnostics.
    fn receiver(self) -> &'static str {
        match self {
            Method::String(_) => "a string",
            Method::Enum(_) => "an enum",
        }
    }

    /// The formal arguments, the optional ones last, and whether each may
    /// be left out (IEEE 1800-2017 §6.16.5, §6.16.8, §6.16.9, §6.16.10,
    /// §6.19.4).
    fn formals(self) -> &'static [(Formal, bool)] {
        match self {
            Method::String(StringMethod::Getc) => &[(Formal::Int, false)],
            Method::String(StringMethod::Compare | StringMethod::Icompare) => {
                &[(Formal::String, false), (Formal::Int, true)]
            }
            Method::String(StringMethod::Substr) => &[(Formal::Int, false); 2],
            Method::Enum(EnumMethod::Next | EnumMethod::Prev) => &[(Formal::Int, true)],
            _ => &[],
        }
    }

    /// The type of the result for a value of type `receiver` (§6.16.3 to
    /// §6.16.12; §6.19.4): `first`, `last`, `next` and `prev` give a value
    /// of the enum itself.
    fn result_type(self, receiver: &DataType) -> DataType {
        match self {
            Method::String(StringMethod::Getc) => {
                DataType::Vector(VectorType::scalar(ElementType::Byte))
            }
            Method::String(
                StringMethod::Toupper | StringMethod::Tolower | StringMethod::Substr,
            ) => DataType::String,
            Method::String(
                StringMethod::Atoi
                | StringMethod::Atohex
                | StringMethod::Atooct
                | StringMethod::Atobin,
            ) => DataType::integer(),
            Method::String(StringMethod::Atoreal) => DataType::real(),
            Method::Enum(EnumMethod::Num) => DataType::int(),
            Method::Enum(EnumMethod::Name) => DataType::String,
            Method::Enum(_) => receiver.clone(),
            Method::String(_) => DataType::int(),
        }
    }
}

impl Evaluator<'_> {
    /// A method of a value (IEEE 1800-2017 §6.16, §6.19.4): `receiver` is
    /// the value the method is called on and `name` where the method is
    /// written. `call` is the call, with its arguments, when the method is
    /// written with parentheses: a method of an enum may be written without
    /// them, and takes its default argument then; a method of a string is
    /// a function and is called.
    pub(crate) fn method_call(
        &mut self,
        receiver: Evaluated,
        method: Method,
        name: &SyntaxNode,
        call: Option<&ast::Call>,
        want: bool,
    ) -> Evaluated {
        let args = call.map_or_else(Vec::new, Self::arguments);
        let range = call.map_or_else(|| name.text_range(), |call| call.syntax().text_range());
        let what = method.name();
        if call.is_none() && matches!(method, Method::String(_)) {
            return self.error(
                name.text_range(),
                format!("`{what}` is a method of a string: call it with parentheses"),
            );
        }
        let formals = method.formals();
        let required = formals.iter().filter(|(_, optional)| !optional).count();
        if !(required..=formals.len()).contains(&args.len()) {
            let takes = match (required, formals.len()) {
                (_, 0) => "takes no arguments".to_owned(),
                (required, total) if required == total => {
                    format!(
                        "takes {required} argument{}",
                        if required == 1 { "" } else { "s" }
                    )
                }
                (required, total) => format!("takes {required} or {total} arguments"),
            };
            return self.error(
                range,
                format!(
                    "the `{what}` method of {} {takes}, not {}",
                    method.receiver(),
                    args.len()
                ),
            );
        }
        let mut values = Vec::with_capacity(args.len());
        for (argument, (formal, _)) in args.iter().zip(formals) {
            let Some(value) = self.method_argument(method, *formal, argument, want) else {
                return Self::poison();
            };
            values.push(value);
        }
        let ty = method.result_type(&receiver.ty);
        if !want {
            return Evaluated::new(ty, None);
        }
        let Some(value) = receiver.value else {
            return Evaluated::new(ty, None);
        };
        let result = match method {
            Method::String(string) => string_result(string, &text_of(&value), &values),
            Method::Enum(enumeration_method) => {
                let DataType::Enum(ty) = &receiver.ty else {
                    return Self::poison();
                };
                return self.enum_result(
                    &receiver.ty,
                    ty,
                    enumeration_method,
                    &value,
                    &values,
                    name,
                );
            }
        };
        Evaluated::new(ty, Some(result))
    }

    /// One argument of a method, read in the type of its formal argument
    /// and converted to it. `None` after a diagnostic; `Some(None)` when
    /// the argument has no value.
    fn method_argument(
        &mut self,
        method: Method,
        formal: Formal,
        argument: &ast::Arg,
        want: bool,
    ) -> Option<Option<Value>> {
        let ty = formal.data_type();
        let evaluated = self.argument(argument, Context::of_target(&ty), want);
        if evaluated.ty == DataType::Error {
            return None;
        }
        if evaluated.incompatible_assignment(&ty, want) {
            self.diags.error(
                argument.syntax().text_range(),
                format!(
                    "the argument of `{}` is a value of type `{}`, and the method takes {}",
                    method.name(),
                    evaluated.ty,
                    formal.name()
                ),
            );
            return None;
        }
        Some(evaluated.value.map(|value| value.convert_to(&ty)))
    }

    /// The result of a method of an enum value (IEEE 1800-2017 §6.19.4):
    /// `first`, `last`, `num` and `name` do not depend on where `value`
    /// stands; `next` and `prev` count the given number of names forward
    /// and backward from the name `value` writes, around at the end. A
    /// value the enum does not name has no name to count from.
    fn enum_result(
        &mut self,
        receiver: &DataType,
        enumeration: &EnumType,
        method: EnumMethod,
        value: &Value,
        args: &[Option<Value>],
        name: &SyntaxNode,
    ) -> Evaluated {
        let of_enum = |bits: Vec4| {
            Evaluated::new(receiver.clone(), Some(Value::Int(bits, enumeration.sign())))
        };
        let index = match value {
            Value::Int(bits, _) => enumeration
                .names
                .iter()
                .position(|member| &member.value == bits),
            _ => None,
        };
        match method {
            EnumMethod::Num => Evaluated::new(
                DataType::int(),
                Some(Value::int(
                    enumeration.names.len() as i128,
                    32,
                    Sign::Signed,
                )),
            ),
            EnumMethod::Name => Evaluated::new(
                DataType::String,
                Some(match index {
                    Some(index) => Value::string(&enumeration.names[index].name),
                    None => Value::Str(Vec::new()),
                }),
            ),
            EnumMethod::First => of_enum(enumeration.names[0].value.clone()),
            EnumMethod::Last => {
                of_enum(enumeration.names[enumeration.names.len() - 1].value.clone())
            }
            EnumMethod::Next | EnumMethod::Prev => {
                let Value::Int(bits, _) = value else {
                    return Self::poison();
                };
                if !bits.is_two_state() {
                    return of_enum(Vec4::unknown(enumeration.width()));
                }
                let Some(index) = index else {
                    return self.error(
                        name.text_range(),
                        format!(
                            "`{}` is not a name of `{receiver}`, so `{}` has no value to count from",
                            integer_text(bits),
                            Method::Enum(method).name()
                        ),
                    );
                };
                let count = enumeration.names.len() as i128;
                // One step when the call gives no number (§6.19.4).
                let steps = args
                    .first()
                    .and_then(Option::as_ref)
                    .map_or(1, |value| value.to_i128().unwrap_or(0));
                let offset = if method == EnumMethod::Prev {
                    -steps
                } else {
                    steps
                };
                let moved = (index as i128 + offset).rem_euclid(count);
                of_enum(enumeration.names[moved as usize].value.clone())
            }
        }
    }
}

/// The text of an integral value, for a diagnostic.
fn integer_text(bits: &Vec4) -> String {
    match bits.to_u128() {
        Some(number) => number.to_string(),
        None => "x".to_owned(),
    }
}

/// The bytes of a string value; an integral value assigned to a string is
/// its bytes (IEEE 1800-2017 §6.16).
fn text_of(value: &Value) -> Vec<u8> {
    match value {
        Value::Str(bytes) => bytes.clone(),
        other => match other.convert_to(&DataType::String) {
            Value::Str(bytes) => bytes,
            _ => Vec::new(),
        },
    }
}

/// The value of an argument read as an `int`.
fn int_of(args: &[Option<Value>]) -> i128 {
    args.iter()
        .flatten()
        .next()
        .and_then(|value| value.to_i128())
        .unwrap_or(0)
}

/// The result of a method of a string.
fn string_result(method: StringMethod, bytes: &[u8], args: &[Option<Value>]) -> Value {
    match method {
        StringMethod::Len => Value::int(bytes.len() as i128, 32, Sign::Signed),
        StringMethod::Getc => Value::int(i128::from(getc(bytes, int_of(args))), 8, Sign::Signed),
        StringMethod::Toupper => Value::Str(fold_case(bytes, true)),
        StringMethod::Tolower => Value::Str(fold_case(bytes, false)),
        StringMethod::Compare | StringMethod::Icompare => {
            let other = args
                .first()
                .and_then(Option::as_ref)
                .map(text_of)
                .unwrap_or_default();
            let len = args
                .get(1)
                .and_then(Option::as_ref)
                .and_then(Value::to_i128);
            let difference = compare(bytes, &other, len, method == StringMethod::Icompare);
            Value::int(i128::from(difference), 32, Sign::Signed)
        }
        StringMethod::Substr => Value::Str(substr(bytes, int_of(args), second_int(args))),
        StringMethod::Atoi | StringMethod::Atohex | StringMethod::Atooct | StringMethod::Atobin => {
            let base = match method {
                StringMethod::Atohex => 16,
                StringMethod::Atooct => 8,
                StringMethod::Atobin => 2,
                _ => 10,
            };
            Value::int(i128::from(atoi(bytes, base)), 32, Sign::Signed)
        }
        StringMethod::Atoreal => Value::Real(atoreal(bytes)),
    }
}

/// The second argument of a call, read as an `int`.
fn second_int(args: &[Option<Value>]) -> i128 {
    args.get(1)
        .and_then(Option::as_ref)
        .and_then(Value::to_i128)
        .unwrap_or(0)
}

/// The byte at `index` of a string (IEEE 1800-2017 §6.16.5): 0 when the
/// index is negative or past the end of the string.
fn getc(bytes: &[u8], index: i128) -> u8 {
    usize::try_from(index)
        .ok()
        .and_then(|index| bytes.get(index).copied())
        .unwrap_or(0)
}

/// A copy of the string with its ASCII letters in the other case (§6.16.6,
/// §6.16.7); the bytes that are not letters stay as they are.
fn fold_case(bytes: &[u8], upper: bool) -> Vec<u8> {
    bytes
        .iter()
        .map(|&byte| {
            if upper {
                byte.to_ascii_uppercase()
            } else {
                byte.to_ascii_lowercase()
            }
        })
        .collect()
}

/// The comparison of two strings (IEEE 1800-2017 §6.16.8, §6.16.9): at
/// the first byte that differs, the difference of the two, the byte of the
/// first less the byte of the second, a byte past the end of a string
/// being 0; 0 when no byte differs. The standard fixes the sign alone; the
/// size is this crate's, as the pinned Verilator's. Only the first `len`
/// bytes are compared when `len` is not negative, and none past a `len` of
/// 0.
fn compare(first: &[u8], second: &[u8], len: Option<i128>, fold: bool) -> i32 {
    let end = match len {
        Some(len) if len >= 0 => len as usize,
        _ => first.len().max(second.len()),
    };
    let at = |bytes: &[u8], index: usize| -> i32 {
        i32::from(bytes.get(index).copied().map_or(0, |byte| {
            if fold {
                byte.to_ascii_lowercase()
            } else {
                byte
            }
        }))
    };
    (0..end)
        .find_map(|index| {
            let difference = at(first, index) - at(second, index);
            (difference != 0).then_some(difference)
        })
        .unwrap_or(0)
}

/// The bytes from `first` through `last` of a string (IEEE 1800-2017
/// §6.16.10). An index that is negative or past the end of the string, or
/// a first past the last, gives the empty string.
fn substr(bytes: &[u8], first: i128, last: i128) -> Vec<u8> {
    match (usize::try_from(first), usize::try_from(last)) {
        (Ok(first), Ok(last)) if first <= last && last < bytes.len() => {
            bytes[first..=last].to_vec()
        }
        _ => Vec::new(),
    }
}

/// The integer a string writes in `base` (IEEE 1800-2017 §6.16.11): white
/// space, a sign, digits with `_` among them, up to the first byte that is
/// not one; a hexadecimal number may write `0x` before its digits. A
/// string that writes no number gives 0. The value is that of a 32-bit
/// `integer`, so a longer number keeps its low 32 bits.
fn atoi(bytes: &[u8], base: u32) -> i32 {
    let mut index = 0;
    while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
        index += 1;
    }
    let mut negative = false;
    if let Some(sign) = bytes.get(index).filter(|byte| matches!(byte, b'+' | b'-')) {
        negative = *sign == b'-';
        index += 1;
    }
    if base == 16
        && bytes.get(index) == Some(&b'0')
        && matches!(bytes.get(index + 1), Some(b'x' | b'X'))
    {
        index += 2;
    }
    let mut value = 0u32;
    while let Some(byte) = bytes.get(index) {
        if *byte == b'_' {
            index += 1;
            continue;
        }
        let Some(digit) = digit_of(*byte, base) else {
            break;
        };
        value = value.wrapping_mul(base).wrapping_add(digit);
        index += 1;
    }
    if negative {
        value.wrapping_neg() as i32
    } else {
        value as i32
    }
}

/// The value of a digit of `base`, or `None` for a byte that is not one.
fn digit_of(byte: u8, base: u32) -> Option<u32> {
    let digit = match byte {
        b'0'..=b'9' => u32::from(byte - b'0'),
        b'a'..=b'f' => u32::from(byte - b'a') + 10,
        b'A'..=b'F' => u32::from(byte - b'A') + 10,
        _ => return None,
    };
    (digit < base).then_some(digit)
}

/// The real a string writes (IEEE 1800-2017 §6.16.12): white space, a
/// sign, a mantissa of digits with a fractional part, and an exponent, up
/// to the first byte that is not part of the number. A string that writes
/// no number gives 0.
fn atoreal(bytes: &[u8]) -> f64 {
    let mut index = 0;
    while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
        index += 1;
    }
    let start = index;
    if bytes
        .get(index)
        .is_some_and(|byte| matches!(byte, b'+' | b'-'))
    {
        index += 1;
    }
    let mut digits = 0;
    let mut read_digits = |index: &mut usize| {
        while let Some(byte) = bytes.get(*index) {
            if *byte == b'_' || byte.is_ascii_digit() {
                digits += usize::from(byte.is_ascii_digit());
                *index += 1;
            } else {
                break;
            }
        }
    };
    read_digits(&mut index);
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        read_digits(&mut index);
    }
    if digits == 0 {
        return 0.0;
    }
    if bytes
        .get(index)
        .is_some_and(|byte| matches!(byte, b'e' | b'E'))
    {
        let mut exponent = index + 1;
        if bytes
            .get(exponent)
            .is_some_and(|byte| matches!(byte, b'+' | b'-'))
        {
            exponent += 1;
        }
        let digits_start = exponent;
        while bytes
            .get(exponent)
            .is_some_and(|byte| byte.is_ascii_digit())
        {
            exponent += 1;
        }
        if exponent > digits_start {
            index = exponent;
        }
    }
    let text: String = bytes[start..index]
        .iter()
        .filter(|byte| **byte != b'_')
        .map(|byte| char::from(*byte))
        .collect();
    text.parse().unwrap_or(0.0)
}

/// A call of a method on a value: the last name of the callee writes the
/// method, and what precedes it in the callee names the value (IEEE
/// 1800-2017 §6.16, §6.19.4). `Some` is the result, or the error of a
/// receiver that was reported; `None` when the callee does not call a
/// method of a string or an enum value, as `cfg.f()` on a struct `cfg`
/// does not.
impl Evaluator<'_> {
    pub(crate) fn method_call_on(
        &mut self,
        callee: &ast::PathExpr,
        call: &ast::Call,
        want: bool,
    ) -> Option<Evaluated> {
        let node = callee.syntax();
        let names: Vec<SyntaxNode> = node
            .children()
            .filter(|child| child.kind() == SyntaxKind::PATH_NAME)
            .collect();
        let [.., method] = names.as_slice() else {
            return None;
        };
        // The method is the last name of the callee: nothing follows it.
        let last = node
            .children_with_tokens()
            .filter(|element| !element.is_trivia())
            .last()
            .and_then(|element| element.into_node());
        if names.len() < 2 || last.as_ref() != Some(method) {
            return None;
        }
        let receiver = self.path_before(callee, SELF, want, Some(method));
        if receiver.ty == DataType::Error {
            return Some(Self::poison());
        }
        if !matches!(receiver.ty, DataType::String | DataType::Enum(_)) {
            return None;
        }
        let text = method.first_token_text().unwrap_or_default();
        if receiver.ty == DataType::String && unread_string_method(text) {
            return Some(self.unsupported(
                method.text_range(),
                format!("the `{text}` method of a string"),
            ));
        }
        Some(match method_of(&receiver.ty, text) {
            Some(found) => self.method_call(receiver, found, method, Some(call), want),
            None => self.error(
                method.text_range(),
                format!(
                    "`{text}` is not a method of a value of type `{}`",
                    receiver.ty
                ),
            ),
        })
    }

    /// A method of a value of type `ty` named where a member would be,
    /// without parentheses (IEEE 1800-2017 §6.19.4 lets the methods of an
    /// enum be written so): `e.next`, `e.num`, `e.name`.
    pub(crate) fn named_method(
        &mut self,
        ty: &DataType,
        value: Option<Value>,
        name: &SyntaxNode,
        want: bool,
    ) -> Evaluated {
        let text = name.first_token_text().unwrap_or_default();
        if *ty == DataType::String && unread_string_method(text) {
            return self.unsupported(
                name.text_range(),
                format!("the `{text}` method of a string"),
            );
        }
        let Some(found) = method_of(ty, text) else {
            return self.error(
                name.text_range(),
                format!("a value of type `{ty}` has no method `{text}`"),
            );
        };
        self.method_call(Evaluated::new(ty.clone(), value), found, name, None, want)
    }
}
