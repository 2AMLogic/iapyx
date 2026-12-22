//! Constant parameters of elaboration: what a declaration says about a
//! parameter, and the value a parameter takes in one instance (IEEE 1364-2005
//! §12.2.1, §12.2.2; IEEE 1800 §6.20.2, §6.20.3, §23.10.2).

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;
use iapyx_value::{Sign, Vec4};

use super::hierarchy::const_fn;
use super::hierarchy::MAX_ELEMENTS;
use super::value::Value;
use crate::design::{Dim, Element, Type};
use crate::typing::data_type::DataType;

/// The scope a parameter's type and value are read in. A constant
/// expression of it is read whole by the typing layer's evaluator over the
/// scope (`super::hierarchy::const_fn`), and the scope reports what the
/// read reports, in the words of its stage.
pub(crate) trait Expressions {
    /// Reads a constant expression on its own, or in the type of `target`,
    /// the parameter it initializes, converted to it as an assignment
    /// converts it (IEEE 1800-2017 §6.20.2).
    fn expression(&mut self, node: &SyntaxNode, target: Option<&DataType>) -> Read;

    /// Reads a constant expression in a context of `width` bits: the value
    /// a typed parameter takes from its initializer (§11.8.2).
    fn expression_in_width(&mut self, node: &SyntaxNode, width: Option<u32>) -> Read;

    /// The value a parameter or a loop index of this scope denotes, when the
    /// name is one. Reports nothing, so a name that is not one may still be
    /// read another way: as the data type a type parameter names (IEEE 1800
    /// §6.20.3), or as the size of a size cast (§6.24.1).
    fn lookup(&mut self, name: &str) -> Option<Value>;

    /// Reports an error of the design at `node`.
    fn report(&mut self, node: &SyntaxNode, message: String);

    /// Reports a parameter of a type this stage does not read.
    fn unsupported_type(&mut self, node: &SyntaxNode, what: &str);
}

/// A constant expression as the scope it stands in read it: its value, and
/// whether a two-state type gives the expression (IEEE 1800-2017 §6.11.2),
/// what a parameter with no written type reads of its value (IEEE
/// 1364-2005 §3.11; IEEE 1800-2017 §6.20.2).
#[derive(Clone, Debug)]
pub(crate) struct Read {
    pub value: Value,
    pub two_state: bool,
}

