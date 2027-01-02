//! The built-in methods of a string and of an enum value, read in a
//! constant expression (IEEE 1800-2017 §6.16.1 to §6.16.15, §6.19.5), the
//! methods of a dynamic array and of a queue (§7.5.3, §7.10.2), and the
//! methods of an associative array (§7.9): `num` and `size`, `exists`,
//! `delete`, and `first`, `last`, `next` and `prev`, which find a key. The
//! methods that reduce an array of any kind to one value (§7.12.3) are in
//! `reductions.rs`.
//!
//! A method is called on a value: `s.len()`, `s.compare(t)`, `e.next`,
//! `e.next(2)`. Each argument is read in the type of the method's formal
//! argument and converted to it, as an argument of a function is. The
//! methods that write their string, `putc` and the `itoa`, `hextoa`,
//! `octtoa`, `bintoa` and `realtoa` methods, give no value: a constant
//! function calls one as a statement, and it gives the string it is called
//! on its new value (`Frame::string_method` in `const_fn.rs`). The methods
//! that write an array, `delete`, `insert`, `push_front` and `push_back`,
//! and the pops, which also give the element they remove, are read the
//! same way (`Frame::array_call` there, and `array_written` here).

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::{ArrayDimension, DataType, ElementType, EnumType, VectorType};
use crate::typing::evaluator::{Context, Evaluated, Evaluator, SELF};
use crate::typing::expr::{contains_call, value_selections, whole_expression, ReadPath};
use crate::typing::reductions::Reduction;
use crate::typing::scope::{identifier_key, Binding};
use crate::typing::value::{AggregateSize, Value};

/// A method of a string value (IEEE 1800-2017 §6.16.1 to §6.16.15).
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
    /// `putc` (§6.16.2).
    Putc,
    /// `itoa`, `hextoa`, `octtoa` and `bintoa` (§6.16.11 to §6.16.14).
    Itoa,
    Hextoa,
    Octtoa,
    Bintoa,
    /// `realtoa` (§6.16.15).
    Realtoa,
}

/// A method of an enum value (IEEE 1800-2017 §6.19.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnumMethod {
    First,
    Last,
    Next,
    Prev,
    Num,
    Name,
}

/// A method of a dynamic array, of a queue or of an associative array (IEEE
/// 1800-2017 §7.5.3, §7.8, §7.10.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrayMethod {
    Size,
    Delete,
    Insert,
    PopFront,
    PopBack,
    PushFront,
    PushBack,
    /// `num`, `exists`, and the methods that find a key, `first`, `last`,
    /// `next` and `prev`, of an associative array alone (§7.8).
    Num,
    Exists,
    First,
    Last,
    Next,
    Prev,
}

impl ArrayMethod {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "size" => Self::Size,
            "delete" => Self::Delete,
            "insert" => Self::Insert,
            "pop_front" => Self::PopFront,
            "pop_back" => Self::PopBack,
            "push_front" => Self::PushFront,
            "push_back" => Self::PushBack,
            "num" => Self::Num,
            "exists" => Self::Exists,
            "first" => Self::First,
            "last" => Self::Last,
            "next" => Self::Next,
            "prev" => Self::Prev,
            _ => return None,
        })
    }

    /// Whether the method is one an associative array alone has (§7.8).
    fn associative_only(self) -> bool {
        matches!(
            self,
            Self::Num | Self::Exists | Self::First | Self::Last | Self::Next | Self::Prev
        )
    }

    /// Whether the method finds a key of an associative array and writes
    /// it into its argument, giving whether it found one (IEEE 1800-2017
    /// §7.8): `first`, `last`, `next` and `prev`.
    fn iterates(self) -> bool {
        matches!(self, Self::First | Self::Last | Self::Next | Self::Prev)
    }

    /// Whether `first`, `last`, `next` or `prev` of an associative array is
    /// written: the frame of a constant function is asked for it before the
    /// method is read, as it writes the variable that is its argument.
    pub(crate) fn iterates_name(name: &str) -> bool {
        Self::from_name(name).is_some_and(|method| method.iterates())
    }

    /// The method of a dynamic array, of a queue or of an associative array
    /// `name` writes, when its name is one: a constant function looks for
    /// it before it reads the array the method is called on.
    pub(crate) fn writes_name(name: &str) -> bool {
        Self::from_name(name).is_some_and(|method| method.writes())
    }

    /// Whether the method writes the array it is called on (§7.8, §7.10.2;
    /// the `delete` of a dynamic array).
    pub(crate) fn writes(self) -> bool {
        !matches!(
            self,
            Self::Size
                | Self::Num
                | Self::Exists
                | Self::First
                | Self::Last
                | Self::Next
                | Self::Prev
        )
    }

    /// Whether the method gives the element it removes.
    pub(crate) fn pops(self) -> bool {
        matches!(self, Self::PopFront | Self::PopBack)
    }

    /// Whether `pop_front` or `pop_back` is written: the two are looked
    /// for in the frame of a constant function before the value the method
    /// is called on is read.
    pub(crate) fn pops_name(name: &str) -> bool {
        Self::from_name(name).is_some_and(|method| method.pops())
    }

    /// The methods of the dimension `name` names: `size` and `delete` of a
    /// dynamic array, the seven of a queue, and `num`, `size`, `exists`,
    /// `delete`, `first`, `last`, `next` and `prev` of an associative array
    /// (IEEE 1800-2017 §7.9), where `size` gives what `num` gives (§7.9.1).
    fn of(dimension: &ArrayDimension, name: &str) -> Option<Self> {
        match dimension {
            ArrayDimension::Dynamic => {
                Self::from_name(name).filter(|method| matches!(method, Self::Size | Self::Delete))
            }
            ArrayDimension::Queue { .. } => {
                Self::from_name(name).filter(|method| !method.associative_only())
            }
            ArrayDimension::Fixed(_) => None,
            ArrayDimension::Any | ArrayDimension::Associative(_) => {
                Self::from_name(name).filter(|method| {
                    method.associative_only() || matches!(method, Self::Size | Self::Delete)
                })
            }
        }
    }
}

/// Whether a value of type `ty` is an associative array with the wildcard
/// index type `*` (IEEE 1800-2017 §7.8.1), whose keys are integral values of
/// no one type.
pub(crate) fn wildcard_index(ty: &DataType) -> bool {
    matches!(
        ty.array().and_then(|array| array.dims.first()),
        Some(ArrayDimension::Any)
    )
}

/// What a method of an array is called on, for the diagnostics: an
/// associative array, a fixed-size array, or a dynamic array or a queue,
/// which share their methods' diagnostics.
pub(crate) fn array_receiver(receiver: &DataType) -> &'static str {
    match receiver.array().and_then(|array| array.dims.first()) {
        Some(ArrayDimension::Any | ArrayDimension::Associative(_)) => "an associative array",
        Some(ArrayDimension::Fixed(_)) => "a fixed-size array",
        _ => "a dynamic array or a queue",
    }
}

/// A built-in method of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    String(StringMethod),
    Enum(EnumMethod),
    Array(ArrayMethod),
    /// A reduction of an array of any kind (§7.12.3).
    Reduction(Reduction),
}

/// A call suffix and its optional argument list (IEEE 1800-2017 Annex A.8.2),
/// on a path or on an expression (Annex A.8.1).
pub(crate) struct MethodCall<'a> {
    /// The whole call, where a wrong count of arguments is reported.
    pub(crate) node: &'a SyntaxNode,
    /// The list of the arguments, `None` where the call writes none.
    pub(crate) args: Option<ast::ArgList>,
}

impl<'a> From<&'a ast::Call> for MethodCall<'a> {
    fn from(call: &'a ast::Call) -> Self {
        Self {
            node: call.syntax(),
            args: call.args(),
        }
    }
}

impl<'a> From<&'a ast::MemberExpr> for MethodCall<'a> {
    fn from(member: &'a ast::MemberExpr) -> Self {
        Self {
            node: member.syntax(),
            args: member.args(),
        }
    }
}

impl<'a> MethodCall<'a> {
    pub(super) fn bare(name: &'a SyntaxNode) -> Self {
        Self {
            node: name,
            args: None,
        }
    }

    /// Does this suffix call a method or select a data member?
    pub(super) fn calls_method(&self, ty: &DataType) -> bool {
        self.args.is_some()
            || self.with_clause().is_some()
            || matches!(
                ty,
                DataType::String | DataType::Enum(_) | DataType::Array(_)
            )
    }

    pub(super) fn with_clause(&self) -> Option<SyntaxNode> {
        self.node.child_node(SyntaxKind::WITH_CLAUSE)
    }

    /// The arguments as written.
    pub(crate) fn arguments(&self) -> Vec<ast::Arg> {
        self.args.iter().flat_map(|args| args.args()).collect()
    }
}

