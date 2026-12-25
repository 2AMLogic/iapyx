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
use crate::typing::data_type::{ArrayDimension, DataType, ElementType, RealType, VectorType};
use crate::typing::{signing_only, writes_type};

/// The scope a parameter's type and value are read in. A constant
/// expression of it is read whole by the typing layer's evaluator over the
/// scope (`super::hierarchy::const_fn`), and the scope reports what the
/// read reports, in the words of its stage.
pub(crate) trait Expressions {
    /// Reads a constant expression on its own, or in the type of `target`,
    /// the parameter it initializes, converted to it as an assignment
    /// converts it (IEEE 1800-2017 §6.20.2).
    fn expression(&mut self, node: &SyntaxNode, target: Option<&DataType>) -> Read;

    /// The type `node` writes before its names, read by the typing layer
    /// over the scope (Annex A.2.2.1). `None` when it cannot be read, which
    /// is reported.
    fn written_type(&mut self, node: &SyntaxNode) -> Option<DataType>;

    /// One dimension written after a declared name, read by the typing layer
    /// over the scope (IEEE 1800-2017 §7.4.2). `None` when it cannot be
    /// read, which is reported.
    fn unpacked_dimension(&mut self, dimension: &SyntaxNode) -> Option<ArrayDimension>;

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
    /// Only `signed` or `unsigned`: the value keeps its width and takes this
    /// signing (IEEE 1364-2005 §12.2.2).
    Signing(Sign),
    /// A type parameter, whose value is a data type (IEEE 1800 §6.20.3).
    Type,
    /// An unpacked array of the element type, with its dimensions as
    /// written, the first first (IEEE 1800 §6.20.2, §6.7). An element that
    /// is `Inferred` or `Signing` is a `logic` (§6.20.2).
    Array {
        element: Box<ParamType>,
        dims: Vec<SyntaxNode>,
    },
    /// A written data type, in the declaration this node is. The typing
    /// layer reads it in the scope the parameter is resolved in.
    Written(SyntaxNode),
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
            ty = kind_of_declaration(&list);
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
        ParamType::Array {
            element: Box::new(declared.clone()),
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
/// its type; without one a value takes the type of its expression. A
/// `PATHPULSE$` specparam is no constant: its pulse limits belong to the
/// module paths, which are read with the specify blocks.
pub fn collect_specparam(decl: &ast::SpecparamDecl, in_specify: bool) -> Vec<Declared> {
    let node = decl.syntax();
    let ty = if node.child_node(DIMENSION).is_some() {
        kind_of_declaration(node)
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

/// What the declaration before the assignments says of the type, by its
/// syntax alone. A written type is read where the parameter is resolved.
fn kind_of_declaration(list: &SyntaxNode) -> ParamType {
    if iapyx_syntax::ast::ParamDecl::from_syntax(list.clone()).is_type() {
        ParamType::Type
    } else if let Some(sign) = signing_only(list) {
        ParamType::Signing(sign)
    } else if writes_type(list) {
        ParamType::Written(list.clone())
    } else {
        ParamType::Inferred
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

    /// The parameter type a written data type makes: an integral type with
    /// its range, a real or a string.
    fn of_data_type(cx: &mut impl Expressions, node: &SyntaxNode, ty: &DataType) -> Self {
        let what = match ty {
            DataType::Vector(vector) if vector.dims.len() <= 1 => {
                let range = vector.dims.first();
                return Self::Integral {
                    width: range.map_or(vector.element.width(), |range| range.width()),
                    sign: vector.sign,
                    range: range.map(|range| (range.left, range.right)),
                    two_state: vector.element.is_two_state(),
                    element: design_element(vector.element),
                };
            }
            DataType::Real(real) => return Self::Real(real_element(*real)),
            DataType::String => return Self::String,
            DataType::Error => return Self::Error,
            DataType::Vector(_) | DataType::PackedArray(_) => "a multidimensional packed parameter",
            DataType::Struct(_) | DataType::Enum(_) => {
                "a parameter of an inline struct, union or enum type"
            }
            _ => "a parameter of a type that holds no value",
        };
        cx.unsupported_type(node, what);
        Self::Error
    }
}

/// The element of the design an integral element of typing is.
fn design_element(element: ElementType) -> Element {
    match element {
        ElementType::Bit => Element::Bit,
        ElementType::Logic => Element::Logic,
        ElementType::Byte => Element::Byte,
        ElementType::Shortint => Element::ShortInt,
        ElementType::Int => Element::Int,
        ElementType::Longint => Element::LongInt,
        ElementType::Integer => Element::Integer,
        ElementType::Time => Element::Time,
    }
}

fn real_element(real: RealType) -> Element {
    match real {
        RealType::Real => Element::Real,
        RealType::Shortreal => Element::ShortReal,
        RealType::Realtime => Element::RealTime,
    }
}

/// Whether the data type `node` writes has a packed dimension of its own.
fn writes_dimension(node: &SyntaxNode) -> bool {
    node.child_node(DIMENSION).is_some()
        || node
            .child_node(DATA_TYPE)
            .is_some_and(|inner| writes_dimension(&inner))
}

/// The data type `node` writes. An integer atom type, a real, a string or an
/// event takes no packed dimension (IEEE 1800-2017 §7.4.1, Annex A.2.2.1),
/// which the typing layer's reader accepts.
fn read_type(cx: &mut impl Expressions, node: &SyntaxNode) -> Option<DataType> {
    let ty = cx.written_type(node)?;
    if writes_dimension(node) {
        let keyword = match &ty {
            DataType::Vector(vector) if vector.element.width() > 1 => Some(vector.element.name()),
            DataType::Real(real) => Some(real.name()),
            DataType::String => Some("string"),
            DataType::Event => Some("event"),
            _ => None,
        };
        if let Some(keyword) = keyword {
            cx.report(node, format!("`{keyword}` takes no range"));
            return None;
        }
    }
    Some(ty)
}

fn unsupported_type(cx: &mut impl Expressions, node: &SyntaxNode, what: &str) -> Value {
    cx.unsupported_type(node, what);
    Value::Error
}

/// What a data type that is a name gives: the type the type parameter of
/// that name holds, or a report. `None` for a data type that is no name.
/// A report of a name this stage does not resolve stands at `at`.
fn named_type(cx: &mut impl Expressions, data_type: &SyntaxNode, at: &SyntaxNode) -> Option<Value> {
    let path = data_type.child_node(PATH_EXPR)?;
    // A typedef or a class-scoped name is not resolved yet.
    let name = path.child_text(PATH_NAME);
    let (Some(name), true) = (name, is_one_name(data_type)) else {
        return Some(unsupported_type(cx, at, "a parameter of a named type"));
    };
    let name = super::simple_name(name);
    Some(match cx.lookup(&name) {
        Some(value @ Value::Type(_)) => value,
        // Its own diagnostic was reported where it stands.
        Some(Value::Error) => Value::Error,
        Some(_) => {
            cx.report(
                &path,
                format!("`{name}` is a value parameter and does not name a type"),
            );
            Value::Error
        }
        None => unsupported_type(cx, at, "a parameter of a named type"),
    })
}

/// The data type a type parameter names (IEEE 1800 §6.20.3, §23.10.2): an
/// integer, a real, a string or an event type with its signing and its
/// packed dimensions, or the type another type parameter names.
pub(crate) fn data_type(cx: &mut impl Expressions, node: &SyntaxNode) -> Value {
    // The parser wraps a data type that is a name once more.
    let mut node = node.clone();
    while let Some(inner) = node.child_node(DATA_TYPE) {
        node = inner;
    }
    if let Some(value) = named_type(cx, &node, &node) {
        return value;
    }
    // A data type that is missing is a syntax error, already reported.
    if node.text().trim().is_empty() {
        return Value::Error;
    }
    let Some(ty) = read_type(cx, &node) else {
        return Value::Error;
    };
    let ty = match ty {
        DataType::Vector(VectorType {
            element,
            sign,
            dims,
        }) => {
            let mut packed = Vec::new();
            for range in dims {
                let (Ok(left), Ok(right)) = (i64::try_from(range.left), i64::try_from(range.right))
                else {
                    cx.report(
                        &node,
                        "a packed dimension whose bounds are not 64-bit integers".to_owned(),
                    );
                    return Value::Error;
                };
                packed.push(Dim::new(left, right));
            }
            Type {
                element: design_element(element),
                packed,
                unpacked: Vec::new(),
                signed: sign == Sign::Signed,
            }
        }
        DataType::Real(real) => Type::of(real_element(real)),
        DataType::String => Type::of(Element::String),
        DataType::Event => Type::of(Element::Event),
        DataType::Error => return Value::Error,
        _ => return unsupported_type(
            cx,
            &node,
            "a type parameter whose data type is a struct, a union, an enum, a class or a chhandle",
        ),
    };
    Value::Type(ty)
}

/// The type of a parameter declared with a written data type.
fn resolve_written(
    cx: &mut impl Expressions,
    list: &SyntaxNode,
    node: &SyntaxNode,
) -> ResolvedType {
    let named = list
        .child_node(DATA_TYPE)
        .filter(|typed| typed.child_node(PATH_EXPR).is_some());
    let ty = match named {
        None => read_type(cx, list),
        // A type that is one name is the type the name holds; no signing and
        // no dimension around it is elaborated yet.
        Some(typed) => {
            let signed = list
                .children_with_tokens()
                .take_while(|element| element.kind() != PARAM_ASSIGN)
                .any(|element| matches!(element.kind(), SIGNING | KW_signed | KW_unsigned));
            if signed {
                cx.unsupported_type(node, "a parameter of a named type with a signing");
                None
            } else if list.child_node(DIMENSION).is_some() {
                cx.unsupported_type(node, "a parameter of a named type with a range");
                None
            } else {
                match named_type(cx, &typed, node) {
                    Some(Value::Type(ty)) => Some(const_fn::data_type(&ty)),
                    _ => None,
                }
            }
        }
    };
    ty.map_or(ResolvedType::Error, |ty| {
        ResolvedType::of_data_type(cx, node, &ty)
    })
}

/// One unpacked dimension of an array parameter: `[msb:lsb]` or `[size]`
/// (IEEE 1800 §6.7). An array parameter holds at most [`MAX_ELEMENTS`]
/// elements in all; `inner` is how many the dimensions written after this
/// one hold.
fn array_bounds(cx: &mut impl Expressions, dim: &SyntaxNode, inner: usize) -> Option<(i128, i128)> {
    let ArrayDimension::Fixed(range) = cx.unpacked_dimension(dim)? else {
        cx.unsupported_type(
            dim,
            "an array parameter of a dynamic, a queue or an associative dimension",
        );
        return None;
    };
    let count = range.left.abs_diff(range.right).saturating_add(1);
    if count.saturating_mul(inner as u128) > MAX_ELEMENTS as u128 {
        cx.report(
            dim,
            format!("an array parameter with more than {MAX_ELEMENTS} elements"),
        );
        return None;
    }
    Some((range.left, range.right))
}

/// Resolve packed bounds in the declaring scope before evaluating the value.
pub(crate) fn resolve_param_type(
    cx: &mut impl Expressions,
    ty: &ParamType,
    node: &SyntaxNode,
) -> ResolvedType {
    match ty {
        ParamType::Inferred => ResolvedType::Inferred { two_state: false },
        ParamType::Type => ResolvedType::Type,
        ParamType::Signing(sign) => ResolvedType::Signing(*sign),
        ParamType::Written(list) => resolve_written(cx, list, node),
        ParamType::Array { element, dims } => {
            // In an unpacked array, implicit elements are scalar logic even
            // when a signing is written.
            let logic = |sign| {
                ResolvedType::of_integer(Element::Logic, sign).unwrap_or(ResolvedType::Error)
            };
            let mut ty = match element.as_ref() {
                ParamType::Inferred => logic(None),
                ParamType::Signing(sign) => logic(Some(*sign)),
                element => resolve_param_type(cx, element, node),
            };
            if matches!(ty, ResolvedType::Error) {
                return ResolvedType::Error;
            }
            let mut inner = 1;
            for dim in dims.iter().rev() {
                let Some((left, right)) = array_bounds(cx, dim, inner) else {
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
        _ if form == ASSIGN_PATTERN => {
            // A pattern takes its shape from the declaration, including for
            // an instance override read in the parent's scope (§10.9).
            let target = const_fn::declared_parameter_type(ty);
            plain(cx.expression(node, target.as_ref()).value)
        }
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
        ResolvedType::Real(element) => match value.real_of(*element) {
            Some(real) => Value::Real(real),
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