/// The type a parameter declaration gives its values.
#[derive(Clone, Debug)]
pub enum ParamType {
    /// The type of the expression that gives the value (IEEE 1364-2005
    /// §12.2.2).
    Inferred,
    /// A range, `[msb:lsb]`, with its signing.
    Range {
        msb: SyntaxNode,
        lsb: SyntaxNode,
        signed: bool,
        /// The range follows a two-state keyword, `bit [3:0]`: an `x` or `z`
        /// bit of the value becomes 0 (IEEE 1800 §6.11.2).
        two_state: bool,
    },
    /// An integer type keyword: `integer`, `time`, `int`, `logic` and the
    /// rest of IEEE 1800 §6.3, as the element it names, with the `signed`
    /// or `unsigned` that follows it, which overrides the element's own
    /// signing.
    Integer {
        element: Element,
        sign: Option<Sign>,
    },
    /// Only `signed` or `unsigned`: the value keeps its width and takes this
    /// signing (IEEE 1364-2005 §12.2.2).
    Signing(Sign),
    Real(Element),
    /// `string` (IEEE 1800 §6.16).
    String,
    /// A type parameter, whose value is a data type (IEEE 1800 §6.20.3).
    Type,
    /// An unpacked array of the element type, with its dimensions as
    /// written, the first first (IEEE 1800 §6.20.2, §6.7).
    Array {
        element: Box<ParamType>,
        dims: Vec<SyntaxNode>,
    },
    /// A data type that is one name: a type parameter of the scope, whose
    /// type the parameter takes.
    Named {
        data_type: SyntaxNode,
    },
    /// A type this stage does not elaborate yet; the text names it.
    Unsupported(&'static str),
}

/// One parameter as its declaration says (A.2.1 `param_assignment`).
#[derive(Clone, Debug)]
pub struct Declared {
    pub name: String,
    /// A `localparam`, which no override may change (IEEE 1364-2005 §12.2.2).
    pub local: bool,
    /// Declared in the module header's `#( ... )`, where an instantiation
    /// may override it by position.
    pub header: bool,
    pub ty: ParamType,
    /// The `PARAM_ASSIGN` node: the name and the default.
    pub decl: SyntaxNode,
    /// The default expression or data type, when there is one.
    pub default: Option<SyntaxNode>,
    /// A specparam a specify block declares: no order binds its references
    /// (IEEE 1800-2017 §6.20.5 asks for the declaration first only of one
    /// outside a specify block).
    pub in_specify: bool,
}

pub(in crate::elab) fn recursive_reference(name: &str) -> String {
    format!("`{name}` is defined in terms of itself: a recursive parameter reference")
}

/// Every parameter of one `parameter` or `localparam` declaration.
pub fn collect(decl: &iapyx_syntax::ast::ParamDecl, header: bool) -> Vec<Declared> {
    let mut declared = Vec::new();
    let node = decl.syntax();
    let lists = if header {
        node.child_nodes(PARAM_DECL).collect::<Vec<_>>()
    } else {
        vec![node.clone()]
    };
    let mut local = false;
    let mut ty = ParamType::Inferred;
    for list in lists {
        // The parser gives each header entry its own PARAM_DECL. An entry
        // with only an assignment continues the preceding declaration.
        let starts_declaration = list.children_with_tokens().any(|element| {
            !element.is_trivia() && !matches!(element.kind(), ATTRIBUTE | PARAM_ASSIGN)
        });
        if !header || starts_declaration {
            local = list
                .children_with_tokens()
                .any(|element| element.kind() == KW_localparam);
            ty = declared_type(&list);
        }
        for assign in list.child_nodes(PARAM_ASSIGN) {
            declared.push(from_assign(assign, local, header, &ty));
        }
    }
    declared
}

fn from_assign(assign: SyntaxNode, local: bool, header: bool, declared: &ParamType) -> Declared {
    let parsed = iapyx_syntax::ast::ParamAssign::from_syntax(assign.clone());
    let name = super::simple_name(parsed.name().unwrap_or_default());
    let value = parsed.value();
    let dims = assign.child_nodes(UNPACKED_DIMENSION).collect::<Vec<_>>();
    let ty = if !dims.is_empty() && !matches!(declared, ParamType::Type) {
        // In an unpacked array, implicit elements are scalar logic even when
        // a signing is written. Scalar parameters can infer the RHS width.
        let element = match declared {
            ParamType::Inferred => ParamType::Integer {
                element: Element::Logic,
                sign: None,
            },
            ParamType::Signing(sign) => ParamType::Integer {
                element: Element::Logic,
                sign: Some(*sign),
            },
            ty => ty.clone(),
        };
        ParamType::Array {
            element: Box::new(element),
            dims,
        }
    } else {
        declared.clone()
    };
    Declared {
        name,
        local,
        header,
        ty,
        decl: assign,
        default: value,
        in_specify: false,
    }
}

/// Every specparam of one `specparam` declaration (IEEE 1364-2005 §3.12;
/// IEEE 1800 §6.20.5). A range written before the names gives every value
/// its type; without one a value takes the type of its expression. The
/// pulse limits of a `PATHPULSE$` specparam are left to be reported where
/// they stand.
pub fn collect_specparam(decl: &ast::SpecparamDecl, in_specify: bool) -> Vec<Declared> {
    let node = decl.syntax();
    let ty = if node.child_node(DIMENSION).is_some() {
        declared_type(node)
    } else {
        ParamType::Inferred
    };
    decl.assignments()
        .filter(|assign| !assign.is_pulse_limit())
        .filter_map(|assign| {
            // An assignment without a name is a syntax error, already reported.
            let name = assign.name()?;
            Some(Declared {
                name: super::simple_name(name),
                local: true,
                header: false,
                ty: ty.clone(),
                decl: assign.syntax().clone(),
                default: assign.value(),
                in_specify,
            })
        })
        .collect()
}

/// Whether a data type is one identifier, with no dimension and no select.
fn is_one_name(data_type: &SyntaxNode) -> bool {
    let Some(path) = data_type.child_node(PATH_EXPR) else {
        return false;
    };
    path.child_nodes(PATH_NAME).count() == 1
        && path.child_nodes(SELECT).next().is_none()
        && data_type.child_nodes(DIMENSION).next().is_none()
}

/// The type the declaration before the assignments names.
fn declared_type(list: &SyntaxNode) -> ParamType {
    let decl = iapyx_syntax::ast::ParamDecl::from_syntax(list.clone());
    if decl.is_type() {
        return ParamType::Type;
    }
    // A `signed` or `unsigned` written in the declaration, before the names.
    let explicit = list
        .descendant_tokens()
        .take_while(|token| token.kind() != EQ)
        .find_map(|token| match token.kind() {
            KW_signed => Some(Sign::Signed),
            KW_unsigned => Some(Sign::Unsigned),
            _ => None,
        });
    // The element the type keyword before the names names. An integer
    // element gives the parameter its bits, its signing and its state.
    let element = list
        .children_with_tokens()
        .take_while(|element| element.kind() != PARAM_ASSIGN)
        .filter_map(iapyx_syntax::SyntaxElement::into_token)
        .find_map(|token| crate::elab::element_of(token.kind()));
    let integer = element.filter(|element| element.bits().is_some());
    let typed = list.child_node(DATA_TYPE);
    // A type that is one name is read when the parameter is resolved: it
    // names a type parameter of the scope, or it is reported as a type this
    // stage does not resolve.
    if let Some(named) = typed.as_ref().filter(|node| is_one_name(node)) {
        if explicit.is_some() {
            return ParamType::Unsupported("a parameter of a named type with a signing");
        }
        if list.child_nodes(DIMENSION).next().is_some() {
            return ParamType::Unsupported("a parameter of a named type with a range");
        }
        return ParamType::Named {
            data_type: named.clone(),
        };
    }
    // A typedef or class-scoped name is not an inferred type: its width and
    // sign come from the declaration it names, which is not resolved yet.
    if typed
        .as_ref()
        .is_some_and(|node| node.child_node(PATH_EXPR).is_some())
    {
        return ParamType::Unsupported("a parameter of a named type");
    }
    // An inline packed `struct`, `union` or `enum` fixes the width of the
    // value just as a named type does, and the declaration it sits in is not
    // resolved yet either.
    if typed.as_ref().is_some_and(|node| {
        [STRUCT_DECL, UNION_DECL, ENUM_DECL]
            .into_iter()
            .any(|kind| node.child_node(kind).is_some())
    }) {
        return ParamType::Unsupported("a parameter of an inline struct, union or enum type");
    }
    let mut ranges = list
        .child_nodes(DIMENSION)
        .chain(typed.iter().flat_map(|node| node.child_nodes(DIMENSION)));
    if ranges.nth(1).is_some() {
        return ParamType::Unsupported("a multidimensional packed parameter");
    }
    if let Some(range) = decl.range() {
        let mut bounds = iapyx_syntax::ast::exprs(&range);
        if let (Some(msb), Some(lsb)) = (bounds.next(), bounds.next()) {
            return ParamType::Range {
                msb,
                lsb,
                signed: explicit == Some(Sign::Signed) || decl.is_signed(),
                two_state: integer.is_some_and(|element| !element.is_four_state()),
            };
        }
    }
    match element {
        Some(element @ (Element::Real | Element::ShortReal | Element::RealTime)) => {
            ParamType::Real(element)
        }
        Some(Element::String) => ParamType::String,
        Some(element) if element.bits().is_some() => ParamType::Integer {
            element,
            sign: explicit,
        },
        _ => match explicit {
            Some(sign) => ParamType::Signing(sign),
            None => ParamType::Inferred,
        },
    }
}

/// The type a parameter takes in one scope, once its dimensions are read.
#[derive(Clone, Debug)]
pub(crate) enum ResolvedType {
    /// The parameter has the type of its final value (IEEE 1364-2005
    /// §3.11; IEEE 1800-2017 §6.20.2). Of an integral value, `two_state`
    /// says whether that type has a two-state element: it has one when the
    /// type of the value's expression has one, as the typing layer reads it,
    /// and the value holds no unknown bit. It is false until the value is
    /// read.
    Inferred {
        two_state: bool,
    },
    Signing(Sign),
    Real(Element),
    String,
    /// The parameter is a type parameter: its value is a data type.
    Type,
    Integral {
        width: u32,
        sign: Sign,
        /// The packed range as declared, when one was written.
        range: Option<(i128, i128)>,
        two_state: bool,
        element: Element,
    },
    /// An unpacked array: one dimension, and the type of its elements, which
    /// is an array again for the dimensions written after this one.
    Array {
        left: i128,
        right: i128,
        element: Box<ResolvedType>,
    },
    Error,
}

/// The widest packed range a parameter takes.
const MAX_BITS: i128 = 1 << 22;

impl ResolvedType {
    /// The bits an integral value takes.
    pub(crate) fn width(&self) -> Option<u32> {
        match self {
            Self::Integral { width, .. } => Some(*width),
            _ => None,
        }
    }