/// A formal argument of a method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Formal {
    Int,
    /// The `integer` of the methods that write an integer (§6.16.11 to
    /// §6.16.14).
    Integer,
    /// The `byte` of `putc` (§6.16.2).
    Byte,
    /// The `real` of `realtoa` (§6.16.15).
    Real,
    String,
    /// An element of the array the method is called on: the item `insert`,
    /// `push_front` and `push_back` add (§7.10.2).
    Element,
    /// The key an associative array is indexed by (§7.8): the type in its
    /// brackets, or, for the wildcard `*`, any integral value, read on its
    /// own.
    Index,
}

impl Formal {
    fn data_type(self, receiver: &DataType) -> DataType {
        match self {
            Formal::Int => DataType::int(),
            Formal::Integer => DataType::integer(),
            Formal::Byte => DataType::Vector(VectorType::scalar(ElementType::Byte)),
            Formal::Real => DataType::real(),
            Formal::String => DataType::String,
            Formal::Element => receiver
                .array()
                .map(|array| array.element_type())
                .unwrap_or(DataType::Error),
            Formal::Index => match receiver.array().and_then(|array| array.dims.first()) {
                Some(ArrayDimension::Associative(index)) => (**index).clone(),
                _ => DataType::Error,
            },
        }
    }

    fn name(self, receiver: &DataType) -> String {
        match self {
            Formal::Int => "an `int`".to_owned(),
            Formal::Integer => "an `integer`".to_owned(),
            Formal::Byte => "a `byte`".to_owned(),
            Formal::Real => "a `real`".to_owned(),
            Formal::String => "a `string`".to_owned(),
            Formal::Element => format!("an element of its type `{}`", self.data_type(receiver)),
            Formal::Index => match self.data_type(receiver) {
                DataType::Error => "an integral index".to_owned(),
                index => format!("an index of type `{index}`"),
            },
        }
    }

    /// The key of an associative array with the wildcard index type `*` is
    /// read on its own and shall be integral (IEEE 1800-2017 §7.8).
    fn any_integral(self, receiver: &DataType) -> bool {
        self == Self::Index && wildcard_index(receiver)
    }
}

impl StringMethod {
    /// The method of a string a name writes. Name resolution reads the
    /// same names, so they are listed here once.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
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
            "putc" => Self::Putc,
            "itoa" => Self::Itoa,
            "hextoa" => Self::Hextoa,
            "octtoa" => Self::Octtoa,
            "bintoa" => Self::Bintoa,
            "realtoa" => Self::Realtoa,
            _ => return None,
        })
    }

    /// Whether the method writes the string it is called on and gives no
    /// value of its own (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15).
    pub(crate) fn writes(self) -> bool {
        matches!(
            self,
            Self::Putc | Self::Itoa | Self::Hextoa | Self::Octtoa | Self::Bintoa | Self::Realtoa
        )
    }
}

impl EnumMethod {
    /// The method of an enum value a name writes, which name resolution
    /// reads as well.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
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

    pub(super) fn type_query(name: &str) -> Option<Self> {
        Self::from_name(name)
            .filter(|method| matches!(method, Self::First | Self::Last | Self::Num))
    }
}

/// The method of a string that `name` writes, when it is one that writes
/// the string it is called on and gives no value: `putc` (IEEE 1800-2017
/// §6.16.2) or `itoa`, `hextoa`, `octtoa`, `bintoa` or `realtoa` (§6.16.11
/// to §6.16.15). Its name alone tells it, so a statement of a constant
/// function finds it before the type of the string it is called on is read.
pub(crate) fn writing_method(name: &SyntaxNode) -> Option<StringMethod> {
    let text = identifier_key(name.first_token_text()?);
    StringMethod::from_name(text).filter(|method| method.writes())
}

/// The method of a value of type `ty` that `name` writes, when it is one.
pub(crate) fn method_of(ty: &DataType, name: &str) -> Option<Method> {
    match ty {
        DataType::String => StringMethod::from_name(name).map(Method::String),
        DataType::Enum(_) => EnumMethod::from_name(name).map(Method::Enum),
        DataType::Array(array) => Reduction::from_name(name)
            .map(Method::Reduction)
            .or_else(|| {
                let found = ArrayMethod::of(array.dims.first()?, name)?;
                Some(Method::Array(found))
            }),
        _ => None,
    }
}

/// Whether a value of type `ty` has no method at all, so that a call of a
/// name on one is an error: an integral type that is no enum, a real, a
/// struct or union, and a chandle (IEEE 1800-2017 §6, §7.2, §7.3). An event
/// has `triggered` (§15.5.3), which is not read, and a type the resolver did
/// not resolve is not known.
pub(crate) fn has_no_methods(ty: &DataType) -> bool {
    matches!(
        ty,
        DataType::Vector(_)
            | DataType::PackedArray(_)
            | DataType::Real(_)
            | DataType::Struct(_)
            | DataType::Chandle
    )
}

impl Method {
    pub(crate) fn name(self) -> &'static str {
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
            Method::String(StringMethod::Putc) => "putc",
            Method::String(StringMethod::Itoa) => "itoa",
            Method::String(StringMethod::Hextoa) => "hextoa",
            Method::String(StringMethod::Octtoa) => "octtoa",
            Method::String(StringMethod::Bintoa) => "bintoa",
            Method::String(StringMethod::Realtoa) => "realtoa",
            Method::Enum(EnumMethod::First) => "first",
            Method::Enum(EnumMethod::Last) => "last",
            Method::Enum(EnumMethod::Next) => "next",
            Method::Enum(EnumMethod::Prev) => "prev",
            Method::Enum(EnumMethod::Num) => "num",
            Method::Enum(EnumMethod::Name) => "name",
            Method::Array(ArrayMethod::Size) => "size",
            Method::Array(ArrayMethod::Delete) => "delete",
            Method::Array(ArrayMethod::Insert) => "insert",
            Method::Array(ArrayMethod::PopFront) => "pop_front",
            Method::Array(ArrayMethod::PopBack) => "pop_back",
            Method::Array(ArrayMethod::PushFront) => "push_front",
            Method::Array(ArrayMethod::PushBack) => "push_back",
            Method::Array(ArrayMethod::Num) => "num",
            Method::Array(ArrayMethod::Exists) => "exists",
            Method::Array(ArrayMethod::First) => "first",
            Method::Array(ArrayMethod::Last) => "last",
            Method::Array(ArrayMethod::Next) => "next",
            Method::Array(ArrayMethod::Prev) => "prev",
            Method::Reduction(reduction) => reduction.name(),
        }
    }

    /// The method of a string that writes its string, when it is one.
    pub(crate) fn writes(self) -> Option<StringMethod> {
        match self {
            Method::String(method) if method.writes() => Some(method),
            _ => None,
        }
    }

    /// The method of an array that writes it, when it is one.
    pub(crate) fn array_write(self) -> Option<ArrayMethod> {
        match self {
            Method::Array(method) if method.writes() => Some(method),
            _ => None,
        }
    }

    /// The method of an associative array that finds a key and writes it
    /// into its argument, when it is one (IEEE 1800-2017 §7.8).
    pub(crate) fn array_iterates(self) -> Option<ArrayMethod> {
        match self {
            Method::Array(method) if method.iterates() => Some(method),
            _ => None,
        }
    }

    /// Whether the method, called on a value of type `receiver`, has a
    /// formal argument that may not be left out.
    pub(crate) fn takes_arguments(self, receiver: &DataType) -> bool {
        self.formals_of(receiver)
            .iter()
            .any(|(_, optional)| !optional)
    }

    /// What the method is called on, for the diagnostics.
    fn receiver(self, receiver: &DataType) -> &'static str {
        match self {
            Method::String(_) => "a string",
            Method::Enum(_) => "an enum",
            Method::Array(_) | Method::Reduction(_) => array_receiver(receiver),
        }
    }

    /// The formal arguments the method takes whatever it is called on, the
    /// optional ones last, and whether each may be left out (IEEE 1800-2017
    /// §6.16.2, §6.16.3, §6.16.6 to §6.16.8, §6.16.11 to §6.16.15, §6.19.5,
    /// §7.8, §7.10.2).
    fn formals(self) -> &'static [(Formal, bool)] {
        match self {
            Method::String(StringMethod::Getc) => &[(Formal::Int, false)],
            Method::String(StringMethod::Compare | StringMethod::Icompare) => {
                &[(Formal::String, false)]
            }
            Method::String(StringMethod::Substr) => &[(Formal::Int, false); 2],
            Method::String(StringMethod::Putc) => &[(Formal::Int, false), (Formal::Byte, false)],
            Method::String(
                StringMethod::Itoa
                | StringMethod::Hextoa
                | StringMethod::Octtoa
                | StringMethod::Bintoa,
            ) => &[(Formal::Integer, false)],
            Method::String(StringMethod::Realtoa) => &[(Formal::Real, false)],
            Method::Enum(EnumMethod::Next | EnumMethod::Prev) => &[(Formal::Int, true)],
            Method::Array(ArrayMethod::Delete) => &[(Formal::Int, true)],
            Method::Array(
                ArrayMethod::Exists
                | ArrayMethod::First
                | ArrayMethod::Last
                | ArrayMethod::Next
                | ArrayMethod::Prev,
            ) => &[(Formal::Index, false)],
            _ => &[],
        }
    }

    /// The formal arguments of the method called on a value of type
    /// `receiver`: the ones it takes whatever it is called on; for
    /// `insert`, `push_front` and `push_back` the item the queue takes, of
    /// the queue's element type; and no index for the `delete` of a dynamic
    /// array, where the `delete` of a queue takes an `int` and that of an
    /// associative array a key of its index type (IEEE 1800-2017 §7.5.3,
    /// §7.8, §7.10.2).
    fn formals_of(self, receiver: &DataType) -> Vec<(Formal, bool)> {
        match self {
            Method::Array(ArrayMethod::Insert) => {
                vec![(Formal::Int, false), (Formal::Element, false)]
            }
            Method::Array(ArrayMethod::PushFront | ArrayMethod::PushBack) => {
                vec![(Formal::Element, false)]
            }
            Method::Array(ArrayMethod::Delete) => {
                match receiver.array().and_then(|array| array.dims.first()) {
                    Some(ArrayDimension::Dynamic) => Vec::new(),
                    Some(ArrayDimension::Any | ArrayDimension::Associative(_)) => {
                        vec![(Formal::Index, true)]
                    }
                    _ => self.formals().to_vec(),
                }
            }
            _ => self.formals().to_vec(),
        }
    }

    /// The result type of a method (§6.16.1 to §6.16.10, §6.19.5, §7.5.3,
    /// §7.8, §7.10.2). `first`, `last`, `next` and `prev` return the receiver's
    /// enum type, `pop_front` and `pop_back` the element type of their
    /// queue, and a method that writes its string or its array returns
    /// `void`. A reduction gives the element type where no `with` clause
    /// gives another (§7.12.3).
    fn result_type(self, receiver: &DataType) -> DataType {
        match self {
            Method::String(method) if method.writes() => DataType::Void,
            Method::Array(method) if method.writes() && !method.pops() => DataType::Void,
            Method::Array(ArrayMethod::PopFront | ArrayMethod::PopBack) | Method::Reduction(_) => {
                receiver
                    .array()
                    .map(|array| array.element_type())
                    .unwrap_or(DataType::Error)
            }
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
            Method::Array(_) | Method::String(_) => DataType::int(),
        }
    }
}

