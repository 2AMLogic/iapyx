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
use crate::design::{Code, Diagnostic, Dim, Element, Loc, Section};
use crate::typing::data_type::{
    ArrayDimension, DataType, ElementType, Range, RealType, VectorType,
};
use crate::typing::{signing_only, writes_type, Evaluator};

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

    /// Reads the initializer of a value parameter in a context of `width`
    /// bits (§11.8.2), or on its own where the declaration gives no width.
    /// It is the source of an assignment, which [`Self::expression`] with no
    /// target is not (IEEE 1800-2017 §11.4.14).
    fn expression_in_width(&mut self, node: &SyntaxNode, width: Option<u32>) -> Read;

    /// Resolve a name in a written type at its source position. A failed
    /// lookup with a diagnostic gives `Some(Value::Error)`.
    fn lookup_at(&mut self, name: &str, at: &SyntaxNode) -> Option<Value>;

    /// Reports an error of the design at `node`.
    fn report(&mut self, node: &SyntaxNode, message: String);

    /// Reports a parameter of a type this stage does not read.
    fn unsupported_type(&mut self, node: &SyntaxNode, what: &str);

    /// Reports a typedef of a type this stage does not read, under the row
    /// of the typedefs and not under the parameters.
    fn unsupported_typedef(&mut self, node: &SyntaxNode, what: &str);
}

/// A constant expression's value and the type a parameter can infer from it
/// (IEEE 1364-2005 §3.11; IEEE 1800-2017 §6.20.2).
#[derive(Clone, Debug)]
pub(crate) struct Read {
    pub value: Value,
    pub ty: DataType,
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
    /// A typedef (IEEE 1800-2017 §6.18), held as the local type parameter
    /// it names a type as: `decl` and `default` are its `TYPEDEF_DECL`. It
    /// is no parameter: no override and no `defparam` names it, and the
    /// design holds no object for it.
    pub typedef: bool,
}

/// The nearest typedef hides outer names throughout its scope, but its type
/// is available only after its name (IEEE 1800-2017 §6.18). This includes
/// references in the type being defined, before the name itself.
pub(in crate::elab) fn typedef_order_error(name: &str, declared: Loc, at: Loc) -> Option<String> {
    (declared.unit == at.unit && at.start < declared.start)
        .then(|| format!("the type `{name}` is used before the typedef that declares it"))
}

/// Keep declaration-order errors distinct from errors in the value of a
/// parameter. They apply even in a subroutine that is never called.
pub(in crate::elab) fn early_typedef(at: Loc, message: String) -> Diagnostic {
    Diagnostic::error(Code::Undeclared, at, message).in_section(Section::AggregateTypes)
}

pub(in crate::elab) fn recursive_reference(name: &str) -> String {
    format!("`{name}` is defined in terms of itself: a recursive parameter reference")
}

/// Every parameter of one `parameter` or `localparam` declaration.
pub fn collect(decl: &iapyx_syntax::ast::ParamDecl, header: bool) -> Vec<Declared> {
    let mut declared = Vec::new();
    let lists = if header {
        decl.declarations().collect::<Vec<_>>()
    } else {
        vec![decl.clone()]
    };
    let mut local = false;
    let mut ty = ParamType::Inferred;
    for list in lists {
        let node = list.syntax();
        // A new data type alone inherits the preceding parameter keyword
        // in a parameter port list (IEEE 1800-2017 §6.20.1).
        if let Some(keyword) = list.keyword() {
            local = keyword == "localparam";
        }
        // The parser gives each header entry its own PARAM_DECL. An entry
        // with only an assignment continues the preceding declaration.
        let starts_declaration = node.children_with_tokens().any(|element| {
            !element.is_trivia() && !matches!(element.kind(), ATTRIBUTE | PARAM_ASSIGN)
        });
        if !header || starts_declaration {
            ty = kind_of_declaration(node);
        }
        for assign in node.child_nodes(PARAM_ASSIGN) {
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
        typedef: false,
    }
}

pub(in crate::elab) fn reads_typedef(decl: &ast::TypedefDecl) -> bool {
    !decl.is_forward() && decl.name().is_some()
}

/// The name a typedef gives its type, as the local type parameter the plan
/// reads it as (IEEE 1800-2017 §6.18, §6.20.3): in each instance, and in each
/// generate block, the type is read where the typedef stands, so a bound
/// that names a parameter follows its overrides. `None` for a declaration
/// the plan does not read, which the lowering reports: a forward
/// declaration, which names a type another declaration completes.
pub fn collect_typedef(decl: &ast::TypedefDecl) -> Option<Declared> {
    if !reads_typedef(decl) {
        return None;
    }
    let node = decl.syntax();
    Some(Declared {
        name: super::simple_name(decl.name()?),
        local: true,
        header: false,
        ty: ParamType::Type,
        decl: node.clone(),
        default: Some(node.clone()),
        in_specify: false,
        typedef: true,
    })
}

/// Where a declaration that repeats a name is reported: at the name a typedef
/// declares, which it writes after its type, and at the declaration of a
/// parameter.
pub fn declared_at(declared: &Declared) -> SyntaxNode {
    declared
        .typedef
        .then(|| declared.decl.child_node(NAME))
        .flatten()
        .unwrap_or_else(|| declared.decl.clone())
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
                typedef: false,
            })
        })
        .collect()
}