    /// Whether the parameter's bits are two-state, and its element's for an
    /// array: a select of it reads `0` where a four-state type reads `x`
    /// (IEEE 1800-2017 §11.5.1).
    pub(crate) fn two_state(&self) -> bool {
        match self {
            Self::Integral { two_state, .. } | Self::Inferred { two_state } => *two_state,
            Self::Array { element, .. } => element.two_state(),
            _ => false,
        }
    }

    /// The type once the parameter's value is read: an untyped parameter
    /// takes the state of its value's type with the value (IEEE 1364-2005
    /// §3.11; IEEE 1800-2017 §6.20.2). `two_state` is what `evaluate` read
    /// of the value, `None` for any other parameter.
    pub(crate) fn with_value(self, two_state: Option<bool>) -> Self {
        match (self, two_state) {
            (Self::Inferred { .. }, Some(two_state)) => Self::Inferred { two_state },
            (ty, _) => ty,
        }
    }

    /// The integral type an integer element names: its bits, the signing
    /// its keyword gives them and its state (IEEE 1800 §6.3, §6.11.2). The
    /// `signed` or `unsigned` a declaration writes after the keyword
    /// replaces the element's own signing. An element without bits is not
    /// an integer type.
    pub(crate) fn of_integer(element: Element, signing: Option<Sign>) -> Option<Self> {
        Some(Self::Integral {
            width: element.bits()?,
            sign: signing.unwrap_or_else(|| {
                if element.is_signed_by_default() {
                    Sign::Signed
                } else {
                    Sign::Unsigned
                }
            }),
            range: None,
            two_state: !element.is_four_state(),
            element,
        })
    }

    /// The parameter type a data type of the design makes: an integral type
    /// with its range, a real or a string.
    pub(crate) fn of_type(cx: &mut impl Expressions, node: &SyntaxNode, ty: &Type) -> Self {
        let Some(width) = ty.width() else {
            return match ty.element {
                element @ (Element::Real | Element::ShortReal | Element::RealTime) => {
                    Self::Real(element)
                }
                Element::String => Self::String,
                _ => {
                    unsupported_type(cx, node, "a parameter of a type that holds no value");
                    Self::Error
                }
            };
        };
        if ty.packed.len() > 1 {
            cx.unsupported_type(node, "a multidimensional packed parameter");
            return Self::Error;
        }
        if i128::from(width) >= MAX_BITS {
            cx.report(node, "a parameter range wider than 2^22 bits".to_owned());
            return Self::Error;
        }
        Self::Integral {
            width: width as u32,
            sign: if ty.signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            },
            range: ty
                .packed
                .first()
                .map(|dim| (i128::from(dim.left), i128::from(dim.right))),
            two_state: !ty.element.is_four_state(),
            element: ty.element,
        }
    }
}

fn unsupported_type(cx: &mut impl Expressions, node: &SyntaxNode, what: &str) -> Value {
    cx.unsupported_type(node, what);
    Value::Error
}

/// The bounds `[msb:lsb]` of a packed dimension written in a data type.
fn packed_dim(cx: &mut impl Expressions, dim: &SyntaxNode) -> Option<(i128, i128)> {
    let mut bounds = ast::exprs(dim);
    let (msb, lsb) = match (bounds.next(), bounds.next(), bounds.next()) {
        (Some(msb), Some(lsb), None) => (msb, lsb),
        _ => {
            cx.report(dim, "a packed dimension of a parameter".to_owned());
            return None;
        }
    };
    let (msb, lsb) = (
        cx.expression(&msb, None).value,
        cx.expression(&lsb, None).value,
    );
    match (msb.to_i128(), lsb.to_i128()) {
        (Some(msb), Some(lsb)) => Some((msb, lsb)),
        _ => {
            if !matches!(msb, Value::Error) && !matches!(lsb, Value::Error) {
                cx.report(
                    dim,
                    "a packed dimension whose bounds are not constant integers".to_owned(),
                );
            }
            None
        }
    }
}