impl Evaluator<'_> {
    /// A method of a value (IEEE 1800-2017 §6.16, §6.19.5): `receiver` is
    /// the value the method is called on and `name` where the method is
    /// written. `call` is the call, with its arguments, when the method is
    /// written with parentheses. Omitting the list supplies no arguments.
    pub(super) fn method_call(
        &mut self,
        mut receiver: Evaluated,
        method: Method,
        name: &SyntaxNode,
        call: MethodCall<'_>,
        want: bool,
        receiver_path: Option<&ReadPath<'_>>,
    ) -> Evaluated {
        if let Method::Reduction(reduction) = method {
            return self.reduce(receiver, reduction, name, &call, want);
        }
        let ty = method.result_type(&receiver.ty);
        if let Err(reported) = self.check_method_clause(method, &call) {
            return reported;
        }
        // An associative array with the wildcard index type shall not be
        // used with a method that gives an index (IEEE 1800-2017 §7.8.1):
        // its keys have no one type for the variable that takes one. The
        // rule is the receiver's, so it comes before any check of the
        // arguments, as a name that is no method of its receiver does.
        if let Some(iterating) = method.array_iterates() {
            if wildcard_index(&receiver.ty) {
                return self.error(
                    name.text_range(),
                    format!(
                        "the `{}` method gives an index, and shall not be used with an \
                         associative array with the wildcard index type `*`",
                        Method::Array(iterating).name()
                    ),
                );
            }
        }
        // An iterator writes its argument. Check its type without reading
        // its value, then let the frame resolve the writable selection once.
        let iterating = method.array_iterates();
        let values = if call.args.is_some() {
            self.method_arguments(method, &receiver.ty, &call, want && iterating.is_none())
        } else {
            self.no_arguments(method, &receiver.ty, name)
        };
        let values = match values {
            Ok(values) => values,
            Err(reported) => return reported,
        };
        if let Some(iterating) = iterating {
            return self.iterate_from_frame(iterating, &call, name, &receiver, receiver_path, want);
        }
        if !want {
            return Evaluated::new(ty, None);
        }
        // Writing methods are valid as statements, but cannot supply a value
        // (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15).
        if method.writes().is_some() {
            return self.error(
                name.text_range(),
                format!(
                    "the `{}` method of a string gives no value: it writes the string \
                     it is called on, and is called as a statement",
                    method.name()
                ),
            );
        }
        if let Some(array_method) = method.array_write() {
            // A constant function calls a method that writes an array as a
            // statement, and reads a pop as the whole of the value an
            // assignment, a `return` or a condition takes
            // (`Frame::array_call` in `const_fn.rs`), and as an operand of a
            // larger expression while the expression is read (`pops`), with
            // its parentheses or without them (IEEE 1800-2017 Annex A.8.2).
            // What reaches here is a pop of a queue no variable of the
            // function holds, or a method that gives no value.
            // A pop is read nowhere else: as an operand of a larger
            // expression its write would be passed over in silence, and
            // outside a constant function no variable holds the queue.
            let construct = if self.scope.is_constant_function() {
                format!(
                    "the `{}` method of a queue as an operand of a larger expression \
                     in a constant function",
                    method.name()
                )
            } else {
                format!(
                    "the `{}` method of a queue, which writes it, outside a constant \
                     function",
                    method.name()
                )
            };
            return if array_method.pops() {
                self.unsupported(name.text_range(), construct)
            } else {
                self.error(
                    name.text_range(),
                    gives_no_value(array_method, &receiver.ty),
                )
            };
        }
        if let Some(path) = receiver_path {
            receiver = path.read(self);
            if receiver.ty == DataType::Error {
                return receiver;
            }
        }
        let result = match method {
            Method::String(string) => receiver
                .value
                .as_ref()
                .map(|value| string_result(string, &text_of(value), &values)),
            Method::Enum(method) => {
                let DataType::Enum(enumeration) = &receiver.ty else {
                    return Self::poison();
                };
                enum_result(enumeration, method, receiver.value.as_ref(), &values)
            }
            Method::Array(method) => array_result(method, receiver.value.as_ref(), &values),
            Method::Reduction(_) => unreachable!("a reduction is read above"),
        };
        Evaluated::new(ty, result)
    }

    /// Of the implemented methods, the reductions of an array alone accept a
    /// `with` clause, which they read themselves (IEEE 1800-2017 Annex
    /// A.8.2, §7.12).
    pub(super) fn check_method_clause(
        &mut self,
        method: Method,
        call: &MethodCall<'_>,
    ) -> Result<(), Evaluated> {
        if let Some(clause) = call.with_clause() {
            return Err(self.error(
                clause.text_range(),
                format!("`{}` does not accept a `with` clause", method.name()),
            ));
        }
        Ok(())
    }

    /// The arguments of `method` written without its parentheses on a value
    /// of type `receiver`, at `name`: none, the list being optional (IEEE
    /// 1800-2017 Annex A.8.2). `Err` is the error of a method with a formal
    /// argument that may not be left out, as `push_back` has.
    pub(crate) fn no_arguments(
        &mut self,
        method: Method,
        receiver: &DataType,
        name: &SyntaxNode,
    ) -> Result<Vec<Option<Value>>, Evaluated> {
        if method.takes_arguments(receiver) {
            return Err(self.error(
                name.text_range(),
                format!(
                    "`{}` is a method of {}: call it with parentheses and its required arguments",
                    method.name(),
                    method.receiver(receiver)
                ),
            ));
        }
        Ok(Vec::new())
    }

    /// The arguments of the call `call` of `method`, each read in the type
    /// of the formal argument it is passed to and converted to it: checked
    /// for their count, that none is empty or named, and for its type.
    /// A value is `None` when the argument has none. `Err` is what was
    /// reported.
    pub(crate) fn method_arguments(
        &mut self,
        method: Method,
        receiver: &DataType,
        call: &MethodCall<'_>,
        want: bool,
    ) -> Result<Vec<Option<Value>>, Evaluated> {
        self.method_argument_count(method, receiver, call)?;
        let args = call.arguments();
        let formals = method.formals_of(receiver);
        let mut values = Vec::with_capacity(args.len());
        for (argument, &(formal, _)) in args.iter().zip(&formals) {
            let errors = self.diags.error_count();
            let Some(value) = self.method_argument(method, receiver, formal, argument, want) else {
                return Err(Self::poison());
            };
            if formal == Formal::Index && want && value.is_none() {
                return Err(self.missing_assoc_key(argument.syntax().text_range(), errors));
            }
            values.push(value);
        }
        Ok(values)
    }

    /// In the declaration walk, also check braces whose target is an
    /// unpacked array, such as a row appended to a queue (§7.10.2, §10.10).
    pub(super) fn check_method_actuals(
        &mut self,
        method: Method,
        receiver: &DataType,
        call: &MethodCall<'_>,
    ) -> Result<(), Evaluated> {
        self.method_argument_count(method, receiver, call)?;
        for (argument, (formal, _)) in call.arguments().iter().zip(method.formals_of(receiver)) {
            if formal == Formal::Element
                && formal.data_type(receiver).array().is_some()
                && argument
                    .expr()
                    .as_ref()
                    .and_then(ast::Expr::node)
                    .is_some_and(Self::has_array_concatenation)
            {
                self.method_argument(method, receiver, formal, argument, false)
                    .ok_or_else(Self::poison)?;
            }
        }
        Ok(())
    }

    /// The count of the arguments of the call `call` of `method`, and that
    /// none is empty, told without reading any. `Err` is what was reported.
    pub(crate) fn method_argument_count(
        &mut self,
        method: Method,
        receiver: &DataType,
        call: &MethodCall<'_>,
    ) -> Result<(), Evaluated> {
        let node = call.node;
        let what = method.name();
        let args = call.arguments();
        let formals = method.formals_of(receiver);
        let required = formals.iter().filter(|(_, optional)| !optional).count();
        // The parser represents a final omitted argument by its comma alone.
        let trailing = call
            .args
            .as_ref()
            .is_some_and(|list| list.has_trailing_comma());
        let count = args.len() + usize::from(trailing);
        if !(required..=formals.len()).contains(&count) {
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
            return Err(self.error(
                node.text_range(),
                format!(
                    "the `{what}` method of {} {takes}, not {count}",
                    method.receiver(receiver)
                ),
            ));
        }
        if trailing || args.iter().any(ast::Arg::is_empty) {
            return Err(self.error(
                node.text_range(),
                format!("the `{what}` method takes no empty argument"),
            ));
        }
        Ok(())
    }

    /// A key iterator writes through the frame of a constant function.
    /// Outside one, a type-only read still checks its writable argument.
    fn iterate_from_frame(
        &mut self,
        method: ArrayMethod,
        call: &MethodCall<'_>,
        name: &SyntaxNode,
        receiver: &Evaluated,
        receiver_path: Option<&ReadPath<'_>>,
        want: bool,
    ) -> Evaluated {
        match self.iterator {
            Some(iterate) => iterate(self, method, call, name, receiver, receiver_path, want),
            None if !want => {
                let Ok(path) = self.iterator_target(method, call) else {
                    return Self::poison();
                };
                let declared = self.type_of_write_target(&path);
                if declared == DataType::Error {
                    return Self::poison();
                }
                // The wildcard index type is refused where the method is
                // read (`method_call`, §7.8.1): an index type is declared.
                if let Some(ArrayDimension::Associative(index)) =
                    receiver.ty.array().and_then(|array| array.dims.first())
                {
                    if !self.check_iterator_assignment(method, &path, &declared, index) {
                        return Self::poison();
                    }
                }
                Evaluated::new(DataType::int(), None)
            }
            None => self.unsupported(
                name.text_range(),
                format!(
                    "the `{}` method of an associative array outside a constant function",
                    Method::Array(method).name()
                ),
            ),
        }
    }

    /// The argument of a key iterator names a writable variable or part of
    /// one, which takes the key the method finds: a `ref` formal takes a
    /// variable, a member or an element of one, and no selection of bits
    /// of a packed value (IEEE 1800-2017 §7.8.2, §13.5.2).
    pub(super) fn iterator_target(
        &mut self,
        method: ArrayMethod,
        call: &MethodCall<'_>,
    ) -> Result<ast::PathExpr, ()> {
        let Some(argument) = call.arguments().into_iter().next() else {
            return Err(());
        };
        let Some(expression) = argument.expr() else {
            return Err(());
        };
        let variable = if self.iterator.is_some() {
            "a variable of the function"
        } else {
            "a variable"
        };
        let Some(path) = expression
            .node()
            .and_then(|node| ast::PathExpr::cast(node.clone()))
        else {
            self.diags.error(
                expression.text_range(),
                format!(
                    "the argument of `{}` shall be {variable}, which takes the key the method finds",
                    Method::Array(method).name()
                ),
            );
            return Err(());
        };
        // The iterator of an array method takes the key in its copy of the
        // element (§7.12). Its `index` is a value, and takes none (§7.12.4).
        if self.names_iterator_index(&path) {
            self.diags.error(
                argument.syntax().text_range(),
                format!(
                    "the argument of `{}` shall be {variable}, which takes the key the method \
                     finds, and the `index` of an iterator is a value",
                    Method::Array(method).name()
                ),
            );
            return Err(());
        }
        if !self.check_writable(&path) {
            return Err(());
        }
        if self.packed_selection(&path) {
            self.diags.error(
                path.syntax().text_range(),
                format!(
                    "the argument of `{}` shall be {variable}, or a member or an element of one, \
                     which takes the key the method finds, not a bit select or a part select",
                    Method::Array(method).name()
                ),
            );
            return Err(());
        }
        Ok(path)
    }

    /// Whether a selection after the variable's own name takes bits of a
    /// packed value: a bit-select, a part-select, a dimension of a packed
    /// array or a member of a packed struct. Each type is read from the
    /// declarations alone, and a selection they do not resolve ends the
    /// search: the read of the whole path reports it.
    fn packed_selection(&self, path: &ast::PathExpr) -> bool {
        let names = self.path_binding_names(path.syntax(), None);
        let Some((len, Binding::Value { mut ty, .. })) = self.lookup_path_binding(&names, false)
        else {
            return false;
        };
        for step in value_selections(path.syntax(), len) {
            let Ok(step) = step else {
                return false;
            };
            let member = step.kind() == SyntaxKind::PATH_NAME;
            // A name after a packed struct selects the bits of its member.
            if ty.is_integral() && (!member || matches!(ty, DataType::Struct(_))) {
                return true;
            }
            // A slice `[lo:hi]` and an indexed part-select name two expressions.
            let single = !member && ast::exprs(&step).count() < 2;
            ty = match &ty {
                DataType::Array(array) if single => array.element_type(),
                DataType::String if single => {
                    DataType::Vector(VectorType::scalar(ElementType::Byte))
                }
                DataType::Struct(_) if member => {
                    match ty.member(step.first_token_text().unwrap_or_default()) {
                        Some(selected) => selected.ty.clone(),
                        None => return false,
                    }
                }
                _ => return false,
            };
        }
        false
    }

    /// The variable must accept the key the iterator writes into it, as
    /// well as supplying an argument compatible with the index type.
    pub(super) fn check_iterator_assignment(
        &mut self,
        method: ArrayMethod,
        path: &ast::PathExpr,
        declared: &DataType,
        index: &DataType,
    ) -> bool {
        if *declared == DataType::Error {
            return false;
        }
        if Evaluated::new(index.clone(), None).incompatible_assignment(declared, false) {
            self.diags.error(
                path.syntax().text_range(),
                format!(
                    "the argument of `{}` is a variable of type `{declared}`, and the method \
                     writes into it an index of type `{index}`",
                    Method::Array(method).name()
                ),
            );
            return false;
        }
        true
    }

    /// One argument of a method, read in the type of its formal argument
    /// and converted to it. `None` after a diagnostic; `Some(None)` when
    /// the argument has no value.
    fn method_argument(
        &mut self,
        method: Method,
        receiver: &DataType,
        formal: Formal,
        argument: &ast::Arg,
        want: bool,
    ) -> Option<Option<Value>> {
        if argument.name().is_some() {
            self.diags.error(
                argument.syntax().text_range(),
                format!("the `{}` method takes no named argument", method.name()),
            );
            return None;
        }
        // The key of a wildcard array is read on its own and shall be
        // integral (IEEE 1800-2017 §7.8).
        if formal.any_integral(receiver) {
            let at = argument.syntax().text_range();
            let evaluated = self.argument(argument, want);
            let evaluated = self.only_value(evaluated, at);
            if evaluated.ty == DataType::Error {
                return None;
            }
            if !evaluated.ty.is_integral() {
                self.diags.error(
                    at,
                    format!(
                        "the argument of `{}` is a value of type `{}`, and the method takes {}",
                        method.name(),
                        evaluated.ty,
                        formal.name(receiver)
                    ),
                );
                return None;
            }
            return Some(evaluated.value);
        }
        let ty = formal.data_type(receiver);
        let evaluated = self.argument_typed(argument, &ty, want);
        let evaluated = self.only_value(evaluated, argument.syntax().text_range());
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
                    formal.name(receiver)
                ),
            );
            return None;
        }
        // The index of `insert` and of an indexed `delete` keeps an unknown
        // bit, so that the call leaves the queue as it is rather than
        // reading the index as zero (IEEE 1800-2017 §7.10.2.2).
        let keeps = match (method, formal) {
            (Method::Array(ArrayMethod::Insert | ArrayMethod::Delete), Formal::Int) => {
                DataType::integer()
            }
            _ => ty,
        };
        Some(evaluated.value.map(|value| value.convert_to(&keeps)))
    }
}

