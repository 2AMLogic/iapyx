//! The built-in types a subroutine header writes, compared as matching types
//! (IEEE 1800 §6.22.1) for the prototypes of §8.20 and §8.24.
//!
//! Dimensions are evaluated when their types and bounds can be determined
//! from the header alone. Other types wait for their declaration scope.

use super::*;
use crate::design::TimeScale;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, Range, RealType, VectorType,
};
use crate::typing::{Binding, Diagnostics, Evaluator, Resolver};
use iapyx_value::Sign;
use std::cell::Cell;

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

/// The scope a header is read in: no names, and a record of whether the
/// reading asked for the scale of time, which only the declaring scope has.
#[derive(Default)]
struct HeaderScope {
    time_scale_read: Cell<bool>,
}

impl Resolver for HeaderScope {
    fn lookup(&self, _path: &[&str]) -> Option<Binding> {
        None
    }

    fn time_scale(&self) -> TimeScale {
        self.time_scale_read.set(true);
        TimeScale::DEFAULT
    }
}

/// Read a dimension without assuming values for names or a time scale for
/// the declaring scope. An incomplete evaluation cannot establish a mismatch.
fn dimension<T>(
    node: &SyntaxNode,
    read: impl FnOnce(&mut Evaluator<'_>, &SyntaxNode) -> Option<T>,
) -> Option<T> {
    let scope = HeaderScope::default();
    let mut diagnostics = Diagnostics::new();
    let value = read(&mut Evaluator::new(&scope, &mut diagnostics), node);
    value.filter(|_| diagnostics.is_empty() && !scope.time_scale_read.get())
}

fn unpacked(node: &SyntaxNode) -> Option<ArrayDimension> {
    // A queue's bound is not part of its type (§7.10), even when the bound
    // needs a name from the declaring scope.
    if ast::UnpackedDimension::from_syntax(node.clone()).is_queue() {
        return Some(ArrayDimension::Queue { bound: None });
    }
    dimension(node, |evaluator, node| evaluator.array_dimension(node))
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
                    match dimension(&child, |evaluator, node| evaluator.fixed_range(node, true)) {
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
