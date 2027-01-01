//! The types a subroutine header writes, compared as matching types
//! (IEEE 1800 §6.22.1) for the prototypes of §8.20 and §8.24.
//!
//! A dimension is evaluated where its bounds and index types can be read
//! from literals, typedefs, local parameters and the parameters of a
//! package or of the compilation unit.

use super::*;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, Range, RealType, VectorType,
};
use crate::typing::Evaluator;
use iapyx_value::Sign;
use std::cell::OnceCell;

/// A type as written, and what it is matched by.
#[derive(Clone)]
pub(super) struct Written {
    data: DataType,
    text: String,
    /// Whether the text names a type or constant that needs resolving.
    named: bool,
}

impl Written {
    pub(super) fn matches(&self, other: &Self) -> bool {
        self.data.matches_type(&other.data)
    }

    /// Show the resolved type alongside any names. The same spelling in
    /// two headers can refer to different declarations.
    pub(super) fn shown(&self) -> String {
        if !self.named {
            return format!("`{}`", self.text);
        }
        let read = match &self.data {
            DataType::Array(array) => {
                let (dimensions, element) = array.shape();
                let dimensions: String = dimensions.map(ToString::to_string).collect();
                format!("{element}{dimensions}")
            }
            data => data.to_string(),
        };
        format!("`{}` (read as `{read}`)", self.text)
    }
}

/// The identifiers in a type or dimension.
fn names(node: &SyntaxNode) -> impl Iterator<Item = iapyx_syntax::SyntaxToken> + '_ {
    node.descendant_tokens()
        .filter(|token| matches!(token.kind(), IDENT | ESCAPED_IDENT))
}

/// A subroutine whose header is compared, and the scopes the names of the
/// header are read in (§8.20, §8.24): the arguments in the class, and the
/// type before the name in the class or, for a declaration outside the
/// class, where that is written.
pub(super) struct Subroutine<'a> {
    builder: &'a Builder,
    constants: &'a specialization::ConstantBindings,
    file: FileId,
    node: &'a SyntaxNode,
    arguments: ScopeId,
    result: ScopeId,
    /// The names the subroutine declares, its arguments and what its body
    /// declares, and whether the body imports a package, which may give the
    /// subroutine any name. Read on the first use of a name in a type.
    own: OnceCell<(BTreeSet<String>, bool)>,
}

impl<'a> Subroutine<'a> {
    pub(super) fn new(
        builder: &'a Builder,
        constants: &'a specialization::ConstantBindings,
        file: FileId,
        node: &'a SyntaxNode,
        arguments: ScopeId,
        result: ScopeId,
    ) -> Self {
        Self {
            builder,
            constants,
            file,
            node,
            arguments,
            result,
            own: OnceCell::new(),
        }
    }

    pub(super) fn node(&self) -> &'a SyntaxNode {
        self.node
    }

    /// Whether the subroutine may declare `name` itself. A bound that reads
    /// such a name is not compared: the name is an argument, which is no
    /// constant, or a declaration of the body, which is read after the
    /// header is compared.
    fn declares(&self, name: &str) -> bool {
        let (own, imports) = self.own.get_or_init(|| {
            let mut own = BTreeSet::new();
            let mut imports = false;
            for node in self.node.descendants() {
                // A NAME inside a type path is a use, not a declaration.
                if node.kind() == PATH_NAME {
                    continue;
                }
                imports |= node.kind() == IMPORT_DECL;
                for declared in node.child_nodes(NAME) {
                    own.extend(
                        names(&declared).map(|token| identifier_key(token.text()).to_owned()),
                    );
                }
            }
            (own, imports)
        });
        *imports || own.contains(name)
    }
}