/// The result of a method of a dynamic array, of a queue or of an
/// associative array: `size` is the number of elements the array holds
/// (IEEE 1800-2017 §7.5.3, §7.10.2), `num` and `size` the number of entries
/// an associative array holds (§7.9.1), and `exists` whether the key of its
/// argument names one of them (§7.9.3).
fn array_result(
    method: ArrayMethod,
    value: Option<&Value>,
    args: &[Option<Value>],
) -> Option<Value> {
    let count = |count: usize| Some(Value::int(count as i128, 32, Sign::Signed));
    match method {
        // The receiver's type has already given the method its name: `num`
        // is an associative array's alone.
        ArrayMethod::Size | ArrayMethod::Num => match value? {
            Value::Array(elements) => count(elements.len()),
            Value::Assoc(entries, _) => count(entries.len()),
            _ => None,
        },
        ArrayMethod::Exists => {
            let Value::Assoc(entries, _) = value? else {
                return None;
            };
            // A key that is not known names no entry.
            let key = args.first()?.as_ref()?;
            let found = !key.is_unknown() && Value::entry(entries, key).is_some();
            count(usize::from(found))
        }
        // The methods that write the array give their element in
        // `array_written`, or no value.
        _ => None,
    }
}

/// The result of an enum method (IEEE 1800-2017 §6.19.5). Only `name`,
/// `next` and `prev` use the receiver's value.
fn enum_result(
    enumeration: &EnumType,
    method: EnumMethod,
    value: Option<&Value>,
    args: &[Option<Value>],
) -> Option<Value> {
    let of_enum = |bits| Value::Int(bits, enumeration.sign());
    match method {
        EnumMethod::First => return Some(of_enum(enumeration.names.first()?.value.clone())),
        EnumMethod::Last => return Some(of_enum(enumeration.names.last()?.value.clone())),
        EnumMethod::Num => {
            return Some(Value::int(
                enumeration.names.len() as i128,
                32,
                Sign::Signed,
            ));
        }
        _ => {}
    }

    let Value::Int(bits, _) = value? else {
        return None;
    };
    let index = enumeration
        .names
        .iter()
        .position(|member| &member.value == bits);
    if method == EnumMethod::Name {
        return Some(match index {
            Some(index) => {
                let name = identifier_key(&enumeration.names[index].name);
                Value::string(name.strip_prefix('\\').unwrap_or(name).trim_end())
            }
            None => Value::Str(Vec::new()),
        });
    }

    // An unnamed value gives the base type's default initial value.
    let Some(index) = index else {
        return Value::initial(&enumeration.base);
    };
    let count = enumeration.names.len() as u64;
    // The default is one step, and the formal is an `int unsigned`.
    let steps = args
        .first()
        .and_then(Option::as_ref)
        .map_or(1, |value| u64::from(value.to_i128().unwrap_or(0) as u32))
        % count;
    let moved = if method == EnumMethod::Prev {
        (index as u64 + count - steps) % count
    } else {
        (index as u64 + steps) % count
    };
    Some(of_enum(enumeration.names[moved as usize].value.clone()))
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
        // These give no value: a statement of a constant function reads
        // them (`Frame::string_method` in `const_fn.rs`).
        StringMethod::Putc
        | StringMethod::Itoa
        | StringMethod::Hextoa
        | StringMethod::Octtoa
        | StringMethod::Bintoa
        | StringMethod::Realtoa => unreachable!("a method that writes its string gives no value"),
        StringMethod::Len => Value::int(bytes.len() as i128, 32, Sign::Signed),
        StringMethod::Getc => {
            let (bits, sign) = string_byte(bytes, Some(int_of(args)));
            Value::Int(bits, sign)
        }
        StringMethod::Toupper => Value::Str(fold_case(bytes, true)),
        StringMethod::Tolower => Value::Str(fold_case(bytes, false)),
        StringMethod::Compare | StringMethod::Icompare => {
            let other = args
                .first()
                .and_then(Option::as_ref)
                .map(text_of)
                .unwrap_or_default();
            let difference = compare(bytes, &other, method == StringMethod::Icompare);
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

/// The width of the index of a string, which is the `int` argument of
/// `getc` (IEEE 1800-2017 §6.16.3; Table 6-9, §6.16): 32 bits, as `int` is
/// (§6.3.2). An unbased literal written as the index takes this width
/// (§5.7.1).
pub(crate) const GETC_INDEX_WIDTH: u32 = 32;

/// The index of a string as `getc` reads its `int` argument (IEEE 1800-2017
/// §6.16.3; Table 6-9, §6.16): the bits of the index, read with their own
/// signedness and cut to [`GETC_INDEX_WIDTH`] signed bits, as an assignment
/// to an `int` converts them. The bits above the 32nd are dropped, known or
/// not; `None` when a bit kept is not known, which reads 0, as an index
/// outside the string does (§6.16.3).
///
/// `Evaluator::string_index_for` in `expr.rs` reads an index of a string
/// through this function, in a constant expression of a scope and in the
/// body of a constant function. Elaboration reads no index of a string
/// itself: it has this evaluator read the whole of `S[i]`, so the index is
/// read here alone. An unbased literal is read as [`GETC_INDEX_WIDTH`] bits
/// wide first (`Evaluator::is_unbased_in_context`); any other index is
/// self-determined (§11.6.1).
pub(crate) fn getc_index(bits: &Vec4, sign: Sign) -> Option<i128> {
    let index = bits.resized(GETC_INDEX_WIDTH, sign);
    if !index.is_two_state() {
        return None;
    }
    Some(index.resized(128, Sign::Signed).to_u128()? as i128)
}

/// The second argument of a call, read as an `int`.
fn second_int(args: &[Option<Value>]) -> i128 {
    args.get(1)
        .and_then(Option::as_ref)
        .and_then(Value::to_i128)
        .unwrap_or(0)
}

/// A byte read from a string at its index, as each spelling reads it:
/// `getc` returns a `byte` (IEEE 1800-2017 §6.16.3), an index of a string,
/// of a name or after a concatenation or a replication, returns a byte and
/// is equivalent to `getc` (§6.16, Table 6-9), and `byte` is signed
/// (§6.11.1). A byte at or above 0x80 is negative, and a wider type takes
/// it extended with its sign bit (§6.11.2). Its type is the type of the
/// `byte` keyword, `VectorType::scalar(ElementType::Byte)`. An index that
/// is negative or past the end of the string reads 0 (§6.16.3), and so does
/// one that is not known.
///
/// Elaboration reads an index of a string through the evaluator too
/// (`crate::elab::plan::hierarchy::const_fn`), so no second reader of
/// this function exists, and the two layers cannot part ways on the byte.
pub(crate) fn string_byte(bytes: &[u8], index: Option<i128>) -> (Vec4, Sign) {
    let byte = index
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| bytes.get(index).copied())
        .unwrap_or(0);
    (Vec4::from_u128(8, u128::from(byte)), Sign::Signed)
}

/// A copy of the string with its ASCII letters in the other case
/// (§6.16.4, §6.16.5).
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

/// The comparison of two strings (IEEE 1800-2017 §6.16.6, §6.16.7): at
/// the first byte that differs, the difference of the two, the byte of the
/// first less the byte of the second, a byte past the end of a string
/// being 0; 0 when no byte differs. The standard fixes the sign alone; the
/// size is this crate's, as the pinned Verilator's. The relational
/// operators of two strings read that sign.
pub(super) fn compare(first: &[u8], second: &[u8], fold: bool) -> i32 {
    let end = first.len().max(second.len());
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
/// §6.16.8). An index that is negative or past the end of the string, or
/// a first past the last, gives the empty string.
fn substr(bytes: &[u8], first: i128, last: i128) -> Vec<u8> {
    match (usize::try_from(first), usize::try_from(last)) {
        (Ok(first), Ok(last)) if first <= last && last < bytes.len() => {
            bytes[first..=last].to_vec()
        }
        _ => Vec::new(),
    }
}

/// The integer a string writes in `base` (IEEE 1800-2017 §6.16.9): the
/// leading digits of the base with `_` among them, up to the first byte
/// that is neither; no white space, sign or prefix is skipped. A string
/// that does not begin with a digit gives 0. The value is that of a
/// 32-bit `integer`, so a longer number keeps its low 32 bits.
fn atoi(bytes: &[u8], base: u32) -> i32 {
    let mut value = 0u32;
    for byte in bytes {
        if *byte == b'_' {
            continue;
        }
        let Some(digit) = digit_of(*byte, base) else {
            break;
        };
        value = value.wrapping_mul(base).wrapping_add(digit);
    }
    value as i32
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

/// A decimal digit followed by digits or underscores (Annex A.8.7).
fn decimal_digits(bytes: &[u8], start: usize) -> Option<usize> {
    if !bytes.get(start).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let suffix = bytes[start + 1..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit() || **byte == b'_')
        .count();
    Some(start + 1 + suffix)
}

/// Scan the longest decimal prefix, with an optional sign, fraction and
/// exponent (IEEE 1800-2017 §6.16.10 and Annex A.8.7).
fn atoreal(bytes: &[u8]) -> f64 {
    let sign = |byte: &u8| matches!(byte, b'+' | b'-');
    let start = usize::from(bytes.first().is_some_and(sign));
    let Some(mut end) = decimal_digits(bytes, start) else {
        return 0.0;
    };
    if bytes.get(end) == Some(&b'.') {
        end = decimal_digits(bytes, end + 1).unwrap_or(end);
    }
    if bytes
        .get(end)
        .is_some_and(|byte| matches!(byte, b'e' | b'E'))
    {
        let exponent = end + 1 + usize::from(bytes.get(end + 1).is_some_and(sign));
        if let Some(digits) = decimal_digits(bytes, exponent) {
            end = digits;
        }
    }
    let text: String = bytes[..end]
        .iter()
        .filter(|byte| **byte != b'_')
        .map(|byte| char::from(*byte))
        .collect();
    text.parse().unwrap_or(0.0)
}

/// A call of a method on a value: the last name of the callee writes the
/// method, and what precedes it in the callee names the value (IEEE
/// 1800-2017 §6.16, §6.19.5). `Some` is the result, or the error of a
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
        let method = dotted_method_name(callee)?;
        let text = identifier_key(method.first_token_text().unwrap_or_default());
        // A pop of a queue a constant function's frame holds is read before
        // the receiver is: its write comes first, so a select of the
        // receiver is resolved once, against the queue without the element
        // (IEEE 1800-2017 §7.10.2).
        if want && ArrayMethod::pops_name(text) {
            if let Some(popped) = self.pop_from_frame(callee, Some(call), true) {
                return Some(popped);
            }
        }
        if want {
            if let Some(query) = self.enum_query(callee, &method, Some(call)) {
                return Some(query);
            }
        }
        // A queue pop in the key can create an entry in this same array.
        // Capture the receiver selectors before evaluating the key.
        let mut receiver_path = None;
        let save_path = (text == "exists" || ArrayMethod::iterates_name(text))
            && call.args().is_some_and(|args| contains_call(args.syntax()));
        let receiver = self.resolve_path(
            callee,
            SELF,
            want,
            Some(&method),
            save_path.then_some(&mut receiver_path),
            false,
        );
        if receiver.ty == DataType::Error {
            return Some(Self::poison());
        }
        if !has_no_methods(&receiver.ty)
            && !matches!(
                receiver.ty,
                DataType::String | DataType::Enum(_) | DataType::Array(_)
            )
        {
            return None;
        }
        Some(match method_of(&receiver.ty, text) {
            Some(found)
                if !want
                    && self.initializer_calls.is_some()
                    && !self.scope.is_constant_function()
                    && (found.writes().is_some() || found.array_write().is_some())
                    && !self.check_writable(callee) =>
            {
                Self::poison()
            }
            Some(found) => self.method_call(
                receiver,
                found,
                &method,
                MethodCall::from(call),
                want,
                receiver_path
                    .as_ref()
                    .filter(|_| matches!(found, Method::Array(_))),
            ),
            None => match deferred_array_method(&receiver.ty, text) {
                Some(construct) => self.unsupported(method.text_range(), construct),
                None => self.error(method.text_range(), no_such_method(text, &receiver.ty)),
            },
        })
    }

    /// A `pop_front` or `pop_back` of a queue a variable of the constant
    /// function holds, written as an operand of a larger expression: the
    /// element the method removes, in its type (`Frame::pop_operand` in
    /// `const_fn.rs`). A queue the iterator of an array method holds is one
    /// of them: the pop writes the iterator's copy of the element (§7.12).
    /// `None` when the call is no such pop; a value with no diagnostic of
    /// its own after the pop reported one.
    fn pop_from_frame(
        &mut self,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        want: bool,
    ) -> Option<Evaluated> {
        let pops = self.pops?;
        match pops(self, callee, call, want) {
            Ok(popped) => popped,
            Err(()) => Some(Self::poison()),
        }
    }

    /// A path that ends in the name of a method that writes an array, as a
    /// pop written without its parentheses does (IEEE 1800-2017 Annex
    /// A.8.2, §7.10.2), asked of the frame of a function before the path is
    /// read, as the call with parentheses is: the array is checked for one
    /// the function writes, and a pop gives the element it removes where a
    /// value is read. `None` when the path is no pop of a queue a variable
    /// of the function holds.
    pub(super) fn bare_array_write(
        &mut self,
        path: &ast::PathExpr,
        want: bool,
    ) -> Option<Evaluated> {
        bare_write_name(path)?;
        self.pop_from_frame(path, None, want)
    }

    /// A data member or method after an expression (IEEE 1800-2017
    /// Annex A.8.1). A subroutine-call statement requires a method.
    pub(super) fn member_of_value(
        &mut self,
        member: &ast::MemberExpr,
        ctx: Context,
        want: bool,
        require_method: bool,
    ) -> Evaluated {
        let node = member.syntax();
        let Some(expression) = member.receiver() else {
            return self.error(node.text_range(), "the member is written after no value");
        };
        let Some(name) = node.child_node(SyntaxKind::PATH_NAME) else {
            return self.error(node.text_range(), "the member names nothing");
        };
        let call = MethodCall::from(member);
        let text = identifier_key(name.first_token_text().unwrap_or_default());
        if let Some(index) = self.iterator_index_member(&expression, &name, &call, want) {
            return self.leaf(index.ty, index.value, ctx);
        }

        // Enum first, last and num need only the receiver's type. In
        // particular, typing a queue pop here must not remove an element.
        let declared = (want && EnumMethod::type_query(text).is_some())
            .then(|| self.value_of_expr(&expression, false))
            .filter(|receiver| matches!(receiver.ty, DataType::Enum(_) | DataType::Error));

        // As for an ungrouped receiver, save the resolved selectors before a
        // key argument can write into the array. Do not run a selector twice.
        let save_path = want
            && self.pops.is_some()
            && (text == "exists" || ArrayMethod::iterates_name(text))
            && call
                .args
                .as_ref()
                .is_some_and(|args| contains_call(args.syntax()));
        let path = expression
            .node()
            .filter(|_| save_path)
            .and_then(whole_expression);
        let mut receiver_path = None;
        let receiver = declared.unwrap_or_else(|| match &path {
            Some(path) => {
                let read = self.read_path(path, SELF, want, Some(&mut receiver_path));
                self.only_value(read, expression.text_range())
            }
            None => self.value_of_expr(&expression, want),
        });
        if receiver.ty == DataType::Error {
            return receiver;
        }
        if !require_method && !call.calls_method(&receiver.ty) {
            let selected = self.select(&receiver.ty, receiver.value, &name, want);
            return self.leaf(selected.ty, selected.value, ctx);
        }
        let with_parentheses = call.args.is_some();
        let Some(found) = method_of(&receiver.ty, text) else {
            return match deferred_array_method(&receiver.ty, text) {
                Some(construct) => self.unsupported(name.text_range(), construct),
                None => self.error(name.text_range(), no_such_method(text, &receiver.ty)),
            };
        };
        // Constant functions only write to receivers named directly by a
        // path. Iterator methods write their argument and are handled below.
        // A statement of its own reads no value of the call, so a method
        // that writes its string is not read there either.
        if found.array_write().is_some() || (found.writes().is_some() && (!want || require_method))
        {
            let kind = if found.writes().is_some() {
                "a string"
            } else {
                array_receiver(&receiver.ty)
            };
            return self.unsupported(
                name.text_range(),
                format!(
                    "the `{text}` method of {kind}, which writes it, called on the value of an expression"
                ),
            );
        }
        let result = self.method_call(receiver, found, &name, call, want, receiver_path.as_ref());
        if with_parentheses {
            result
        } else {
            self.leaf(result.ty, result.value, ctx)
        }
    }

    /// A method of a value of type `ty` named where a member would be,
    /// without parentheses (IEEE 1800-2017 Annex A.8.2).
    pub(crate) fn named_method(
        &mut self,
        ty: &DataType,
        value: Option<Value>,
        name: &SyntaxNode,
        want: bool,
    ) -> Evaluated {
        let text = identifier_key(name.first_token_text().unwrap_or_default());
        let Some(found) = method_of(ty, text) else {
            if let Some(construct) = deferred_array_method(ty, text) {
                return self.unsupported(name.text_range(), construct);
            }
            return self.error(name.text_range(), no_such_method(text, ty));
        };
        self.method_call(
            Evaluated::new(ty.clone(), value),
            found,
            name,
            MethodCall::bare(name),
            want,
            None,
        )
    }
}

/// The error of a name that is no method of a value of type `ty`, in one
/// wording wherever the name stands: called with parentheses, `` `len` is
/// not a method of a value of type `int $ [$]` ``, written without them
/// where a member would be, or as a path that is a statement of its own
/// (IEEE 1800-2017 §6.16, §6.19.5, §7.5, §7.8, §7.10.2; Annex A.8.2,
/// A.6.10).
pub(crate) fn no_such_method(name: &str, ty: &DataType) -> String {
    format!("`{name}` is not a method of a value of type `{ty}`")
}

/// The diagnostic for an array method that exists on this receiver but is
/// not yet evaluated (IEEE 1800-2017 §7.5, §7.8, §7.10, §7.12).
pub(super) fn deferred_array_method(ty: &DataType, name: &str) -> Option<String> {
    let dimension = ty.array()?.dims.first()?;
    let receiver = match dimension {
        ArrayDimension::Dynamic => "a dynamic array",
        ArrayDimension::Queue { .. } => "a queue",
        ArrayDimension::Fixed(_) => "a fixed-size array",
        ArrayDimension::Any | ArrayDimension::Associative(_) => "an associative array",
    };
    let writes = match name {
        "delete"
            if matches!(
                dimension,
                ArrayDimension::Any | ArrayDimension::Associative(_)
            ) =>
        {
            true
        }
        "reverse" | "sort" | "rsort" | "shuffle"
            if !matches!(
                dimension,
                ArrayDimension::Any | ArrayDimension::Associative(_)
            ) =>
        {
            true
        }
        "min" | "max" | "unique" | "unique_index" => false,
        _ if predicate_locator(name) => false,
        _ => return None,
    };
    let action = if writes { ", which writes it," } else { "" };
    Some(format!(
        "the `{name}` method of {receiver}{action} in a constant function"
    ))
}

/// Array manipulation methods callable with or without an iterator expression (§7.12).
pub(crate) fn optional_predicate_method(name: &str) -> bool {
    Reduction::from_name(name).is_some()
        || matches!(
            name,
            "sort" | "rsort" | "unique" | "unique_index" | "min" | "max"
        )
}

/// Array locators that require an iterator expression (§7.12.1).
pub(crate) fn predicate_locator(name: &str) -> bool {
    matches!(
        name,
        "find" | "find_index" | "find_first" | "find_first_index" | "find_last" | "find_last_index"
    )
}

/// The order of the keys of an associative array (IEEE 1800-2017 §7.8):
/// whether `earlier` comes before `later`, as `first`, `next`, `last` and
/// `prev` find keys and a `foreach` over the array takes them, two strings
/// by their characters as `compare` orders them (§6.16.6) and two integral
/// values by their size, read with the signedness of their index type. A
/// key that is not known orders after every other.
fn key_before(earlier: &Value, later: &Value) -> std::cmp::Ordering {
    compare_assoc_keys(earlier, later, earlier.sign().unwrap_or(Sign::Unsigned))
}

/// Compare stored associative-array keys (§7.8). Both typed integral keys
/// have the declared width. Wildcard integral keys are zero-extended across
/// widths (§7.8.1), so callers use `Sign::Unsigned` for their order.
pub(crate) fn compare_assoc_keys(earlier: &Value, later: &Value, sign: Sign) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    match (earlier, later) {
        (Value::Str(x), Value::Str(y)) => return x.cmp(y),
        (Value::Int(x, _), Value::Int(y, _)) => match x.lt(y, sign) {
            Bit::One => return Ordering::Less,
            Bit::Zero if Value::key_names(earlier, later) => return Ordering::Equal,
            Bit::Zero => return Ordering::Greater,
            Bit::X | Bit::Z => {}
        },
        _ => {}
    }
    let known_integer = |key: &Value| key.bits().is_some_and(Vec4::is_two_state);
    known_integer(later).cmp(&known_integer(earlier))
}