/// The data type a type parameter names (IEEE 1800 §6.20.3, §23.10.2): an
/// integer, a real, a string or an event type with its signing and its
/// packed dimensions, or the type another type parameter names.
pub(crate) fn data_type(cx: &mut impl Expressions, node: &SyntaxNode) -> Value {
    // The parser wraps a data type that is a name once more.
    let mut ty = ast::DataType::from_syntax(node.clone());
    while let Some(inner) = ty.syntax().child_node(DATA_TYPE) {
        ty = ast::DataType::from_syntax(inner);
    }
    let node = ty.syntax();
    if let Some(path) = ty.type_name() {
        if !is_one_name(node) {
            return unsupported_type(cx, node, "a parameter of a named type");
        }
        let Some(name) = path.syntax().child_text(PATH_NAME) else {
            return Value::Error;
        };
        let name = super::simple_name(name);
        return match cx.lookup(&name) {
            Some(value @ Value::Type(_)) => value,
            // Its own diagnostic was reported where it stands.
            Some(Value::Error) => Value::Error,
            Some(_) => {
                cx.report(
                    path.syntax(),
                    format!("`{name}` is a value parameter and does not name a type"),
                );
                Value::Error
            }
            None => unsupported_type(cx, node, "a parameter of a named type"),
        };
    }
    let Some(element) = node
        .first_token()
        .and_then(|token| crate::elab::element_of(token.kind()))
    else {
        return unsupported_type(
            cx,
            node,
            "a type parameter whose data type is a struct, a union, an enum, a class or a chhandle",
        );
    };
    let mut packed = Vec::new();
    for dim in ty.packed_dimensions() {
        let Some((msb, lsb)) = packed_dim(cx, &dim) else {
            return Value::Error;
        };
        let (Ok(msb), Ok(lsb)) = (i64::try_from(msb), i64::try_from(lsb)) else {
            cx.report(
                &dim,
                "a packed dimension whose bounds are not 64-bit integers".to_owned(),
            );
            return Value::Error;
        };
        packed.push(Dim::new(msb, lsb));
    }
    if !packed.is_empty() && !matches!(element, Element::Logic | Element::Bit) {
        cx.report(node, format!("`{}` takes no range", element.name()));
        return Value::Error;
    }
    let signed = node
        .descendant_tokens()
        .find_map(|token| match token.kind() {
            KW_signed => Some(true),
            KW_unsigned => Some(false),
            _ => None,
        })
        .unwrap_or_else(|| element.is_signed_by_default());
    Value::Type(Type {
        element,
        packed,
        unpacked: Vec::new(),
        signed,
    })
}

/// One unpacked dimension of an array parameter: `[msb:lsb]` or `[size]`
/// (IEEE 1800 §6.7). An array parameter holds at most [`MAX_ELEMENTS`]
/// elements in all; `inner` is how many the dimensions written after this
/// one hold.
fn unpacked_dim(cx: &mut impl Expressions, dim: &SyntaxNode, inner: usize) -> Option<(i128, i128)> {
    let dimension = ast::UnpackedDimension::from_syntax(dim.clone());
    if dimension.is_unbounded() || dimension.is_queue() || dimension.is_associative() {
        cx.unsupported_type(
            dim,
            "an array parameter of a dynamic, a queue or an associative dimension",
        );
        return None;
    }
    let found = if let Some(size) = dimension.size() {
        let size = cx.expression(&size, None).value;
        match size.to_i128() {
            Some(size) if size > 0 => Some((0, size - 1)),
            Some(_) => {
                cx.report(dim, "an unpacked array size must be positive".to_owned());
                None
            }
            None if matches!(size, Value::Error) => None,
            None => {
                cx.report(
                    dim,
                    "an array dimension whose size is not a constant integer".to_owned(),
                );
                None
            }
        }
    } else {
        let bounds: Vec<SyntaxNode> = dimension.range().collect();
        match bounds.as_slice() {
            [left, right] => {
                let (left, right) = (
                    cx.expression(left, None).value,
                    cx.expression(right, None).value,
                );
                match (left.to_i128(), right.to_i128()) {
                    (Some(left), Some(right)) => Some((left, right)),
                    _ => {
                        if !matches!(left, Value::Error) && !matches!(right, Value::Error) {
                            cx.report(
                                dim,
                                "an array dimension whose bounds are not constant integers"
                                    .to_owned(),
                            );
                        }
                        None
                    }
                }
            }
            _ => {
                cx.report(dim, "an array dimension of a parameter".to_owned());
                None
            }
        }
    };
    if let Some((left, right)) = found {
        let count = left.abs_diff(right).saturating_add(1);
        if count.saturating_mul(inner as u128) > MAX_ELEMENTS as u128 {
            cx.report(
                dim,
                format!("an array parameter with more than {MAX_ELEMENTS} elements"),
            );
            return None;
        }
    }
    found
}

