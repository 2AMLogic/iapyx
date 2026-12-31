//! The built-in types a subroutine header writes, compared as matching types
//! (IEEE 1800 §6.22.1) for the prototypes of §8.20 and §8.24.
//!
//! Only what the header spells out is read: the built-in types, with integer
//! literals, plain or based, as bounds. A type that needs name resolution or constant
//! evaluation has no reading here, and nothing is compared with it.

use super::*;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, Range, RealType, VectorType,
};
use crate::typing::literal;
use iapyx_syntax::SyntaxKind;
use iapyx_value::Sign;

/// A type as written, and what it is matched by.
#[derive(Clone)]
pub(super) struct Written {
    data: DataType,
    text: String,
}

impl Written {
    pub(super) fn matches(&self, other: &Self) -> bool {
        self.data.matches_type(&other.data)
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }
}

/// The value of a bound written as one integer literal, with no x or z.
fn literal_value(expression: SyntaxNode) -> Option<i128> {
    let Some(ast::ExprKind::Number(number)) = ast::expr_kind(expression) else {
        return None;
    };
    if let Some(wide) = literal::decimal_index(number.syntax()) {
        return Some(wide.into());
    }
    let number = literal::integral_number(&number).ok()?;
    if !number.value.is_two_state() {
        return None;
    }
    let bits = number.value.resized(128, number.sign).to_u128()?;
    Some(bits as i128)
}

/// The bounds `[l:r]`, or the size `[n]`, written as integer literals.
fn bounds(dimension: &SyntaxNode) -> Option<Range> {
    let mut numbers = Vec::new();
    let mut range = false;
    for element in dimension.children_with_tokens() {
        match element {
            element if element.is_trivia() => {}
            SyntaxElement::Token(token) => match token.kind() {
                LBRACKET | RBRACKET => {}
                COLON => range = true,
                _ => return None,
            },
            SyntaxElement::Node(expression) => numbers.push(literal_value(expression)?),
        }
    }
    match numbers[..] {
        [left, right] if range => Some(Range::new(left, right)),
        [size] if !range && size > 0 => Some(Range::new(0, size - 1)),
        _ => None,
    }
}

fn unpacked(dimension: &SyntaxNode) -> Option<ArrayDimension> {
    let inside: Vec<SyntaxKind> = dimension
        .children_with_tokens()
        .filter(|element| !element.is_trivia())
        .map(|element| element.kind())
        .collect();
    match inside[..] {
        [LBRACKET, RBRACKET] => Some(ArrayDimension::Dynamic),
        // The bound of a queue is no part of its type (§7.10).
        [LBRACKET, DOLLAR, RBRACKET] | [LBRACKET, DOLLAR, COLON, _, RBRACKET] => {
            Some(ArrayDimension::Queue { bound: None })
        }
        _ => bounds(dimension).map(ArrayDimension::Fixed),
    }
}

/// What a header writes where a data type may stand.
pub(super) enum Header {
    /// No type, signing or dimension.
    Omitted,
    /// One that cannot be compared.
    Unread,
    Read(Written),
}

/// The data type among the children of `node`, up to the name it declares.
/// `implicit` reads a signing or a dimension without a keyword as `logic`,
/// and nothing at all as `logic` too.
fn data_type(node: &SyntaxNode, implicit: bool) -> Header {
    let mut keyword = None;
    let mut signed = None;
    let mut packed = Vec::new();
    let mut text = Vec::new();
    let mut unread = false;
    for element in node.children_with_tokens() {
        if element.is_trivia() {
            continue;
        }
        match element {
            SyntaxElement::Token(token)
                if token.kind().is_data_type_keyword()
                    || matches!(token.kind(), KW_void | KW_event) =>
            {
                unread |= keyword.replace(token.kind()).is_some();
                text.push(node.text_at(token.text_range()).to_owned());
            }
            SyntaxElement::Node(child) => match child.kind() {
                NAME | DECL_ITEM => break,
                ATTRIBUTE => {}
                SIGNING => {
                    signed = child.first_token().map(|token| token.kind() == KW_signed);
                    text.push(child.text().to_string());
                }
                DIMENSION => {
                    match bounds(&child) {
                        Some(range) => packed.push(range),
                        None => unread = true,
                    }
                    text.push(child.text().to_string());
                }
                _ => unread = true,
            },
            SyntaxElement::Token(_) => {}
        }
    }
    let omitted = keyword.is_none() && signed.is_none() && packed.is_empty();
    if unread {
        return Header::Unread;
    }
    if omitted && !implicit {
        return Header::Omitted;
    }
    let vector = |element: ElementType, dims: Vec<Range>| {
        let mut vector = VectorType::scalar(element);
        vector.sign = signed.map_or(vector.sign, |signed| {
            if signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            }
        });
        vector.dims = dims;
        DataType::Vector(vector)
    };
    let element = match keyword {
        None => Some(ElementType::Logic),
        Some(_) => ElementType::from_keyword(text.first().map_or("", String::as_str)),
    };
    let data = match (element, keyword) {
        (Some(element @ (ElementType::Bit | ElementType::Logic)), _) => vector(element, packed),
        // A packed dimension on any other type is not read here.
        _ if !packed.is_empty() => return Header::Unread,
        (Some(element), _) => vector(element, packed),
        (None, Some(KW_real)) => DataType::Real(RealType::Real),
        (None, Some(KW_realtime)) => DataType::Real(RealType::Realtime),
        (None, Some(KW_shortreal)) => DataType::Real(RealType::Shortreal),
        (None, Some(KW_string)) => DataType::String,
        (None, Some(KW_chandle)) => DataType::Chandle,
        (None, Some(KW_event)) => DataType::Event,
        (None, Some(KW_void)) => DataType::Void,
        (None, _) => return Header::Unread,
    };
    Header::Read(Written {
        data,
        text: if omitted {
            "logic".to_owned()
        } else {
            text.join(" ")
        },
    })
}

/// The return type of a function declaration or prototype. An omitted one is
/// `logic` (§13.4.1).
pub(super) fn return_type(function: &SyntaxNode) -> Option<Written> {
    if function.kind() != FUNCTION_DECL {
        return None;
    }
    match data_type(function, true) {
        Header::Read(written) => Some(written),
        _ => None,
    }
}

/// The data type of the port, before its unpacked dimensions.
pub(super) fn port_type(port: &SyntaxNode) -> Header {
    data_type(port, false)
}

/// The type of a port with the unpacked dimensions written after its name.
pub(super) fn with_dimensions(data: &Written, port: &SyntaxNode) -> Option<Written> {
    let mut dims = Vec::new();
    let mut text = data.text.clone();
    for item in port.child_nodes(DECL_ITEM) {
        for dimension in item.child_nodes(UNPACKED_DIMENSION) {
            dims.push(unpacked(&dimension)?);
            text.push_str(dimension.text());
        }
    }
    let data = if dims.is_empty() {
        data.data.clone()
    } else {
        DataType::Array(ArrayType {
            element: Box::new(data.data.clone()),
            dims,
        })
    };
    Some(Written { data, text })
}

/// The type a port that writes none has when nothing is inherited (§13.3).
pub(super) fn default_port_type(port: &SyntaxNode) -> Header {
    data_type(port, true)
}