/// The keys of the entries of an associative array in the order of its
/// index type, the smallest first (IEEE 1800-2017 §7.8).
pub(crate) fn sorted_keys(entries: &[(Value, Value)]) -> Vec<Value> {
    let mut keys: Vec<Value> = entries.iter().map(|(key, _)| key.clone()).collect();
    keys.sort_by(key_before);
    keys
}

/// The key `method` finds among the keys of an associative array, which
/// are in the order of its index type (IEEE 1800-2017 §7.8): `first` the
/// smallest and `last` the largest, and `next` and `prev` the smallest key
/// greater than, or the largest key smaller than, the one their argument
/// read. A key that is not known, and an argument that is not known, name
/// none: the method gives 0 and its argument keeps its value.
pub(crate) fn iterated_key(
    method: ArrayMethod,
    keys: &[Value],
    from: Option<&Value>,
) -> Option<Value> {
    match method {
        ArrayMethod::First => keys.first().cloned(),
        ArrayMethod::Last => keys.last().cloned(),
        ArrayMethod::Next => {
            let from = from.filter(|from| !from.is_unknown())?;
            keys.iter()
                .find(|key| key_before(key, from) == std::cmp::Ordering::Greater)
                .cloned()
        }
        ArrayMethod::Prev => {
            let from = from.filter(|from| !from.is_unknown())?;
            keys.iter()
                .rev()
                .find(|key| key_before(key, from) == std::cmp::Ordering::Less)
                .cloned()
        }
        _ => None,
    }
}