/// Resolve packed bounds in the declaring scope before evaluating the value.
pub(crate) fn resolve_type(
    cx: &mut impl Expressions,
    ty: &ParamType,
    node: &SyntaxNode,
) -> ResolvedType {
    match ty {
        ParamType::Inferred => ResolvedType::Inferred { two_state: false },
        ParamType::Unsupported(what) => {
            cx.unsupported_type(node, what);
            ResolvedType::Error
        }
        ParamType::Real(element) => ResolvedType::Real(*element),
        ParamType::String => ResolvedType::String,
        ParamType::Type => ResolvedType::Type,
        ParamType::Signing(sign) => ResolvedType::Signing(*sign),
        ParamType::Named { data_type: named } => match data_type(cx, named) {
            Value::Type(base) => ResolvedType::of_type(cx, node, &base),
            _ => ResolvedType::Error,
        },
        // The element an integer parameter names always has bits.
        ParamType::Integer { element, sign } => {
            ResolvedType::of_integer(*element, *sign).unwrap_or(ResolvedType::Error)
        }
        ParamType::Array { element, dims } => {
            let mut ty = resolve_type(cx, element, node);
            if matches!(ty, ResolvedType::Error) {
                return ResolvedType::Error;
            }
            let mut inner = 1;
            for dim in dims.iter().rev() {
                let Some((left, right)) = unpacked_dim(cx, dim, inner) else {
                    return ResolvedType::Error;
                };
                inner = inner.saturating_mul((left.abs_diff(right).saturating_add(1)) as usize);
                ty = ResolvedType::Array {
                    left,
                    right,
                    element: Box::new(ty),
                };
            }
            ty
        }
        ParamType::Range {
            msb,
            lsb,
            signed,
            two_state,
        } => {
            let msb = cx.expression(msb, None).value;
            let lsb = cx.expression(lsb, None).value;
            let (Some(left), Some(right)) = (msb.to_i128(), lsb.to_i128()) else {
                if !matches!(msb, Value::Error) && !matches!(lsb, Value::Error) {
                    cx.report(
                        node,
                        "a parameter range whose bounds are not constant integers".to_owned(),
                    );
                }
                return ResolvedType::Error;
            };
            let span = left.abs_diff(right);
            if span >= MAX_BITS as u128 {
                cx.report(node, "a parameter range wider than 2^22 bits".to_owned());
                return ResolvedType::Error;
            }
            ResolvedType::Integral {
                width: span as u32 + 1,
                sign: if *signed {
                    Sign::Signed
                } else {
                    Sign::Unsigned
                },
                range: Some((left, right)),
                two_state: *two_state,
                element: if *two_state {
                    Element::Bit
                } else {
                    Element::Logic
                },
            }
        }
    }
}

/// The parameter an expression gives a value to, for a diagnostic: its name
/// and the module that declares it.
type Subject<'a> = (&'a str, &'a str);

