//! The built-in types a subroutine header writes, compared as matching types
//! (IEEE 1800 §6.22.1) for the prototypes of §8.20 and §8.24.
//!
//! Only what the header spells out is read: the built-in types, with integer
//! literals as bounds. A type that needs name resolution or constant
//! evaluation has no reading here, and nothing is compared with it.

use super::*;
use iapyx_syntax::SyntaxKind;

/// A type as written, and what it is matched by.
#[derive(Clone)]
pub(super) struct Written {
    data: Data,
    unpacked: Vec<Unpacked>,
    text: String,
}

impl Written {
    pub(super) fn matches(&self, other: &Self) -> bool {
        self.data == other.data && self.unpacked == other.unpacked
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Clone, PartialEq)]
enum Data {
    /// An integral type. A type of a predefined width matches the vector of
    /// that width, state and signedness (§6.22.1 e).
    Integral {
        four_state: bool,
        signed: bool,
        packed: Vec<(u64, u64)>,
    },
    Other(SyntaxKind),
}

#[derive(Clone, PartialEq)]
enum Unpacked {
    Fixed(u64, u64),
    Dynamic,
    Queue,
}

/// The bounds `[l:r]`, or the size `[n]`, written as integer literals.
fn bounds(dimension: &SyntaxNode) -> Option<(u64, u64)> {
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
            SyntaxElement::Node(expression) => {
                let mut tokens = expression
                    .descendant_tokens()
                    .filter(|token| !token.is_trivia());
                let token = tokens.next()?;
                if tokens.next().is_some() || token.kind() != INT_NUMBER {
                    return None;
                }
                let digits = expression.text_at(token.text_range()).replace('_', "");
                numbers.push(digits.parse::<u64>().ok()?);
            }
        }
    }
    match numbers[..] {
        [left, right] if range => Some((left, right)),
        [size] if !range => Some((0, size.checked_sub(1)?)),
        _ => None,
    }
}

fn unpacked(dimension: &SyntaxNode) -> Option<Unpacked> {
    let inside: Vec<SyntaxKind> = dimension
        .children_with_tokens()
        .filter(|element| !element.is_trivia())
        .map(|element| element.kind())
        .collect();
    match inside[..] {
        [LBRACKET, RBRACKET] => Some(Unpacked::Dynamic),
        [LBRACKET, DOLLAR, RBRACKET] => Some(Unpacked::Queue),
        _ => bounds(dimension).map(|(left, right)| Unpacked::Fixed(left, right)),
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
            SyntaxElement::Token(token) if token.kind().is_data_type_keyword() => {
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
    let integral = |four_state, default_signed, width: Option<u64>, packed: Vec<(u64, u64)>| {
        let packed = match width {
            Some(width) => vec![(width - 1, 0)],
            None => packed,
        };
        Data::Integral {
            four_state,
            signed: signed.unwrap_or(default_signed),
            packed,
        }
    };
    let data = match keyword {
        None | Some(KW_logic | KW_reg) => integral(true, false, None, packed),
        Some(KW_bit) => integral(false, false, None, packed),
        // A packed dimension on any other type is not read here.
        Some(_) if !packed.is_empty() => return Header::Unread,
        Some(KW_byte) => integral(false, true, Some(8), packed),
        Some(KW_shortint) => integral(false, true, Some(16), packed),
        Some(KW_int) => integral(false, true, Some(32), packed),
        Some(KW_longint) => integral(false, true, Some(64), packed),
        Some(KW_integer) => integral(true, true, Some(32), packed),
        Some(KW_time) => integral(true, false, Some(64), packed),
        // `realtime` is a synonym of `real` (§6.12).
        Some(KW_real | KW_realtime) => Data::Other(KW_real),
        Some(kind) => Data::Other(kind),
    };
    Header::Read(Written {
        data,
        unpacked: Vec::new(),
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
    let mut written = data.clone();
    for item in port.child_nodes(DECL_ITEM) {
        for dimension in item.child_nodes(UNPACKED_DIMENSION) {
            written.unpacked.push(unpacked(&dimension)?);
            written.text.push_str(dimension.text());
        }
    }
    Some(written)
}

/// The type a port that writes none has when nothing is inherited (§13.3).
pub(super) fn default_port_type(port: &SyntaxNode) -> Header {
    data_type(port, true)
}