/// The diagnostic for a method that writes an array where a value is read:
/// it gives none (IEEE 1800-2017 §7.10.2, §6.16.2 alike).
pub(crate) fn gives_no_value(method: ArrayMethod, receiver: &DataType) -> String {
    let what = match receiver.array().and_then(|array| array.dims.first()) {
        Some(ArrayDimension::Queue { .. }) => "a queue",
        Some(ArrayDimension::Any | ArrayDimension::Associative(_)) => "an associative array",
        _ => "a dynamic array",
    };
    format!(
        "the `{}` method of {what} gives no value: it writes the array it is called on, and is \
         called as a statement",
        Method::Array(method).name()
    )
}

/// What `method` makes a dynamic array or a queue of `elements` hold, from
/// its arguments `args`, and the element a pop removes (IEEE 1800-2017
/// §7.5, §7.10.2): `push_back`, `push_front` and `insert` add the item at
/// the end, at the front and at the index, `delete` removes every element
/// or the one at its index, and a pop removes the first or the last one
/// and gives it, or the element type's default on an empty queue. An index that
/// is not known, is negative, or past the end leaves the elements as they
/// are, and an `insert` at the end appends. A bounded queue keeps its first
/// `capacity` elements after an insertion (§7.10.3). Charge only retained
/// elements, accounting for an eviction before copying the new value.
pub(super) fn array_written(
    method: ArrayMethod,
    elements: &mut Vec<Value>,
    args: &[Option<Value>],
    capacity: Option<usize>,
    element: &DataType,
    size: &mut AggregateSize,
) -> Result<Option<Value>, String> {
    let argument = |position: usize| args.get(position).and_then(Option::as_ref);
    let index = || {
        argument(0)
            .and_then(Value::to_i128)
            .and_then(|at| usize::try_from(at).ok())
    };
    let len = elements.len();
    let popped = match method {
        ArrayMethod::PushBack | ArrayMethod::PushFront | ArrayMethod::Insert => {
            let (at, value) = match method {
                ArrayMethod::PushBack => (Some(len), argument(0)),
                ArrayMethod::PushFront => (Some(0), argument(0)),
                _ => (index(), argument(1)),
            };
            let capacity = capacity.unwrap_or(usize::MAX);
            if let (Some(at), Some(value)) = (at.filter(|&at| at <= len && at < capacity), value) {
                if len == capacity {
                    size.remove(element, &elements.pop().expect("a full queue"));
                }
                size.charge_slot(element, value, 1)?;
                elements.insert(at, value.clone());
            }
            None
        }
        ArrayMethod::Delete => {
            if argument(0).is_none() {
                for value in elements.drain(..) {
                    size.remove(element, &value);
                }
            } else if let Some(at) = index().filter(|&at| at < len) {
                size.remove(element, &elements.remove(at));
            }
            None
        }
        ArrayMethod::PopFront | ArrayMethod::PopBack => Some(if elements.is_empty() {
            Value::initial(element)
                .ok_or_else(|| "the array element has no default constant value".to_owned())?
        } else {
            let at = if method == ArrayMethod::PopFront {
                0
            } else {
                len - 1
            };
            let removed = elements.remove(at);
            size.remove(element, &removed);
            removed
        }),
        ArrayMethod::Size
        | ArrayMethod::Num
        | ArrayMethod::Exists
        | ArrayMethod::First
        | ArrayMethod::Last
        | ArrayMethod::Next
        | ArrayMethod::Prev => None,
    };
    Ok(popped)
}