/// Read a type or dimension of `subroutine` in its declaration scope,
/// respecting the order of declarations and imports (§6.5, §26.3). An incomplete
/// evaluation cannot establish a mismatch.
fn in_header<T>(
    subroutine: &Subroutine<'_>,
    scope: ScopeId,
    node: &SyntaxNode,
    read: impl FnOnce(&mut Evaluator<'_>, &SyntaxNode) -> Option<T>,
) -> Option<T> {
    if names(node).any(|token| subroutine.declares(identifier_key(token.text()))) {
        return None;
    }
    let used = Use::at(subroutine.file, node);
    subroutine
        .builder
        .constant_in(subroutine.constants, scope, used, |evaluator| {
            read(evaluator, node)
        })
}

fn unpacked(subroutine: &Subroutine<'_>, node: &SyntaxNode) -> Option<ArrayDimension> {
    // A queue's bound is not part of its type (§7.10), even when the bound
    // needs a name from the declaring scope.
    if ast::UnpackedDimension::from_syntax(node.clone()).is_queue() {
        return Some(ArrayDimension::Queue { bound: None });
    }
    in_header(subroutine, subroutine.arguments, node, |evaluator, node| {
        evaluator.array_dimension(node)
    })
}

/// What a header writes where a data type may stand.
pub(super) enum Header {
    /// No type, signing or dimension.
    Omitted,
    /// One that cannot be compared.
    Unread,
    Read(Written),
}

/// The data type among the children of `node`, up to the name it declares,
/// its names read in `scope`. `implicit` reads a signing or a dimension
/// without a keyword as `logic`, and nothing at all as `logic` too.
fn data_type(
    subroutine: &Subroutine<'_>,
    scope: ScopeId,
    node: &SyntaxNode,
    implicit: bool,
) -> Header {
    let mut keyword = None;
    let mut signed = None;
    let mut packed = Vec::new();
    let mut text = Vec::new();
    let mut unread = false;
    let mut named = false;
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
                // A typedef can supply the element, the index type or the
                // entire array (§6.18). Read any packed ranges on its use
                // here, before adding the dimensions after the port name.
                DATA_TYPE if child.child_node(PATH_EXPR).is_some() => {
                    let Some(data) = in_header(subroutine, scope, &child, |evaluator, node| {
                        evaluator.type_in(node)
                    }) else {
                        return Header::Unread;
                    };
                    return Header::Read(Written {
                        data,
                        text: child.text().to_string(),
                        named: true,
                    });
                }
                SIGNING => {
                    signed = child.first_token().map(|token| token.kind() == KW_signed);
                    text.push(child.text().to_string());
                }
                DIMENSION => {
                    let range = in_header(subroutine, scope, &child, |evaluator, node| {
                        evaluator.fixed_range(node, true)
                    });
                    match range {
                        Some(range) => packed.push(range),
                        None => unread = true,
                    }
                    named |= names(&child).next().is_some();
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
        named,
    })
}

/// The return type of a function declaration or prototype. An omitted one is
/// `logic` (§13.4.1).
pub(super) fn return_type(function: &Subroutine<'_>) -> Option<Written> {
    if function.node.kind() != FUNCTION_DECL {
        return None;
    }
    match data_type(function, function.result, function.node, true) {
        Header::Read(written) => Some(written),
        _ => None,
    }
}

/// The data type of the port, before its unpacked dimensions.
pub(super) fn port_type(subroutine: &Subroutine<'_>, port: &SyntaxNode) -> Header {
    data_type(subroutine, subroutine.arguments, port, false)
}

/// The type of a port with the unpacked dimensions written after its name.
pub(super) fn with_dimensions(
    subroutine: &Subroutine<'_>,
    data: &Written,
    port: &SyntaxNode,
) -> Option<Written> {
    let mut dims = Vec::new();
    let mut text = data.text.clone();
    let mut named = data.named;
    for item in port.child_nodes(DECL_ITEM) {
        for dimension in item.child_nodes(UNPACKED_DIMENSION) {
            dims.push(unpacked(subroutine, &dimension)?);
            named |= names(&dimension).next().is_some();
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
    Some(Written { data, text, named })
}

/// The type a port that writes none has when nothing is inherited (§13.3).
pub(super) fn default_port_type(subroutine: &Subroutine<'_>, port: &SyntaxNode) -> Header {
    data_type(subroutine, subroutine.arguments, port, true)
}