/// The text of an expression as it was written, on one line.
fn written(node: &SyntaxNode) -> String {
    node.text().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The one identifier a name is, when the expression is a name with no
/// select; the simple name, as an escaped identifier writes it.
pub(super) fn single_name(node: &SyntaxNode) -> Option<String> {
    // The parser may wrap an expression in more than one `EXPR` node.
    let mut node = node.clone();
    while node.kind() == EXPR {
        node = node.children().next()?;
    }
    if node.kind() != PATH_EXPR || node.child_nodes(SELECT).next().is_some() {
        return None;
    }
    let mut names = node.child_nodes(PATH_NAME);
    let name = names.next()?;
    let name = name.first_token_text()?;
    names.next().is_none().then(|| super::simple_name(name))
}

/// Whether an expression is one name with no select.
fn is_a_name(node: &SyntaxNode) -> bool {
    single_name(node).is_some()
}

/// The value a default or an instance override gives a parameter, in the
/// parameter's type. For a parameter with no written type, the second of
/// the pair says whether the type it takes from its value is two-state, as
/// the typing layer reads it (IEEE 1364-2005 §3.11; IEEE 1800-2017 §6.20.2,
/// §6.11.2); it is `None` for any other parameter.
pub(crate) fn evaluate(
    cx: &mut impl Expressions,
    node: &SyntaxNode,
    ty: &ResolvedType,
    of: Subject,
) -> (Value, Option<bool>) {
    evaluate_value(cx, node, ty, of, false)
}

/// Read a defparam in its source scope. Defer conversion to an integral type
/// until the target's declared range is resolved again.
pub(super) fn evaluate_defparam(
    cx: &mut impl Expressions,
    node: &SyntaxNode,
    ty: &ResolvedType,
    of: Subject,
) -> (Value, Option<bool>) {
    evaluate_value(cx, node, ty, of, true)
}

/// Report values that cannot take the given type, naming the parameter
/// (IEEE 1800 §6.7 for an array, §6.20.3 for a type parameter).
fn evaluate_value(
    cx: &mut impl Expressions,
    node: &SyntaxNode,
    ty: &ResolvedType,
    of: Subject,
    defer_integral_conversion: bool,
) -> (Value, Option<bool>) {
    let plain = |value| (value, None);
    let (name, module) = of;
    let takes_a_type = format!("the type parameter `{name}` of `{module}` takes a data type");
    let inner = const_fn::through_paren(node);
    let form = inner.kind();
    match ty {
        ResolvedType::Error => plain(cx.expression(node, None).value),
        ResolvedType::Type => match form {
            DATA_TYPE => plain(data_type(cx, node)),
            _ => {
                // The name of another type parameter is the type it names.
                let found = cx.expression(node, None).value;
                match found {
                    Value::Type(_) | Value::Error => plain(found),
                    _ if is_a_name(node) => {
                        let report = format!(
                            "`{}` is a value parameter, not a type: {takes_a_type}",
                            written(node)
                        );
                        cx.report(node, report);
                        plain(Value::Error)
                    }
                    _ => {
                        let report = format!("`{}` is not a type: {takes_a_type}", written(node));
                        cx.report(node, report);
                        plain(Value::Error)
                    }
                }
            }
        },
        _ if form == ASSIGN_PATTERN => plain(pattern(cx, &inner, ty, of)),
        ResolvedType::Array { .. } => {
            let value = cx.expression(node, None).value;
            match value {
                Value::Array { .. } | Value::Error => plain(convert(cx, value, ty, node)),
                _ => {
                    let report = format!(
                        "the array parameter `{name}` of `{module}` takes an array, not `{}`",
                        written(node)
                    );
                    cx.report(node, report);
                    plain(Value::Error)
                }
            }
        }
        _ => {
            if form == DATA_TYPE {
                let report = format!(
                    "the value parameter `{name}` of `{module}` takes an expression, not the type `{}`",
                    written(node)
                );
                cx.report(node, report);
                return (Value::Error, None);
            }
            let width = ty.width();
            // A parameter with no written type takes the type of its value.
            // The state of that type is read as the typing layer reads it,
            // and a value with an unknown bit gives it a four-state type,
            // which keeps the unknown bit (IEEE 1800-2017 §6.11.2).
            let (value, of_type) = if matches!(ty, ResolvedType::Inferred { .. }) {
                let read = cx.expression(node, None);
                (read.value, Some(read.two_state))
            } else {
                (cx.expression_in_width(node, width).value, None)
            };
            let value = match value {
                Value::Type(_) => {
                    let report = if is_a_name(node) {
                        format!("`{}` is a type parameter and is not a value", written(node))
                    } else {
                        format!("the value parameter `{name}` of `{module}` takes an expression, not a data type")
                    };
                    cx.report(node, report);
                    Value::Error
                }
                Value::Array { .. } => {
                    let report = format!(
                        "the value parameter `{name}` of `{module}` takes an expression, not an array"
                    );
                    cx.report(node, report);
                    Value::Error
                }
                value if defer_integral_conversion && width.is_some() => value,
                value => convert(cx, value, ty, node),
            };
            let known = matches!(&value, Value::Int(bits, _) if bits.is_two_state());
            (value, of_type.map(|of_type| of_type && known))
        }
    }
}

/// An assignment pattern given to a parameter, read in the parameter's
/// type (IEEE 1800 §10.9). An unpacked array takes one value per element,
/// by position, by index key or from a replication `N { ... }`, and a
/// `default` entry gives every other element its value. A packed
/// parameter, a vector or an integer atom type, takes one value per bit,
/// the first at the left bound of its range. Each value is converted to the
/// type of its element. A parameter of any other type takes no pattern,
/// and a type key and a pattern of both forms are not read yet.
fn pattern(cx: &mut impl Expressions, node: &SyntaxNode, ty: &ResolvedType, of: Subject) -> Value {
    let (name, module) = of;
    // The bounds of the dimension, how many elements it holds, and the type
    // of one element: a bit for a packed parameter.
    let bit;
    let (left, right, count, element, packed) = match ty {
        ResolvedType::Array {
            left,
            right,
            element,
        } => {
            let count = left.abs_diff(*right) as usize + 1;
            (*left, *right, count, element.as_ref(), false)
        }
        ResolvedType::Integral {
            width,
            range,
            two_state,
            element,
            ..
        } if range.is_some() || *width > 1 => {
            let (left, right) = match (*range, *element) {
                (Some((left, right)), _) => (left, right),
                (None, Element::Logic | Element::Bit) => {
                    return unsupported_type(
                        cx,
                        node,
                        "an assignment pattern for a multidimensional packed parameter",
                    );
                }
                (None, _) => (i128::from(*width) - 1, 0),
            };
            bit = ResolvedType::Integral {
                width: 1,
                sign: Sign::Unsigned,
                range: None,
                two_state: *two_state,
                element: *element,
            };
            (left, right, *width as usize, &bit, true)
        }
        _ => {
            cx.report(
                node,
                format!(
                    "the parameter `{name}` of `{module}` takes no assignment pattern: a pattern gives values to the elements of an unpacked array, a packed array, a vector or an integer atom type"
                ),
            );
            return Value::Error;
        }
    };
    let pattern = ast::AssignPattern::from_syntax(node.clone());
    let items: Vec<ast::PatternItem> = pattern.items().collect();
    let keyed = |item: &ast::PatternItem| {
        item.is_default()
            || item.key().is_some()
            || item
                .syntax()
                .children_with_tokens()
                .any(|part| part.kind() == COLON)
    };
    // The expression that gives each element its value, from the left
    // bound; `None` where a keyed pattern gives none yet.
    let mut values: Vec<Option<SyntaxNode>> = vec![None; count];
    let mut default = None;
    if items.iter().all(|item| !keyed(item)) {
        let mut placed = Vec::new();
        for item in &items {
            let Some(value) = value_node(item) else {
                return unsupported_type(
                    cx,
                    item.syntax(),
                    "this element of an assignment pattern",
                );
            };
            // A replicated entry, `N { values }`: the braces of its list
            // stand directly inside the pattern's braces, where a
            // replicated concatenation, a value of its own, is wrapped in
            // braces of its own.
            let inner = value.children().next().filter(|_| value.kind() == EXPR);
            let form = inner.as_ref().unwrap_or(&value);
            let is_replicated = form.kind() == REPLICATION
                && !form
                    .children_with_tokens()
                    .any(|part| part.kind() == LBRACE);
            if !is_replicated {
                placed.push(value);
                continue;
            }
            let replication = ast::Replication::from_syntax(inner.unwrap_or(value));
            let Some(list) = replication.operand() else {
                return unsupported_type(
                    cx,
                    replication.syntax(),
                    "a replication in an assignment pattern that repeats a replication",
                );
            };
            let repeated: Vec<SyntaxNode> = ast::exprs(list.syntax()).collect();
            if repeated.is_empty() {
                cx.report(
                    list.syntax(),
                    "the repeated list of a replication in an assignment pattern shall hold at least one value".to_owned(),
                );
                return Value::Error;
            }
            let Some(times) = replication.count() else {
                return unsupported_type(
                    cx,
                    replication.syntax(),
                    "a replication in an assignment pattern with no count",
                );
            };
            let times_value = cx.expression(&times, None).value;
            let Some(times) = times_value.to_i128().filter(|times| *times >= 0) else {
                if !matches!(times_value, Value::Error) {
                    cx.report(
                        &times,
                        "the count of a replication in an assignment pattern shall be a constant nonnegative integer".to_owned(),
                    );
                }
                return Value::Error;
            };
            let total = placed.len() as u128;
            if total.saturating_add((times as u128).saturating_mul(repeated.len() as u128))
                > count as u128
            {
                return arity(
                    cx,
                    node,
                    packed,
                    count,
                    usize::try_from(times)
                        .unwrap_or(usize::MAX)
                        .saturating_mul(repeated.len())
                        .saturating_add(placed.len()),
                );
            }
            for _ in 0..times {
                placed.extend(repeated.iter().cloned());
            }
        }
        if placed.len() != count {
            return arity(cx, node, packed, count, placed.len());
        }
        values
            .iter_mut()
            .zip(placed)
            .for_each(|(slot, value)| *slot = Some(value));
    } else {
        for item in &items {
            if !keyed(item) {
                return unsupported_type(
                    cx,
                    item.syntax(),
                    "an assignment pattern that mixes values with no key and entries with a key",
                );
            }
            let Some(value) = value_node(item) else {
                return unsupported_type(
                    cx,
                    item.syntax(),
                    "this element of an assignment pattern",
                );
            };
            if item.is_default() {
                if default.replace(value).is_some() {
                    cx.report(
                        item.syntax(),
                        "an assignment pattern has a `default` entry already".to_owned(),
                    );
                    return Value::Error;
                }
                continue;
            }
            // A type that is one keyword, as `int:`, is a token and no
            // node, like `default`.
            let Some(key) = item.key() else {
                return unsupported_type(cx, item.syntax(), "a type key of an assignment pattern");
            };
            if !ast::is_expr(&key) {
                return unsupported_type(cx, &key, "a type key of an assignment pattern");
            }
            let index_value = cx.expression(&key, None).value;
            let Some(index) = index_value.to_i128() else {
                if !matches!(index_value, Value::Error) {
                    cx.report(
                        &key,
                        "the index of an entry of an assignment pattern shall be a constant integer".to_owned(),
                    );
                }
                return Value::Error;
            };
            // The offset of the index from the left bound, whichever way the
            // range runs.
            let offset = if left <= right {
                index.checked_sub(left)
            } else {
                left.checked_sub(index)
            };
            let Some(position) = offset
                .and_then(|offset| usize::try_from(offset).ok())
                .filter(|position| *position < count)
            else {
                cx.report(
                    &key,
                    format!("the index `{index}` of an entry of an assignment pattern is outside the declared range `[{left}:{right}]`"),
                );
                return Value::Error;
            };
            if values[position].replace(value).is_some() {
                cx.report(
                    &key,
                    format!(
                        "two entries of the assignment pattern give element `{index}` its value"
                    ),
                );
                return Value::Error;
            }
        }
        if let (None, Some(position)) = (&default, values.iter().position(Option::is_none)) {
            let index = if left <= right {
                left + position as i128
            } else {
                left - position as i128
            };
            cx.report(
                node,
                format!("the assignment pattern gives no value to element `{index}` and has no `default`"),
            );
            return Value::Error;
        }
    }
    // Check the default even if explicit keys fill every slot.
    let default = default.map(|value| pattern_default(cx, &value, element, of));
    if matches!(default, Some(Value::Error)) {
        return Value::Error;
    }
    let values = values.into_iter().map(|value| match value {
        Some(value) => evaluate(cx, &value, element, of).0,
        None => default
            .as_ref()
            .expect("a default for an unfilled slot")
            .clone(),
    });
    if packed {
        let ResolvedType::Integral { sign, .. } = ty else {
            unreachable!("a packed parameter")
        };
        let mut bits = Vec::with_capacity(count);
        for value in values {
            let Value::Int(value, _) = value else {
                return Value::Error;
            };
            bits.push(value.bit(0));
        }
        // The declared left bound is the most significant bit in either direction.
        return Value::Int(Vec4::from_bits(&bits), *sign);
    }
    let mut elements = Vec::with_capacity(count);
    for value in values {
        // An element that could not be evaluated leaves the array without a value.
        if matches!(value, Value::Error) {
            return Value::Error;
        }
        elements.push(value);
    }
    Value::Array {
        left,
        right,
        elements,
    }
}

/// A pattern or array value can initialize an entire unpacked row. A scalar
/// expression reaches the innermost element and uses that element's width.
fn pattern_default(
    cx: &mut impl Expressions,
    node: &SyntaxNode,
    ty: &ResolvedType,
    of: Subject,
) -> Value {
    if !matches!(ty, ResolvedType::Array { .. })
        || const_fn::through_paren(node).kind() == ASSIGN_PATTERN
    {
        return evaluate(cx, node, ty, of).0;
    }
    let mut leaf = ty;
    while let ResolvedType::Array { element, .. } = leaf {
        leaf = element;
    }
    let value = cx.expression_in_width(node, leaf.width()).value;
    fill_default(cx, node, ty, value)
}

fn fill_default(
    cx: &mut impl Expressions,
    node: &SyntaxNode,
    ty: &ResolvedType,
    value: Value,
) -> Value {
    match (ty, &value) {
        (
            ResolvedType::Array {
                left,
                right,
                element,
            },
            Value::Int(..) | Value::Real(_) | Value::Str(_),
        ) => {
            let item = fill_default(cx, node, element, value);
            if matches!(item, Value::Error) {
                return Value::Error;
            }
            Value::Array {
                left: *left,
                right: *right,
                elements: vec![item; left.abs_diff(*right) as usize + 1],
            }
        }
        _ => convert(cx, value, ty, node),
    }
}

/// A pattern with other than `count` values for a parameter of `count`
/// elements, or bits: an error at the pattern.
fn arity(
    cx: &mut impl Expressions,
    node: &SyntaxNode,
    packed: bool,
    count: usize,
    values: usize,
) -> Value {
    let of = if packed {
        format!("a packed parameter of {count} bits")
    } else {
        format!("an array parameter of {count}")
    };
    cx.report(
        node,
        format!(
            "an assignment pattern of {values} {} for {of}",
            if packed { "values" } else { "elements" }
        ),
    );
    Value::Error
}

/// The node the evaluator reads the value of an entry of an assignment
/// pattern through: the last expression of the entry, after its key, with
/// the `EXPR` wrapper a string literal stands in.
fn value_node(item: &ast::PatternItem) -> Option<SyntaxNode> {
    ast::exprs(item.syntax()).last()
}

/// An integral value as a string: its bytes, the zero bytes dropped wherever
/// they stand (IEEE 1800 §6.16). `what` names the string the value is given to.
pub(crate) fn to_string(
    cx: &mut impl Expressions,
    value: Value,
    node: &SyntaxNode,
    what: &str,
) -> Value {
    let Value::Int(bits, _) = value else {
        return match value {
            Value::Str(_) | Value::Error => value,
            Value::Real(_) => {
                cx.report(node, format!("{what} given a real"));
                Value::Error
            }
            value => mismatch(cx, value, node, &format!("{what} given")),
        };
    };
    Value::string_from_bits(&bits).unwrap_or_else(|| {
        cx.report(node, format!("{what} given a value with x or z bits"));
        Value::Error
    })
}

/// The report of a value of another kind given to a parameter of the kind
/// named. An earlier error already has its diagnostic.
fn mismatch(cx: &mut impl Expressions, value: Value, node: &SyntaxNode, what: &str) -> Value {
    let given = match value {
        Value::Real(_) => "a real",
        Value::Str(_) => "a string",
        Value::Type(_) => "a type parameter's value",
        Value::Array { .. } => "an array",
        Value::Int(..) => "an integer",
        Value::Error => return Value::Error,
    };
    cx.report(node, format!("{what} {given}"));
    Value::Error
}

/// Convert an evaluated expression to the parameter's declared type.
pub(crate) fn convert(
    cx: &mut impl Expressions,
    value: Value,
    ty: &ResolvedType,
    node: &SyntaxNode,
) -> Value {
    match ty {
        ResolvedType::Inferred { .. } => match value {
            Value::Array { .. } => {
                cx.report(node, "an untyped parameter given an array".to_owned());
                Value::Error
            }
            other => other,
        },
        ResolvedType::Error => Value::Error,
        ResolvedType::Signing(sign) => match value {
            Value::Int(bits, _) => Value::Int(bits, *sign),
            other => other,
        },
        ResolvedType::Type => match value {
            Value::Type(_) | Value::Error => value,
            value => mismatch(cx, value, node, "a type parameter given"),
        },
        ResolvedType::String => to_string(cx, value, node, "a string parameter"),
        ResolvedType::Array {
            left,
            right,
            element,
        } => match value {
            Value::Array {
                left: found_left,
                right: found_right,
                elements,
            } => {
                let count = (*left).abs_diff(*right) as usize + 1;
                // The arrays shall hold as many elements (IEEE 1800 §6.7); each
                // element takes the place of the one at the same offset.
                if elements.len() != count {
                    cx.report(
                        node,
                        format!(
                            "an array of {} elements, `[{found_left}:{found_right}]`, given to an array parameter of {count} elements",
                            elements.len()
                        ),
                    );
                    return Value::Error;
                }
                let mut converted = Vec::with_capacity(count);
                for value in elements {
                    let value = convert(cx, value, element, node);
                    if matches!(value, Value::Error) {
                        return Value::Error;
                    }
                    converted.push(value);
                }
                Value::Array {
                    left: *left,
                    right: *right,
                    elements: converted,
                }
            }
            Value::Error => Value::Error,
            value => mismatch(
                cx,
                value,
                node,
                "incompatible unpacked array dimensions: expected an array, found",
            ),
        },
        ResolvedType::Integral {
            width,
            sign,
            two_state,
            ..
        } => to_integer(cx, value, *width, *sign, *two_state, node),
        ResolvedType::Real(element) => match value.real() {
            Some(real) => Value::Real(match element {
                Element::ShortReal => f64::from(real as f32),
                _ => real,
            }),
            None => mismatch(cx, value, node, "a real parameter given"),
        },
    }
}

pub(crate) fn to_integer(
    cx: &mut impl Expressions,
    value: Value,
    width: u32,
    sign: Sign,
    two_state: bool,
    node: &SyntaxNode,
) -> Value {
    match value {
        Value::Int(bits, value_sign) => Value::Int(
            crate::typing::value::convert_bits(&bits, width, value_sign, two_state),
            sign,
        ),
        Value::Real(real) => Value::Int(Vec4::from_real(width, real, two_state), sign),
        Value::Str(text) => Value::Int(
            crate::typing::value::convert_string_bits(&text, width),
            sign,
        ),
        value => mismatch(cx, value, node, "an integer parameter given"),
    }
}