/// The name `pop_front` or `pop_back` a path ends in, when it ends in one:
/// what a pop written without its parentheses is, where the path names a
/// queue before it (IEEE 1800-2017 Annex A.8.2, §7.10.2).
pub(super) fn bare_pop_name(path: &ast::PathExpr) -> Option<SyntaxNode> {
    let name = dotted_method_name(path)?;
    ArrayMethod::pops_name(identifier_key(name.first_token_text()?)).then_some(name)
}

/// The name of a method that writes an array a path ends in, when it ends
/// in one: `delete`, `insert`, a push or a pop written without parentheses,
/// where the path names an array before it (IEEE 1800-2017 Annex A.8.2).
pub(super) fn bare_write_name(path: &ast::PathExpr) -> Option<SyntaxNode> {
    let name = dotted_method_name(path)?;
    ArrayMethod::writes_name(identifier_key(name.first_token_text()?)).then_some(name)
}

/// The final dot name of a path, if it can name a method.
pub(super) fn dotted_method_name(path: &ast::PathExpr) -> Option<SyntaxNode> {
    last_dotted_name(path.syntax().children_with_tokens())
}

/// In a path with no argument list, trailing selects apply to the result
/// of a bare method, as in `a.sum[0]` (IEEE 1800-2017 Annex A.8.2).
pub(super) fn bare_method_name(path: &ast::PathExpr) -> Option<SyntaxNode> {
    last_dotted_name(
        path.syntax()
            .children_with_tokens()
            .filter(|part| part.kind() != SyntaxKind::SELECT),
    )
}