/// Whether the path of a data type is one identifier, with no scope before
/// it and no select after it. A packed dimension may follow the path (Annex
/// A.2.2.1 `type_identifier { packed_dimension }`).
fn is_one_name(path: &SyntaxNode) -> bool {
    path.child_nodes(PATH_NAME).count() == 1 && path.child_nodes(SELECT).next().is_none()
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
    /// The type of the final value, once its initializer has been read.
    /// Keep the declaration implicit so an override can infer a new type.
    Inferred(Option<DataType>),
    Signing(Sign),
    Real(Element),
    String,
    /// The parameter is a type parameter: its value is a data type.
    Type,
    Integral {
        /// Cache the width so converting each array element need not walk
        /// the packed dimensions again.
        width: u32,
        vector: VectorType,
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

    /// How many elements a value of the type holds: one, or for an unpacked
    /// array the product of its dimensions.
    fn elements(&self) -> usize {
        match self {
            Self::Array {
                left,
                right,
                element,
            } => usize::try_from(left.abs_diff(*right).saturating_add(1))
                .unwrap_or(usize::MAX)
                .saturating_mul(element.elements()),
            _ => 1,
        }
    }

    pub(crate) fn with_value(self, inferred: Option<DataType>) -> Self {
        match self {
            Self::Inferred(_) => Self::Inferred(inferred),
            ty => ty,
        }
    }

    /// The parameter type a written data type makes: an integral type with
    /// its range, a real, a string or an unpacked array of these.
    fn of_data_type(cx: &mut impl Expressions, node: &SyntaxNode, ty: DataType) -> Self {
        let what = match ty {
            DataType::Vector(vector) => {
                return Self::Integral {
                    width: vector.width(),
                    vector,
                };
            }
            DataType::Real(real) => return Self::Real(real_element(real)),
            DataType::String => return Self::String,
            DataType::Error => return Self::Error,
            // An unpacked array type a typedef names (IEEE 1800-2017 §6.18,
            // §6.20.2): an array parameter of its dimensions, the first
            // first, as one written with them after its name is.
            DataType::Array(array) => {
                let mut ty = Self::of_data_type(cx, node, *array.element);
                if matches!(ty, Self::Error) {
                    return Self::Error;
                }
                let mut elements = ty.elements();
                for dim in array.dims.iter().rev() {
                    let Some(range) = parameter_dimension(cx, node, dim, &mut elements) else {
                        return Self::Error;
                    };
                    ty = Self::Array {
                        left: range.left,
                        right: range.right,
                        element: Box::new(ty),
                    };
                }
                return ty;
            }
            // A named type with packed dimensions is reported where its
            // name is read.
            DataType::PackedArray(_) => "a parameter of a packed array of a named type",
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
pub(super) fn design_element(element: ElementType) -> Element {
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

pub(super) fn real_element(real: RealType) -> Element {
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

/// What names the data type being read: a parameter, or a typedef (IEEE
/// 1800-2017 §6.18). A type this stage does not read is reported for what
/// writes it, under its own row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Parameter,
    Typedef,
}

impl Owner {
    /// Reports a name this stage does not resolve as a type.
    fn unresolved_name(self, cx: &mut impl Expressions, at: &SyntaxNode) -> Value {
        match self {
            Self::Parameter => cx.unsupported_type(at, "a parameter of a named type"),
            Self::Typedef => cx.unsupported_typedef(
                at,
                "a typedef of a named type that is no typedef and no type parameter the scope elaborates",
            ),
        }
        Value::Error
    }

    /// Reports a name written with a select or through a scope.
    fn qualified_name(self, cx: &mut impl Expressions, at: &SyntaxNode) -> Value {
        match self {
            Self::Parameter => cx.unsupported_type(at, "a parameter of a named type"),
            Self::Typedef => {
                cx.unsupported_typedef(at, "a typedef of a named type through a scope");
            }
        }
        Value::Error
    }

    /// Report a type the design cannot represent under its owner's section.
    fn unsupported(self, cx: &mut impl Expressions, at: &SyntaxNode, what: &str) -> Value {
        match self {
            Self::Parameter => cx.unsupported_type(at, what),
            Self::Typedef => cx.unsupported_typedef(at, what),
        }
        Value::Error
    }
}

/// What a packed array of a signed type is reported as, wherever it is
/// written: the range after the name of a type makes an unsigned array, and
/// each element keeps the signing of the type (IEEE 1800-2017 §7.4.1).
pub(in crate::elab) const SIGNED_ELEMENTS: &str =
    "a packed array of a signed type named by an identifier";

/// The packed array a range written after the name of a type makes of the
/// type, `nib_t [1:0]` (IEEE 1800-2017 §7.4.1; Annex A.2.2.1
/// `type_identifier { packed_dimension }`). The typing layer reads the whole
/// type, the name with its range, as it reads a vector keyword with one: the
/// range stands before the dimensions of the type named, and the array is
/// unsigned. `Ok(None)` for an array the design does not hold, one of signed
/// elements, and `Err` for a type that was reported.
pub(in crate::elab) fn packed_array_of_named(
    cx: &mut impl Expressions,
    data_type: &SyntaxNode,
) -> Result<Option<crate::design::Type>, ()> {
    match cx.written_type(data_type).ok_or(())? {
        DataType::Error => Err(()),
        ty @ DataType::Vector(_) => match const_fn::elaborated_type(&ty) {
            Some(ty) => Ok(Some(ty)),
            None => {
                cx.report(
                    data_type,
                    "a packed dimension whose bounds are not 64-bit integers".to_owned(),
                );
                Err(())
            }
        },
        _ => Ok(None),
    }
}

/// What a data type that is a name gives: the type the type parameter or
/// the typedef of that name holds, or a report. `None` for a data type that
/// is no name. A report of a name this stage does not resolve stands at `at`.
fn named_type(
    cx: &mut impl Expressions,
    data_type: &SyntaxNode,
    at: &SyntaxNode,
    owner: Owner,
) -> Option<Value> {
    let path = data_type.child_node(PATH_EXPR)?;
    let name = path.child_text(PATH_NAME);
    let package = packaged_name(&path);
    let name = match (name, package) {
        (Some(name), None) if is_one_name(&path) => super::simple_name(name),
        // `pkg::name`: the lookup reads the package from the path.
        (_, Some(name)) => super::simple_name(name),
        // A class-scoped name is not resolved yet.
        _ => return Some(owner.qualified_name(cx, at)),
    };
    let ranged = data_type.child_node(DIMENSION).is_some();
    Some(match cx.lookup_at(&name, &path) {
        // A range after the name makes a packed array of the type.
        Some(Value::Type(_)) if ranged => match packed_array_of_named(cx, data_type) {
            Ok(Some(ty)) => Value::Type(ty),
            Ok(None) => owner.unsupported(cx, at, SIGNED_ELEMENTS),
            Err(()) => Value::Error,
        },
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
        None if package.is_some() => owner.qualified_name(cx, at),
        None => owner.unresolved_name(cx, at),
    })
}

/// The name after `pkg::` in a path that is that name alone, with no select
/// after it (IEEE 1800-2017 §26.3).
fn packaged_name(path: &SyntaxNode) -> Option<&str> {
    let (_, name) = super::qualified(path)?;
    (path.kind() == PATH_EXPR
        && path.child_nodes(PATH_NAME).count() == 2
        && path.child_node(SELECT).is_none())
    .then_some(name)
}

/// The type an instance gives a type parameter as the name of a type with a
/// range after it, `#(.T(word_t [1:0]))` (IEEE 1800-2017 §6.20.3, §7.4.1):
/// a packed array of the type. An expression may stand there, so the parser
/// reads a select of a name; the name decides, and a select of a type that
/// is no range is reported as the dimension it is not. `None` for any other
/// expression, and for a name that is no type.
fn ranged_type_name(cx: &mut impl Expressions, path: &SyntaxNode) -> Option<Value> {
    if path.kind() != PATH_EXPR || path.child_node(SELECT).is_none() {
        return None;
    }
    let name = match (path.child_nodes(PATH_NAME).count(), super::qualified(path)) {
        (1, _) => path.child_text(PATH_NAME)?,
        (2, Some((_, name))) => name,
        _ => return None,
    };
    let name = super::simple_name(name);
    Some(match cx.lookup_at(&name, path)? {
        Value::Type(_) => match packed_array_of_named(cx, path) {
            Ok(Some(ty)) => Value::Type(ty),
            Ok(None) => Owner::Parameter.unsupported(cx, path, SIGNED_ELEMENTS),
            Err(()) => Value::Error,
        },
        // Its own diagnostic was reported where it stands.
        Value::Error => Value::Error,
        _ => return None,
    })
}

/// The data type a type parameter names (IEEE 1800 §6.20.3, §23.10.2): an
/// integer, a real, a string or an event type with its signing and its
/// packed dimensions, or the type another type parameter or a typedef names.
pub(crate) fn data_type(cx: &mut impl Expressions, node: &SyntaxNode) -> Value {
    written_data_type(cx, node, Owner::Parameter)
}

/// The data type a typedef names (IEEE 1800-2017 §6.18), read from its
/// `TYPEDEF_DECL` as a type parameter's is from its data type: an integer, a
/// real, a string or an event type with its signing and its packed
/// dimensions, or the type another typedef or a type parameter names.
///
/// A dimension written after the name makes the type an unpacked array of
/// that type (§6.18, §7.4.2): `typedef logic [3:0] mem_t [0:1];`. The
/// dimensions written stand before the unpacked dimensions of the type
/// named, so `typedef mem_t two_t [2:0];` is an array of three `mem_t`
/// (§7.4.5).
pub(crate) fn typedef_type(cx: &mut impl Expressions, decl: &SyntaxNode) -> Value {
    let element = written_data_type(cx, decl, Owner::Typedef);
    // Every dimension is read, so each reports what is wrong with it.
    let dims: Vec<Option<Dim>> = decl
        .child_nodes(UNPACKED_DIMENSION)
        .map(|dim| typedef_dimension(cx, &dim))
        .collect();
    let (Value::Type(element), Some(mut unpacked)) =
        (element, dims.into_iter().collect::<Option<Vec<Dim>>>())
    else {
        return Value::Error;
    };
    if unpacked.is_empty() {
        return Value::Type(element);
    }
    unpacked.extend(element.unpacked.iter().copied());
    Value::Type(crate::design::Type {
        unpacked,
        ..element
    })
}

/// One dimension written after the name of a typedef, `[msb:lsb]` or
/// `[size]` (IEEE 1800-2017 §7.4.2). A dimension of no fixed size, a dynamic
/// array, a queue or an associative array, is a type the design does not
/// hold yet.
fn typedef_dimension(cx: &mut impl Expressions, dim: &SyntaxNode) -> Option<Dim> {
    let ArrayDimension::Fixed(range) = cx.unpacked_dimension(dim)? else {
        cx.unsupported_typedef(
            dim,
            "a typedef of a dynamic array, a queue or an associative array",
        );
        return None;
    };
    match (i64::try_from(range.left), i64::try_from(range.right)) {
        (Ok(left), Ok(right)) => Some(Dim::new(left, right)),
        _ => {
            cx.report(
                dim,
                "an unpacked dimension whose bounds are not 64-bit integers".to_owned(),
            );
            None
        }
    }
}

fn written_data_type(cx: &mut impl Expressions, node: &SyntaxNode, owner: Owner) -> Value {
    // The parser wraps a data type that is a name once more.
    let mut node = node.clone();
    while let Some(inner) = node.child_node(DATA_TYPE) {
        node = inner;
    }
    if let Some(value) = named_type(cx, &node, &node, owner) {
        return value;
    }
    // A data type that is missing is a syntax error, already reported.
    if node.text().trim().is_empty() {
        return Value::Error;
    }
    let Some(ty) = read_type(cx, &node) else {
        return Value::Error;
    };
    // `type(...)` can supply a whole fixed array. Preserve its dimensions
    // before a typedef adds any outer ones.
    if let Some(ty) = const_fn::elaborated_type(&ty) {
        return Value::Type(ty);
    }
    match ty {
        DataType::Vector(_) => {
            cx.report(
                &node,
                "a packed dimension whose bounds are not 64-bit integers".to_owned(),
            );
            Value::Error
        }
        DataType::Array(_) => {
            owner.unsupported(cx, &node, &format!("the unpacked array type `{ty}`"))
        }
        DataType::Error => Value::Error,
        _ if owner == Owner::Typedef => owner.unsupported(
            cx,
            &node,
            "a typedef of a struct, a union, an enum, a class or a chandle",
        ),
        _ => owner.unsupported(
            cx,
            &node,
            "a type parameter whose data type is a struct, a union, an enum, a class or a chandle",
        ),
    }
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
                match named_type(cx, &typed, node, Owner::Parameter) {
                    Some(Value::Type(ty)) => Some(const_fn::data_type(&ty)),
                    _ => None,
                }
            }
        }
    };
    ty.map_or(ResolvedType::Error, |ty| {
        ResolvedType::of_data_type(cx, node, ty)
    })
}

/// Count one unpacked dimension toward the limit on the whole parameter,
/// whether the dimension is written on the parameter, named or inferred.
fn parameter_dimension(
    cx: &mut impl Expressions,
    at: &SyntaxNode,
    dim: &ArrayDimension,
    elements: &mut usize,
) -> Option<Range> {
    let ArrayDimension::Fixed(range) = dim else {
        cx.unsupported_type(
            at,
            "an array parameter of a dynamic, a queue or an associative dimension",
        );
        return None;
    };
    let count = range
        .checked_len()
        .and_then(|len| usize::try_from(len).ok())
        .and_then(|len| elements.checked_mul(len));
    let Some(count) = count.filter(|&n| n <= MAX_ELEMENTS) else {
        cx.report(
            at,
            format!("an array parameter with more than {MAX_ELEMENTS} elements"),
        );
        return None;
    };
    *elements = count;
    Some(*range)
}

/// A typed pattern supplies the inferred parameter's dimensions (§10.9).
/// Check its prefix in the source scope before allocating the pattern.
fn check_inferred_pattern(cx: &mut impl Expressions, pattern: &SyntaxNode) -> Option<()> {
    let prefix = cx.written_type(&pattern.child_node(DATA_TYPE)?)?;
    if let DataType::Array(array) = prefix {
        let mut elements = 1;
        for dim in array.shape().0 {
            parameter_dimension(cx, pattern, dim, &mut elements)?;
        }
    }
    Some(())
}

/// Resolve packed bounds in the declaring scope before evaluating the value.
pub(crate) fn resolve_param_type(
    cx: &mut impl Expressions,
    ty: &ParamType,
    node: &SyntaxNode,
) -> ResolvedType {
    match ty {
        ParamType::Inferred => ResolvedType::Inferred(None),
        ParamType::Type => ResolvedType::Type,
        ParamType::Signing(sign) => ResolvedType::Signing(*sign),
        ParamType::Written(list) => resolve_written(cx, list, node),
        ParamType::Array { element, dims } => {
            // In an unpacked array, implicit elements are scalar logic even
            // when a signing is written.
            let mut ty = match element.as_ref() {
                ParamType::Inferred => {
                    ResolvedType::of_data_type(cx, node, DataType::vector(1, Sign::Unsigned))
                }
                ParamType::Signing(sign) => {
                    ResolvedType::of_data_type(cx, node, DataType::vector(1, *sign))
                }
                element => resolve_param_type(cx, element, node),
            };
            if matches!(ty, ResolvedType::Error) {
                return ResolvedType::Error;
            }
            // The element is an array itself when a typedef names one.
            let mut elements = ty.elements();
            for dim in dims.iter().rev() {
                let Some(dimension) = cx.unpacked_dimension(dim) else {
                    return ResolvedType::Error;
                };
                let Some(range) = parameter_dimension(cx, dim, &dimension, &mut elements) else {
                    return ResolvedType::Error;
                };
                ty = ResolvedType::Array {
                    left: range.left,
                    right: range.right,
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

/// Whether an expression is one name with no select.
fn is_a_name(node: &SyntaxNode) -> bool {
    // The parser may wrap an expression in more than one `EXPR` node.
    let mut node = node.clone();
    while node.kind() == EXPR {
        let Some(inner) = node.children().next() else {
            return false;
        };
        node = inner;
    }
    crate::elab::expr::simple_name(&node).is_some()
}

/// The value a default or an instance override gives a parameter, in the
/// parameter's type. Return the initializer's type alongside the value
/// when the parameter has no written type (IEEE 1800-2017 §6.20.2).
pub(crate) fn evaluate(
    cx: &mut impl Expressions,
    node: &SyntaxNode,
    ty: &ResolvedType,
    of: Subject,
) -> (Value, Option<DataType>) {
    evaluate_value(cx, node, ty, of, false)
}

/// Read a defparam in its source scope. Defer conversion to an integral type
/// until the target's declared range is resolved again.
pub(super) fn evaluate_defparam(
    cx: &mut impl Expressions,
    node: &SyntaxNode,
    ty: &ResolvedType,
    of: Subject,
) -> (Value, Option<DataType>) {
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
) -> (Value, Option<DataType>) {
    let plain = |value| (value, None);
    let (name, module) = of;
    let takes_a_type = format!("the type parameter `{name}` of `{module}` takes a data type");
    let inner = const_fn::through_paren(node);
    let form = inner.kind();
    match ty {
        // Still check the initializer. Where the declaration would give a
        // tagged expression or an assignment pattern its type (§10.8, §11.9,
        // §10.9), preserve the failed target so it cannot be mistaken for an
        // absent one: the type has reported why it failed, and a pattern read
        // with no type would be reported as standing where nothing gives it
        // one.
        ResolvedType::Error => {
            if Evaluator::reaches_tagged(node)
                || Evaluator::reaches_assignment_pattern(node)
                || Evaluator::has_array_concatenation(node)
            {
                cx.expression(node, Some(&DataType::Error));
            } else {
                cx.expression_in_width(node, None);
            }
            plain(Value::Error)
        }
        ResolvedType::Type => match form {
            DATA_TYPE => plain(data_type(cx, node)),
            _ => {
                if let Some(array) = ranged_type_name(cx, &inner) {
                    return plain(array);
                }
                // `pkg::T` names a type as `T` does (§26.3).
                if let Some(name) = packaged_name(&inner) {
                    let name = super::simple_name(name);
                    if let Some(Value::Type(ty)) = cx.lookup_at(&name, &inner) {
                        return plain(Value::Type(ty));
                    }
                }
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
        _ if Evaluator::reaches_assignment_pattern(node)
            || matches!(ty, ResolvedType::Array { .. })
                && Evaluator::has_array_concatenation(node) =>
        {
            // A pattern or unpacked concatenation takes its shape from the
            // declaration, including for an override read in the parent's
            // scope. Conditional arms and delay corners inherit it (§10.8).
            let target = const_fn::declared_parameter_type(ty);
            plain(cx.expression(node, target.as_ref()).value)
        }
        ResolvedType::Array { .. } => {
            let Read { value, ty: source } = cx.expression_in_width(node, None);
            match value {
                Value::Array { .. } => {
                    // A whole array needs equivalent element types before
                    // conversion maps its bounds by position (§6.22, §7.6).
                    let target = const_fn::declared_parameter_type(ty)
                        .expect("an array parameter has a declared element type");
                    if !target.accepts_aggregate_assignment(&source) {
                        cx.report(
                            node,
                            format!(
                                "an array of type `{source}` cannot be assigned to an array \
                                 parameter of type `{target}`"
                            ),
                        );
                        return plain(Value::Error);
                    }
                    plain(convert(cx, value, ty, node))
                }
                Value::Error => plain(Value::Error),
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
            let infer = matches!(ty, ResolvedType::Inferred(_));
            if infer && form == TYPED_ASSIGN_PATTERN && check_inferred_pattern(cx, &inner).is_none()
            {
                return plain(Value::Error);
            }
            let width = ty.width();
            let Read { value, ty: source } = cx.expression_in_width(node, width);
            let inferred = infer.then_some(source);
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
                // An explicit pattern type supplies the dimensions and
                // element type even when the declaration omits them (§10.9).
                Value::Array { .. } if form != TYPED_ASSIGN_PATTERN || inferred.is_none() => {
                    let report = format!(
                        "the value parameter `{name}` of `{module}` takes an expression, not an array"
                    );
                    cx.report(node, report);
                    Value::Error
                }
                value if defer_integral_conversion && width.is_some() => value,
                value => convert(cx, value, ty, node),
            };
            // Preserve unknown bits of a two-state expression in the
            // corresponding four-state vector (§6.11.2).
            let inferred = inferred.map(|ty| match &value {
                Value::Int(bits, _) if !bits.is_two_state() => ty.four_state_vector().unwrap_or(ty),
                _ => ty,
            });
            (value, inferred)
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
        ResolvedType::Inferred(_) => value,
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
        ResolvedType::Integral { width, vector } => to_integer(
            cx,
            value,
            *width,
            vector.sign,
            vector.element.is_two_state(),
            node,
        ),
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