fn last_dotted_name(parts: impl Iterator<Item = SyntaxElement>) -> Option<SyntaxNode> {
    let (separator, name) = parts
        .filter(|element| !element.is_trivia())
        .fold((None, None), |(_, last), element| (last, Some(element)));
    let name = name?.into_node()?;
    (name.kind() == SyntaxKind::PATH_NAME && separator?.kind() == SyntaxKind::DOT).then_some(name)
}

/// The string a method that writes its string gives the string `bytes` it
/// is called on, from its arguments, each read in the type of its formal
/// argument (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15). A method that
/// gives a value leaves the string as it is.
pub(crate) fn string_written(
    method: StringMethod,
    bytes: &[u8],
    args: &[Option<Value>],
) -> Vec<u8> {
    let argument = |index: usize| args.get(index).and_then(Option::as_ref);
    match method {
        StringMethod::Putc => {
            let mut written = bytes.to_vec();
            if let Some(byte) = argument(1).and_then(Value::to_i128) {
                putc(
                    &mut written,
                    argument(0).and_then(Value::to_i128),
                    byte as u8,
                );
            }
            written
        }
        StringMethod::Itoa | StringMethod::Hextoa | StringMethod::Octtoa | StringMethod::Bintoa => {
            match argument(0) {
                Some(value) => integer_text(
                    value,
                    match method {
                        StringMethod::Hextoa => 16,
                        StringMethod::Octtoa => 8,
                        StringMethod::Bintoa => 2,
                        _ => 10,
                    },
                ),
                None => bytes.to_vec(),
            }
        }
        StringMethod::Realtoa => argument(0)
            .and_then(Value::as_real)
            .map_or_else(|| bytes.to_vec(), real_text),
        _ => bytes.to_vec(),
    }
}

/// Replace one character for `putc` or an indexed assignment (§6.16.2).
/// A zero byte or an index that names no character leaves the string intact.
pub(super) fn putc(bytes: &mut [u8], index: Option<i128>, byte: u8) {
    if byte == 0 {
        return;
    }
    if let Some(slot) = index
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| bytes.get_mut(i))
    {
        *slot = byte;
    }
}

/// The text of an integral value in `base`, 2, 8, 10 or 16, without
/// leading zeros, as `itoa`, `hextoa`, `octtoa` and `bintoa` write an
/// `integer` (IEEE 1800-2017 §6.16.11 to §6.16.14): the decimal is signed,
/// and the other bases write the bits of the value, so a negative value
/// is its two's complement, as slang and the pinned Verilator write it.
/// A decimal with a bit that is not known is `x`. In another base, a
/// digit with such a bit is `x`, or `z` when each of its bits is `z`.
fn integer_text(value: &Value, base: u32) -> Vec<u8> {
    let Some(bits) = value.bits() else {
        return Vec::new();
    };
    if base == 10 {
        return value
            .to_i128()
            .map_or_else(|| b"x".to_vec(), |number| number.to_string().into_bytes());
    }
    let per = base.ilog2() as usize;
    let width = bits.width() as usize;
    let mut text = Vec::new();
    for digit in (0..width.div_ceil(per)).rev() {
        let low = digit * per;
        let high = ((digit + 1) * per).min(width);
        let mut value = 0u32;
        let (mut unknown, mut impedance) = (false, true);
        for bit in low..high {
            match bits.bit(bit as u32) {
                Bit::Zero => impedance = false,
                Bit::One => {
                    value |= 1 << (bit - low);
                    impedance = false;
                }
                Bit::X => {
                    unknown = true;
                    impedance = false;
                }
                Bit::Z => unknown = true,
            }
        }
        let character = match (unknown, impedance, value) {
            (true, true, _) => b'z',
            (true, false, _) => b'x',
            (false, _, value) if value < 10 => b'0' + value as u8,
            (false, _, value) => b'a' + (value - 10) as u8,
        };
        // A zero before every other digit is a leading zero.
        if text.is_empty() && character == b'0' {
            continue;
        }
        text.push(character);
    }
    if text.is_empty() {
        text.push(b'0');
    }
    text
}

/// The text of a real, as `realtoa` writes it (IEEE 1800-2017 §6.16.15):
/// for a finite input, the fewest digits that `atoreal` reads back as the
/// same value, following the inverse conversion in §6.16.10. The
/// clause says nothing of the notation, so it is the pinned Verilator's,
/// the C format `%g` with six significant digits: exponential below 1e-4
/// and from one million, with a signed exponent of two digits at least,
/// and decimal in between. A real with more than six digits of its own
/// keeps them all, where Verilator rounds to six.
fn real_text(real: f64) -> Vec<u8> {
    if !real.is_finite() {
        return real.to_string().into_bytes();
    }
    // The shortest digits that read back as the value: `-1.25e-3` is
    // `-1.25` times ten to the power of `-3`.
    let shown = format!("{real:e}");
    let (sign, rest) = match shown.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", shown.as_str()),
    };
    let Some((mantissa, exponent)) = rest.split_once('e') else {
        return shown.into_bytes();
    };
    let Ok(exponent) = exponent.parse::<i32>() else {
        return shown.into_bytes();
    };
    let digits: String = mantissa.chars().filter(|&digit| digit != '.').collect();
    let count = digits.len();
    let precision = (count as i64).max(6);
    let text = if !(-4..precision).contains(&(exponent as i64)) {
        let mut text = format!("{sign}{}", &digits[..1]);
        if count > 1 {
            text.push('.');
            text.push_str(&digits[1..]);
        }
        text.push('e');
        text.push_str(&format!("{exponent:+03}"));
        text
    } else if exponent >= count as i32 - 1 {
        let zeros = "0".repeat(exponent as usize - (count - 1));
        format!("{sign}{digits}{zeros}")
    } else if exponent >= 0 {
        let split = exponent as usize;
        format!("{sign}{}.{}", &digits[..=split], &digits[split + 1..])
    } else {
        let zeros = "0".repeat(-exponent as usize - 1);
        format!("{sign}0.{zeros}{digits}")
    };
    text.into_bytes()
}
