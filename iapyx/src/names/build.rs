//! Building the scopes, the symbols and the design elements from the files.
//!
//! Three passes run over the trees. The first collects every design element
//! by name, so that a module may be instantiated before its declaration is
//! read. The second walks each element and declares what it declares into a
//! scope per design element, subprogram, generate block and named block.
//! The third resolves names; it is in `resolve`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use iapyx_syntax::ast::{
    self, AstNode, ClassDecl, DataType, Description, GenerateBlock, GenerateCase, GenerateFor,
    GenerateIf, GenerateItem, GenerateKind, Item, ModportItem, ParamAssign, ParamDecl,
    StructMember, TfPort, VarDecl,
};
use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode};
use iapyx_syntax::text::TextSize;
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{Parse, SyntaxKind};

use super::patterns::Step;
use super::symbol::{
    Direction, Element, ElementKind, Export, Instance, Modport, Scope, ScopeKind, Symbol,
    SymbolKind, WildcardImport,
};
use super::{
    builtin, opens_scope, path, resolve, Design, Diagnostic, ElementId, FileId, InstanceId,
    Reference, ScopeId, SourceFile, SymbolId, TextRange,
};
use crate::connections::Matches;
use crate::design::NetType;
use crate::elab::plan;
use crate::typing::scope::identifier_key;
use crate::typing::{enum_member_names, ArrayDimension, Range};

/// A file with its tree.
#[derive(Debug)]
pub(crate) struct File {
    pub name: String,
    pub parse: Parse,
}

/// An instantiation whose target is resolved in the third pass.
pub(super) struct PendingTarget {
    pub scope: ScopeId,
    pub symbol: SymbolId,
    /// The name of the module or interface instantiated.
    pub node: SyntaxNode,
    /// Shared by all instances of one declaration; collected once.
    pub parameterized_instantiation: Option<SyntaxNode>,
    /// The kind of the procedure, when the instantiation is a statement of
    /// one (§17.3).
    pub procedural: Option<SyntaxKind>,
}

/// A declaration whose named type decides what it declares: a variable
/// whose type may be an interface or a class, or a port of an interface.
#[derive(Clone)]
pub(super) struct PendingType {
    /// The name of the type.
    pub node: SyntaxNode,
    /// Every name declared with that type.
    pub symbols: Vec<SymbolId>,
    pub interface_candidate: bool,
    /// The written type, including its packed dimensions and class arguments.
    pub data_type: Option<DataType>,
    /// Whether the declaration may be of a net of a user-defined nettype
    /// (IEEE 1800 §6.6.7): a net declaration or a net port.
    pub net: bool,
    /// Whether a delay follows the type, which only such a net takes
    /// (§A.2.1.3).
    pub delayed: bool,
}

/// One declaration of a type that a forward typedef declares (IEEE 1800
/// §6.18): a forward declaration, or the definition of the type.
#[derive(Clone, Debug)]
pub(super) struct TypeDeclaration {
    pub file: FileId,
    pub node: SyntaxNode,
    /// Whether it is a forward declaration; the definition otherwise.
    pub forward: bool,
    /// The basic data type a forward declaration names, `None` for one by
    /// name alone. What a definition defines is read from the definition
    /// once the types are resolved (`defined_as`).
    pub basic: Option<&'static str>,
}

/// What a declaration of a type says the type is, for the rule that the
/// definition conforms to the basic data type a forward declaration names
/// (IEEE 1800 §6.18), and for the class type an `extends` or an
/// `implements` clause takes (§8.13, §8.26.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Declared {
    /// `class`, `interface class`, `enum`, `struct` or `union`.
    Basic(&'static str),
    /// A definition with a dimension, packed or unpacked: an array of
    /// whatever its element is.
    Array,
    /// A definition of any other type: a built-in type, a covergroup, a
    /// virtual interface.
    Other,
}

/// Dimensions surrounding the element type, retained across typedef substitution.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ArrayShape {
    /// Innermost first, including dimensions contributed by typedefs.
    pub packed: Vec<PackedDimension>,
    /// Innermost first. A dimension of unknown extent still requires an index.
    pub unpacked: Vec<UnpackedDimension>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum PackedDimension {
    Written { scope: ScopeId, node: SyntaxNode },
    Known(Range),
}

/// Associative dimensions retain their key declaration across typedef
/// substitution. Fixed, dynamic, queue and wildcard dimensions are evaluated.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum UnpackedDimension {
    IndexType(TypeRef),
    Evaluated(ArrayDimension),
    Unknown,
}

impl ArrayShape {
    pub(super) fn of_type(scope: ScopeId, ty: &DataType) -> Self {
        Self::of_node(scope, ty.syntax())
    }

    /// A simple built-in typedef writes the type directly in its declaration.
    pub(super) fn of_node(scope: ScopeId, node: &SyntaxNode) -> Self {
        Self::of_packed(scope, node.child_nodes(DIMENSION).collect())
    }

    /// The packed dimensions written after a type in `scope`, in the order
    /// they are written.
    pub(super) fn of_packed(scope: ScopeId, dimensions: Vec<SyntaxNode>) -> Self {
        Self {
            packed: dimensions
                .into_iter()
                .rev()
                .map(|node| PackedDimension::Written { scope, node })
                .collect(),
            unpacked: Vec::new(),
        }
    }
}

/// A type as a declaration writes it (IEEE 1800 §8.25): the class, the
/// typedef or the type parameter it names, and, for a class with a
/// parameter assignment, the bindings of its type and value parameters.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TypeRef {
    pub shape: ArrayShape,
    pub name: TypeName,
    /// Actual parameters, including those of an enclosing class.
    pub arguments: ClassBindings,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum TypeName {
    Symbol(SymbolId),
    Inline {
        scope: ScopeId,
        node: SyntaxNode,
        /// The fields of a struct or union, or the literals of an enum
        /// declared in `scope` (§6.19). Built-in types have no member scope.
        members: Option<ScopeId>,
    },
    /// The concrete type of a parameter in an elaborated module instance.
    Resolved(Box<crate::typing::DataType>),
    Unknown,
}

impl TypeRef {
    pub(super) fn unknown() -> Self {
        Self {
            shape: ArrayShape::default(),
            name: TypeName::Unknown,
            arguments: Vec::new(),
        }
    }

    pub(super) fn symbol(&self) -> Option<SymbolId> {
        match self.name {
            TypeName::Symbol(symbol) => Some(symbol),
            _ => None,
        }
    }
}

pub(super) type ClassBindings = Vec<(SymbolId, ClassArgument)>;

/// The actual for one formal of a parameterized class (§8.25).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ClassArgument {
    Type(TypeRef),
    Value { scope: ScopeId, expr: SyntaxNode },
    Constant(crate::typing::Binding),
}

impl ClassArgument {
    pub(super) fn as_type(&self) -> Option<&TypeRef> {
        match self {
            Self::Type(ty) => Some(ty),
            _ => None,
        }
    }
}

/// The type an override gives a type parameter of an element (IEEE 1800
/// §6.20.3).
#[derive(Clone)]
pub(super) enum TypeActual {
    /// A type the third pass read where the override is written.
    Read(TypeRef),
    /// A path held at a type parameter of the element the override is
    /// written in, `T::TD`, with the dimensions written around it. Keep
    /// the path available to the plan while deferred references are checked.
    /// `assignments` holds what each name of the path that writes a
    /// parameter assignment gives, by segment, including the final name
    /// in `T::Inner#(X)`.
    Held {
        path: Box<resolve::DependentScope>,
        shape: ArrayShape,
        assignments: HeldAssignments,
    },
}

/// The parameter assignments the names of a held path write, each by the
/// segment of its name.
pub(super) type HeldAssignments = BTreeMap<usize, Vec<HeldArgument>>;

/// One argument of a parameter assignment written on a name of a path held
/// at a type parameter, `#(X)` in `T::Inner#(X)::TD` (IEEE 1800 §8.25).
/// Which class the name denotes, and so which parameter takes the argument,
/// is known only in each instantiation that gives the type parameter its
/// type; what the argument itself names is read once, where it is written.
#[derive(Clone)]
pub(super) struct HeldArgument {
    /// The parameter the argument names, `.X(...)`; one given by position
    /// names none.
    pub name: Option<String>,
    /// The argument, absent in the empty `.X()`, which leaves the parameter
    /// its default.
    pub argument: Option<SyntaxNode>,
    /// The type the argument names where it is written, for a type
    /// parameter; `None` when it names no type.
    pub ty: Option<TypeRef>,
}

/// The external name and local declaration at one position in an element header.
#[derive(Clone, Copy)]
pub(super) struct PortSlot {
    pub position: usize,
    pub formal: SymbolId,
    pub backing: SymbolId,
}

/// Placement needs the element, while the reference names the exact
/// declaration selected at the directive, which can be nested (§23.11).
#[derive(Clone, Copy, Debug)]
pub(super) struct BindScope {
    pub element: ElementId,
    pub symbol: SymbolId,
}

/// How the third pass reads a `bind` directive (IEEE 1800 §23.11).
#[derive(Clone, Debug)]
pub(super) enum BindForm {
    /// The directive is not read yet.
    Unread,
    /// `bind scope instantiation ;` names a target scope: its instances go
    /// into every instance of that element.
    Scope(BindScope),
    /// `bind scope : instance, ... instantiation ;`, with the target scope,
    /// and `bind instance instantiation ;`, without: the instances of the
    /// instantiation go into the instances the directive names and no
    /// others. What each name denotes is read once the instance tree
    /// stands.
    Instances {
        scope: Option<BindScope>,
        targets: Vec<BindTarget>,
    },
    /// The directive is written where the standard does not allow it, or
    /// names a target scope that is not a module or an interface: reported
    /// where it is written or named, and nothing else is read.
    Rejected,
}

/// The instances of one element that a `bind` directive binds into (IEEE
/// 1800 §23.11).
pub(super) type BoundInstances = (ElementId, Vec<InstanceId>);

/// Where a name is read: where it is written and the scope it is read in.
/// The two differ for the instantiation of a `bind` directive alone, which
/// is written once and read in the scope of each definition it is bound
/// into (IEEE 1800 §23.11).
pub(super) type ReadAt = (crate::design::Loc, ScopeId);

/// The instances a `bind` directive binds into, by the element they
/// instantiate.
pub(super) type Placed = Vec<BoundInstances>;

/// A `bind_target_instance` of a directive, and what it named once the
/// instance tree stands.
#[derive(Clone, Debug)]
pub(super) struct BindTarget {
    pub node: SyntaxNode,
    pub reference: Option<Reference>,
}

/// Which part of a `bind` directive is being read (IEEE 1800 §23.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InBind {
    None,
    /// The ports and the parameters of the instantiation, which refer to
    /// objects from the viewpoint of the target: read in the target scope,
    /// at the end of it, so a wildcard import is not made locally visible.
    Target,
    /// A target instance, which is read where the directive is written.
    Instance,
}

/// A `bind` directive, with the scope it is written in and how it is read.
pub(super) struct PendingBind {
    pub scope: ScopeId,
    pub file: FileId,
    pub node: SyntaxNode,
    pub form: BindForm,
    /// The instances the directive binds into, by the element they
    /// instantiate, once they are placed.
    pub placed: Placed,
}

/// A name introduced by one or more bind declarations in the same element.
#[derive(Default)]
pub(super) struct BoundName {
    pub declarations: HashMap<(FileId, TextRange), SymbolId>,
    /// Which declaration occupies the name in each target instance. Includes
    /// checkers, which have no child in the static instance tree.
    pub at: HashMap<InstanceId, SymbolId>,
}

/// Class-item qualifiers belong to the property declaration or method prototype
/// (§8.9, §8.10, §8.18), including when several names share one declaration.
/// For a method, whether it is declared `virtual`, and whether it is declared
/// `pure`, a prototype without an implementation (§8.21).
#[derive(Clone, Copy)]
pub(super) struct MemberQualifiers {
    pub is_static: bool,
    pub is_rand: bool,
    pub visibility: Option<&'static str>,
    pub is_virtual: bool,
    pub is_pure: bool,
}

/// Whether a declaration writes `event` as its type (IEEE 1800 §6.17): the
/// keyword stands in the declaration itself, with no type node around it.
fn writes_event(declaration: &SyntaxNode) -> bool {
    declaration
        .children_with_tokens()
        .any(|part| part.kind() == KW_event)
}

impl MemberQualifiers {
    fn read(declaration: &SyntaxNode) -> Self {
        let visibility = declaration
            .children_with_tokens()
            .find_map(|part| match part.kind() {
                KW_local => Some("local"),
                KW_protected => Some("protected"),
                _ => None,
            });
        let method = ast::ClassMethod::from_syntax(declaration.clone());
        Self {
            visibility,
            is_static: has_static_qualifier(declaration),
            is_rand: VarDecl::cast(declaration.clone()).is_some_and(|var| var.is_rand()),
            is_virtual: method.is_virtual(),
            is_pure: method.is_pure(),
        }
    }
}

/// Only a class-item qualifier precedes `var`. A subsequent `static` is the
/// variable lifetime (§6.21), and a method lifetime is inside its declaration.
fn has_static_qualifier(declaration: &SyntaxNode) -> bool {
    declaration
        .children_with_tokens()
        .find(|part| part.kind() == KW_var || part.kind().is_lifetime())
        .is_some_and(|part| part.kind() == KW_static)
}

/// What a declaration outside its class completes there.
#[derive(Clone, Copy)]
pub(super) enum OutsideClass {
    /// The body of a method, `function C::m` (IEEE 1800 §8.24), with the
    /// kind of subprogram it is written as.
    Method(ScopeKind),
    /// The block of a constraint, `constraint C::k { ... }` (§18.5.1).
    Constraint,
}

/// Whether a constraint declaration gives its block to a prototype of the
/// class its name is qualified with, `constraint C::k { ... }` (IEEE 1800
/// §18.5.1). A prototype has a simple name; the parser reports a qualified
/// one, which stays the declaration of the constraint it names.
pub(super) fn completes_constraint(declaration: &SyntaxNode) -> bool {
    ast::ConstraintDecl::cast(declaration.clone()).is_some_and(|constraint| {
        constraint.qualified_name().is_some() && !constraint.is_extern() && !constraint.is_pure()
    })
}

/// Where a declaration names what it declares, or where it starts.
pub(super) fn named_range(declaration: &SyntaxNode) -> TextRange {
    declaration
        .child_node(NAME)
        .map_or_else(|| declaration.text_range(), |name| name.text_range())
}

pub(crate) struct Builder {
    /// The files of the design, then that of `std` when it is read.
    pub files: Vec<File>,
    /// The built-in package `std` (IEEE 1800 §26.7), when a file names it.
    pub(super) std: Option<ElementId>,
    pub unit: ScopeId,
    pub elements: Vec<Element>,
    pub scopes: Vec<Scope>,
    pub symbols: Vec<Symbol>,
    pub instances: Vec<Instance>,
    /// The instances in which each lexical scope exists, in instance-tree order.
    pub(super) sites_of: Vec<Vec<InstanceId>>,
    pub(super) instance_children: HashMap<(InstanceId, SymbolId), InstanceId>,
    /// A slot can be reached by its external name or its local declaration.
    pub(super) port_slots: HashMap<SymbolId, PortSlot>,
    /// Matching depends on the written instance and the header it instantiates.
    pub(super) connection_matches: HashMap<(FileId, TextRange, ElementId), Rc<Matches>>,
    pub(super) resolving_connections: Vec<resolve::ActiveConnection>,
    pub references: Vec<Reference>,
    pub diagnostics: Vec<Diagnostic>,
    /// What reading an `extends` clause reported, with its index in
    /// `diagnostics`: the walk of the class reads the clause again and must
    /// not report it twice.
    pub(super) base_reported: HashMap<(FileId, TextRange, String), usize>,
    pub(super) explicit_imports: Vec<Vec<(SymbolId, SyntaxNode, FileId)>>,
    /// Global definitions occupy their own namespace (IEEE 1800 §3.13).
    pub(super) definitions: BTreeMap<String, SymbolId>,
    /// The package name space, which unifies the packages of every
    /// compilation unit and is apart from the name space of the
    /// compilation-unit scope (IEEE 1800 §3.13): the search of a simple
    /// name does not read it, and a declaration of `$unit` can share the
    /// name of a package.
    pub(super) packages: BTreeMap<String, SymbolId>,
    pub(super) targets: Vec<PendingTarget>,
    /// Instantiated design elements whose callers can override a type.
    pub(super) modules_with_type_parameters: BTreeSet<ElementId>,
    /// Parameter lists resolved before walking function bodies. That of a
    /// `bind` directive is one entry for each scope it is read in (§23.11).
    pub(super) checked_parameters: BTreeSet<(resolve::Use, Option<ScopeId>)>,
    /// Scopes whose instances depend on a generate condition or loop.
    pub(super) guarded_scopes: BTreeSet<ScopeId>,
    /// The source node elaboration uses for each generated scope. A loop body
    /// and its surrounding implicit conditional block may share a source node.
    pub(super) generate_sources: BTreeMap<ScopeId, TextRange>,
    /// The index that denotes an implicit local parameter inside each loop body (§27.4).
    pub(super) loop_indices: BTreeMap<ScopeId, String>,
    /// The generate constructs read so far directly in each scope, which
    /// number them: a construct's number is its position among them, its
    /// block named or not (§27.6).
    generate_constructs: BTreeMap<ScopeId, u32>,
    /// The number of the construct each generate block without a name
    /// belongs to, by scope, until the block takes its implicit name.
    implicit_generate_numbers: BTreeMap<ScopeId, u32>,
    modport_items: Vec<(ElementId, SymbolId, ModportItem)>,
    pub(super) types: Vec<Vec<PendingType>>,
    pub(super) type_bindings: BTreeMap<SymbolId, SymbolId>,
    /// What the named type of each declaration denotes, so that a member of
    /// a value whose type is a type parameter is read in the specialization
    /// of the parameterized class (IEEE 1800 §8.25).
    pub(super) named_types: BTreeMap<SymbolId, TypeRef>,
    /// Each declaration whose written type is a virtual interface (IEEE
    /// 1800 §25.9), with the interface it names and the modport its type
    /// selects, which is part of its type (§25.5).
    pub(super) virtual_interfaces: BTreeMap<SymbolId, resolve::VirtualInterface>,
    /// The components reached through a virtual interface, checked once every
    /// scope is resolved.
    pub(super) virtual_components: std::cell::RefCell<Vec<resolve::VirtualComponent>>,
    /// The constructor each `new` expression calls, when its class is known.
    pub(super) constructors: resolve::SubprogramCalls,
    /// Subprogram calls indexed after all references have resolved.
    pub(super) resolved_callees: std::cell::OnceCell<resolve::SubprogramCalls>,
    /// Inferred procedure lists used to check virtual interface components.
    pub(super) sensitivity_lists: std::cell::OnceCell<resolve::SensitivityLists>,
    /// The member scopes declared by a union, where a virtual interface
    /// is not a member (§25.9).
    pub(super) union_members: BTreeSet<ScopeId>,
    /// The member scope of each aggregate type written in place where a
    /// type parameter is given its type (IEEE 1800 §8.25), by where it is
    /// written and the scope reading it. Each bind target declares its
    /// own members, once even if the type is read again (§23.11).
    pub(super) inline_aggregates: HashMap<ReadAt, Option<ScopeId>>,
    /// What declaring the members of those aggregates reported, as a name
    /// declared twice is (§7.2, §6.19), in the order they were declared.
    /// Only the first reading of a type declares its members, so a reading
    /// that discards what it reports keeps what is listed here.
    pub(super) inline_reported: Vec<Diagnostic>,
    /// Each name a forward typedef declares, which stays one symbol
    /// whether a definition completes it (IEEE 1800 §6.18): every
    /// declaration of the type in the scope, each forward declaration and
    /// the definition, in the order they are read.
    pub(super) forward_typedefs: BTreeMap<SymbolId, Vec<TypeDeclaration>>,
    /// Where each typedef declaration is written, forward ones included:
    /// its file, start and end, to find the one that holds a use.
    pub(super) typedef_ranges: BTreeSet<(FileId, TextSize, TextSize)>,
    /// The named types of the fields of those aggregates, to be read once
    /// the declarations of every scope have been read.
    pub(super) deferred_types: Vec<(ScopeId, PendingType)>,
    /// Class qualifiers and type-query operands, with the scope of each use.
    pub(super) class_type_uses: BTreeMap<crate::design::Loc, (ScopeId, TypeRef)>,
    /// Where the nets of a user-defined nettype, and the other names of one,
    /// are declared (IEEE 1800 §6.6.7).
    pub(super) nettype_declarations: BTreeSet<(FileId, iapyx_syntax::text::TextSize)>,
    /// Where the instantiations that are statements start, and their
    /// enclosing procedures. An assertion item provides no procedure (§17.3).
    pub(super) procedural_instantiations: BTreeMap<(FileId, TextSize), Option<SyntaxKind>>,
    /// Type actuals of module parameters, kept in the scope where they are
    /// written because the constant elaborator cannot represent class types.
    /// The instantiation of a `bind` directive is read in the scope of each
    /// definition it is bound into (IEEE 1800 §23.11), so an actual is one
    /// entry for each scope that reads where it is written.
    pub(super) module_type_actuals: BTreeMap<ReadAt, TypeActual>,
    /// Actual arguments at instances placed by a bind, whose hierarchy is
    /// absent from the elaboration plan. Names are resolved in the target.
    pub(super) bound_arguments: HashMap<InstanceId, ClassBindings>,
    /// The type actuals among them that are held at a type parameter of the
    /// bind target, which each instantiation of the target gives its type.
    pub(super) bound_held_types: HashMap<InstanceId, Vec<(SymbolId, TypeActual)>>,
    /// The instance of the interface an interface port is connected to in
    /// the instance that reads the port, and that interface, as the last
    /// connection read found them (§25.3): a member of the interface is
    /// declared against the parameters of that instance.
    pub(super) port_instances: HashMap<(SymbolId, Option<InstanceId>), (InstanceId, ElementId)>,
    /// Member reads whose implicit object or visibility depends on specialization.
    pub(super) scoped_members: BTreeMap<resolve::Use, resolve::ScopedMember>,
    /// Member reads through a value whose type a type parameter of an
    /// enclosing generic class gives (§8.25), read once the specializations
    /// the design uses are known.
    pub(super) dependent_members: BTreeMap<resolve::Use, resolve::DependentMember>,
    /// Constructors whose target or visibility depends on the reader's
    /// class specialization (§8.7, §8.18, §8.25).
    pub(super) dependent_news: BTreeMap<resolve::Use, resolve::DependentNew>,
    /// A `new` assigned through a dotted path whose names are held for the
    /// specializations of a generic class, read once they resolve there.
    pub(super) held_news: Vec<(ScopeId, FileId, SyntaxNode)>,
    /// Paths that name a type parameter of a generic class or of an
    /// element with a type parameter, `T::new` and `T::P`, or name it after
    /// a class qualifier that uses the enclosing bindings, such as
    /// `Box::T::new` or `Box#(T)::T::new` in `Box` (§8.25, §8.25.1,
    /// §6.20.3), read in each specialization or instantiation used. A path
    /// the instantiation of a `bind` directive writes is one entry for each
    /// definition the directive is bound into, whose own type parameter it
    /// names there (§23.11).
    pub(super) dependent_scopes: BTreeMap<ReadAt, resolve::DependentScope>,
    /// `extends` clauses that name a type parameter of the header of the
    /// class they are written in, `extends T` (§8.25, §8.13), checked in
    /// each specialization of the class the design uses.
    pub(super) dependent_bases: Vec<resolve::DependentBase>,
    /// The declaration reached by a path in each instance and the parameters
    /// in which to read its type when the path is assigned a `new` (§8.7).
    pub(super) member_bindings: BTreeMap<resolve::Use, Vec<(SymbolId, ClassBindings)>>,
    /// The same, with the instance each was read in: instances share the
    /// declaration of a member and give its class different arguments.
    /// Held only for the names a `new` is assigned to.
    pub(super) instance_bindings:
        BTreeMap<resolve::Use, BTreeMap<InstanceId, Vec<(SymbolId, ClassBindings)>>>,
    pub(super) member_qualifiers: HashMap<SymbolId, MemberQualifiers>,
    /// The declarations whose type is written `event` (IEEE 1800 §6.17),
    /// other than the items of an event declaration, which are events by
    /// their kind.
    pub(super) event_typed: HashSet<SymbolId>,
    /// In each file asked about, where the last name of each path an
    /// assignment names as a target is written.
    pub(super) assigned_names: HashMap<FileId, HashSet<TextRange>>,
    /// Static property declarations have no implicit object in their initializers.
    pub(super) static_property_ranges: BTreeMap<(FileId, TextSize), TextSize>,
    pub(super) variable_lifetimes: BTreeMap<SymbolId, bool>,
    /// Non-ANSI ports whose net or variable declaration may appear separately.
    split_ports: BTreeSet<SymbolId>,
    /// The `input` and `inout` ports whose body declaration writes a named
    /// type, which only a net type may be (§23.2.2.1), with that
    /// declaration.
    pub(super) typed_net_ports: BTreeMap<SymbolId, SyntaxNode>,
    /// The declarator of each variable that a net declaration of a named
    /// type may declare, for a port declaration that follows it.
    net_candidates: BTreeMap<SymbolId, SyntaxNode>,
    /// The input ports whose header declaration gives them a default value,
    /// `input logic a = 1'b0` (IEEE 1800 §23.2.2.4). A `.*` that finds no
    /// name of such a port in the instantiating scope reports nothing and
    /// the port takes its default (§23.3.2.4).
    pub(super) defaulted_ports: BTreeSet<SymbolId>,
    /// The type names the third pass has read, so that the walk of names
    /// does not read them again.
    pub(super) typed: Vec<SyntaxNode>,
    /// Whether names are being read inside the port list of a module
    /// header, where a port name binds to its declaration in the body
    /// wherever that is written (IEEE 1800 §23.2.2.1).
    pub(super) binding_ports: bool,
    /// The `.name` connections that would give a generic interface port its
    /// interface implicitly (§25.3.3). The instantiation reports them, so
    /// the walk does not read their name again.
    pub(super) implicit_ports: Vec<SyntaxNode>,
    /// How the reference walk reads each path expression wired to an
    /// interface port, which follows the instantiation's connection checks:
    /// as the actual of an array port, which may name a modport of a
    /// subarray, or of one interface port. Either shall not resolve through
    /// an arrayed instance or a generate block (§25.3).
    /// A system call operand can also name a type (§20.6).
    pub(super) actual_uses: HashMap<(FileId, TextRange), resolve::PathUse>,
    /// The elaboration plan of the design, from its top-level elements, when
    /// name resolution reads it: the generate scopes active in each instance
    /// (clause 27) and the value of a constant expression written in a
    /// scope, which the dimensions of an array of interface ports are
    /// (§23.3.3.5).
    pub(super) plan: Option<plan::Plan>,
    /// For each instance, the scopes of the plan that elaborate it, one per
    /// element of an instance array and per iteration of a loop that repeats
    /// its declaration.
    pub(super) instance_scopes: Vec<Vec<plan::ScopeId>>,
    /// Lexical uses collected before resolving names in pass order.
    pub(super) wildcard_uses: Option<Vec<(resolve::Use, resolve::OrderedUse)>>,
    /// The declarations of methods and constraints outside their class,
    /// `function C::m` (IEEE 1800 §8.24) and `constraint C::k { ... }`
    /// (§18.5.1), each with the scope it is written in, its file and what it
    /// completes, to give its body to the prototype the class declares.
    pub(super) out_of_block: BTreeMap<ScopeId, Vec<(FileId, SyntaxNode, OutsideClass)>>,
    /// The scope of each method whose body is written outside its class,
    /// and that body with its file.
    pub(super) out_of_block_bodies: BTreeMap<ScopeId, (SyntaxNode, FileId, ScopeId)>,
    /// The prototype of each constraint whose block is written outside its
    /// class (§18.5.1), and the declaration that gives the block with its
    /// file. A constraint has no scope of its own: the block is read in the
    /// scope of the class.
    pub(super) out_of_block_constraints: BTreeMap<SymbolId, (SyntaxNode, FileId)>,
    /// The class and the member each refused declaration outside a class
    /// names, as it writes them: the prototype it names is not reported a
    /// second time, for the body it is then without.
    pub(super) refused_outside: BTreeSet<(String, String)>,
    /// The prototypes a class declares with `extern`, whose body a
    /// declaration outside the class gives (IEEE 1800 §8.24).
    pub(super) extern_methods: BTreeSet<SymbolId>,
    /// For a use that needs the source-order rule of §6.10, the scope
    /// that would own the implicit net, or why the use cannot bind.
    pub(super) implicit_net_uses: BTreeMap<resolve::Use, Result<ScopeId, resolve::Miss>>,
    /// The target instances where `default_nettype none` forbids this
    /// connection from declaring an implicit net (§22.8, §23.11).
    pub(super) forbidden_bound_nets: BTreeMap<resolve::Use, BTreeSet<InstanceId>>,
    /// The `bind` directives of the files (IEEE 1800 §23.11), in order.
    pub(super) binds: Vec<PendingBind>,
    /// Per-instance declarations for each bound name, keyed by the symbol
    /// in the target element's lexical scope.
    pub(super) bound: BTreeMap<SymbolId, BoundName>,
    /// What names of a `bind` directive are being read (IEEE 1800 §23.11).
    pub(super) in_bind: InBind,
    /// Restricts lookup to a directive's new readers during placement, or to
    /// its target instances while resolving its ports and parameters (§23.11).
    pub(super) bind_sites: Option<BoundInstances>,
    /// The configuration a hierarchical identifier in the value of an
    /// override is resolved through, while it is (§33.4.1).
    pub(super) config_lens: Option<resolve::ConfigLens>,
    /// The scope the name of an instantiated checker is read in, when it
    /// is not the scope of the connections: where a `bind` directive is
    /// written, while its connections are read in its target (§17.3,
    /// §23.11).
    pub(super) checker_scope: Option<ScopeId>,
    /// The expression of a bin's `with` filter and its owner. A coverpoint
    /// supplies `item`, a cross its listed coverpoints (§19.5.1.1, §19.6.1.2).
    pub(super) coverage_filter: Option<(TextRange, SymbolId)>,
    /// Lexically nested iterator names of array method predicates (§7.12).
    pub(super) array_iterators: Vec<resolve::ArrayIterator>,
    /// The inline constraints whose constraint blocks are being read, the
    /// innermost last (§18.7).
    pub(super) inline_constraints: Vec<resolve::InlineConstraint>,
    /// The coverpoint or the cross whose bins are being read (IEEE 1800
    /// §19.5.1.1, §19.6.1): a bin's selection names it, and the `binsof` of
    /// a cross's bin names the coverpoints the cross lists.
    pub(super) in_bins: Option<SymbolId>,
    /// Each coverage option read so far, by the item whose it is, so that
    /// one specified twice is reported (§19.7).
    pub(super) coverage_options: BTreeSet<(FileId, TextSize, String)>,
    /// The symbol of each coverpoint and cross declaration, by where it is
    /// written: one with no name has a symbol too, which no name reaches
    /// (IEEE 1800 §19.5, §19.6).
    pub(super) coverage_owner: BTreeMap<(FileId, TextSize), SymbolId>,
    /// How deep the walk of names recurses at this point. A chain of
    /// operators or of members is read without recursing; the depth counts
    /// the constructs a function of their own reads.
    pub(super) walk_depth: usize,
    /// The deepest the walk recurses: `MAX_WALK_DEPTH`, which a test lowers.
    pub(super) walk_depth_limit: usize,
    /// Whether this walk reported a nesting past the limit, so that it
    /// reports one once.
    pub(super) depth_reported: bool,
    /// The scope of the loop variables of each `foreach` of a constraint
    /// (IEEE 1800 §18.5.8.1), by where it is written and the scope it is
    /// written in. The third pass declares it where it reads the loop, and
    /// a later pass reads the same scope.
    pub(super) constraint_loops: BTreeMap<ReadAt, ScopeId>,
    /// Successful pattern scopes, reused by the declaration and reference walks.
    pub(super) pattern_scopes: BTreeMap<ReadAt, ScopeId>,
    /// Where the pattern of each such scope is written. The scope has no
    /// node, as its uses span terms and branches.
    pub(super) pattern_starts: BTreeMap<ScopeId, TextSize>,
    /// The value each pattern variable binds, or `None` when the matched
    /// expression's type is unknown.
    pub(super) pattern_values: BTreeMap<SymbolId, Option<resolve::PatternValues>>,
    /// Each call of the `randomize` built into every object, by where its
    /// name is written (IEEE 1800 §18.11): the scope of the class of the
    /// object, and whether the type of the object depends on a type
    /// parameter, which reads the arguments in each specialization.
    pub(super) randomized: BTreeMap<resolve::Use, resolve::Randomized>,
    /// Each call of the scope randomize function, by where its name is
    /// written (IEEE 1800 §18.12).
    pub(super) scope_randomize: BTreeSet<resolve::Use>,
}

/// The body name in an explicit header port of the form `.external(internal)`.
fn simple_port_alias(args: &ast::ArgList) -> Option<String> {
    let mut args = args.args();
    let ast::Expr::Node(ast::ExprKind::Path(path)) = args.next()?.expr()? else {
        return None;
    };
    if args.next().is_some() {
        return None;
    }
    path::identifier(&plain_port_name(path.syntax())?)
}

/// A port expression consisting of a single identifier (§23.2.2.1).
fn plain_port_name(path: &SyntaxNode) -> Option<SyntaxNode> {
    let mut parts = path.children();
    let first = parts.next()?;
    (first.kind() == PATH_NAME && parts.next().is_none()).then_some(first)
}

impl Builder {
    /// Collect the declarations and index their scopes before name resolution.
    pub(super) fn collect(sources: Vec<SourceFile>) -> Self {
        let files: Vec<File> = sources
            .into_iter()
            .map(|source| File {
                parse: source.language.parse(&source.text),
                name: source.name,
            })
            .collect();
        let mut builder = Self {
            files,
            std: None,
            unit: 0,
            elements: Vec::new(),
            scopes: Vec::new(),
            symbols: Vec::new(),
            instances: Vec::new(),
            sites_of: Vec::new(),
            instance_children: HashMap::new(),
            port_slots: HashMap::new(),
            connection_matches: HashMap::new(),
            resolving_connections: Vec::new(),
            references: Vec::new(),
            diagnostics: Vec::new(),
            base_reported: HashMap::new(),
            explicit_imports: Vec::new(),
            definitions: BTreeMap::new(),
            packages: BTreeMap::new(),
            targets: Vec::new(),
            modules_with_type_parameters: BTreeSet::new(),
            checked_parameters: BTreeSet::new(),
            guarded_scopes: BTreeSet::new(),
            generate_sources: BTreeMap::new(),
            loop_indices: BTreeMap::new(),
            generate_constructs: BTreeMap::new(),
            implicit_generate_numbers: BTreeMap::new(),
            modport_items: Vec::new(),
            types: Vec::new(),
            type_bindings: BTreeMap::new(),
            named_types: BTreeMap::new(),
            virtual_interfaces: BTreeMap::new(),
            virtual_components: std::cell::RefCell::new(Vec::new()),
            constructors: Default::default(),
            resolved_callees: Default::default(),
            sensitivity_lists: std::cell::OnceCell::new(),
            union_members: BTreeSet::new(),
            forward_typedefs: BTreeMap::new(),
            typedef_ranges: BTreeSet::new(),
            inline_aggregates: HashMap::new(),
            inline_reported: Vec::new(),
            deferred_types: Vec::new(),
            scoped_members: BTreeMap::new(),
            dependent_members: BTreeMap::new(),
            dependent_news: BTreeMap::new(),
            held_news: Vec::new(),
            dependent_scopes: BTreeMap::new(),
            dependent_bases: Vec::new(),
            member_bindings: BTreeMap::new(),
            instance_bindings: BTreeMap::new(),
            class_type_uses: BTreeMap::new(),
            nettype_declarations: BTreeSet::new(),
            procedural_instantiations: BTreeMap::new(),
            module_type_actuals: BTreeMap::new(),
            bound_arguments: HashMap::new(),
            bound_held_types: HashMap::new(),
            port_instances: HashMap::new(),
            member_qualifiers: HashMap::new(),
            event_typed: HashSet::new(),
            assigned_names: HashMap::new(),
            static_property_ranges: BTreeMap::new(),
            variable_lifetimes: BTreeMap::new(),
            split_ports: BTreeSet::new(),
            typed_net_ports: BTreeMap::new(),
            net_candidates: BTreeMap::new(),
            defaulted_ports: BTreeSet::new(),
            typed: Vec::new(),
            binding_ports: false,
            implicit_ports: Vec::new(),
            actual_uses: HashMap::new(),
            plan: None,
            instance_scopes: Vec::new(),
            wildcard_uses: None,
            out_of_block: BTreeMap::new(),
            out_of_block_bodies: BTreeMap::new(),
            out_of_block_constraints: BTreeMap::new(),
            refused_outside: BTreeSet::new(),
            extern_methods: BTreeSet::new(),
            implicit_net_uses: BTreeMap::new(),
            forbidden_bound_nets: BTreeMap::new(),
            binds: Vec::new(),
            bound: BTreeMap::new(),
            in_bind: InBind::None,
            bind_sites: None,
            config_lens: None,
            checker_scope: None,
            coverage_filter: None,
            array_iterators: Vec::new(),
            inline_constraints: Vec::new(),
            in_bins: None,
            coverage_options: BTreeSet::new(),
            coverage_owner: BTreeMap::new(),
            walk_depth: 0,
            walk_depth_limit: resolve::MAX_WALK_DEPTH,
            depth_reported: false,
            constraint_loops: BTreeMap::new(),
            pattern_scopes: BTreeMap::new(),
            pattern_starts: BTreeMap::new(),
            pattern_values: BTreeMap::new(),
            randomized: BTreeMap::new(),
            scope_randomize: BTreeSet::new(),
        };
        builder.unit = builder.new_scope(ScopeKind::Unit, None, None, None, 0);
        builder.collect_elements();
        builder.declare_std();
        builder.declare_unit();
        // A package is built before what imports it.
        let collected = builder.elements.len();
        for element in 0..collected {
            if builder.elements[element].kind == ElementKind::Package {
                builder.build_element(element);
            }
        }
        for element in 0..collected {
            if builder.elements[element].kind != ElementKind::Package {
                builder.build_element(element);
            }
        }
        // Use the growing element table as a work list. Each body declares
        // its nested modules, interfaces and programs without recursion.
        // Nested classes and checkers are built at their declarations.
        let mut next = collected;
        while next < builder.elements.len() {
            if builder.is_nested(next) {
                builder.build_element(next);
            }
            next += 1;
        }
        for (element, owner, item) in std::mem::take(&mut builder.modport_items) {
            builder.define_modport(element, owner, &item);
        }
        builder.name_generate_blocks();
        builder.index_scopes();
        builder
    }

    pub(crate) fn run(sources: Vec<SourceFile>) -> Design {
        let mut builder = Self::collect(sources);
        builder.resolve();
        builder.diagnostics.sort_by(|a, b| {
            (a.file, a.range.start, a.range.end).cmp(&(b.file, b.range.start, b.range.end))
        });
        // The names of `std` are none of the files'.
        if let Some(std) = builder.std_file() {
            builder.references.retain(|name| name.file != std);
        }
        let Builder {
            files,
            std,
            unit,
            elements,
            scopes,
            symbols,
            instances,
            references,
            diagnostics,
            ..
        } = builder;
        Design {
            files,
            std,
            unit,
            elements,
            scopes,
            symbols,
            instances,
            references,
            diagnostics,
        }
    }

    pub(super) fn new_scope(
        &mut self,
        kind: ScopeKind,
        name: Option<String>,
        parent: Option<ScopeId>,
        node: Option<SyntaxNode>,
        file: FileId,
    ) -> ScopeId {
        let id = self.scopes.len();
        self.explicit_imports.push(Vec::new());
        self.types.push(Vec::new());
        self.scopes.push(Scope {
            kind,
            name,
            parent,
            node,
            file,
            element: None,
            owner: None,
            symbols: BTreeMap::new(),
            wildcard_imports: Vec::new(),
            explicit_import_sites: BTreeMap::new(),
            bound_nets: BTreeSet::new(),
            active_wildcards: BTreeMap::new(),
            imported: BTreeMap::new(),
            exports: Vec::new(),
            coverage: BTreeMap::new(),
        });
        id
    }

    pub(super) fn error(&mut self, file: FileId, range: TextRange, message: String) {
        // A clause read twice, as an `extends` clause is when its base is
        // read and when the class is walked, reports a problem once. The
        // entry counts only while the diagnostic it names is still listed.
        if let Some(&index) = self.base_reported.get(&(file, range, message.clone())) {
            let seen = self.diagnostics.get(index);
            if seen.is_some_and(|seen| {
                seen.file == file && seen.range == range && seen.message == message
            }) {
                return;
            }
        }
        self.diagnostics.push(Diagnostic {
            file,
            range,
            message,
        });
    }

    /// `line:column` of the start of a range in its file.
    pub(super) fn position(&self, file: FileId, range: TextRange) -> String {
        self.files[file]
            .parse
            .line_index()
            .span(self.files[file].parse.source(), range.start)
            .to_string()
    }

    /// Declares `name` in `scope`, or reports that the scope declares it
    /// already. Two explicit imports of one name are one symbol.
    pub(super) fn declare(
        &mut self,
        scope: ScopeId,
        name: &str,
        kind: SymbolKind,
        node: SyntaxNode,
        file: FileId,
    ) -> Option<SymbolId> {
        let name = identifier_key(name);
        if name.is_empty() {
            return None;
        }
        let definition = scope == self.unit
            && matches!(kind, SymbolKind::Element(id)
            if self.elements[id].kind.is_instantiated() || self.elements[id].kind == ElementKind::Primitive);
        let package = scope == self.unit
            && matches!(kind, SymbolKind::Element(id)
            if self.elements[id].kind == ElementKind::Package);
        let names = if definition {
            &mut self.definitions
        } else if package {
            &mut self.packages
        } else if kind == SymbolKind::PortAlias {
            let element = self.scopes[scope]
                .element
                .expect("a port belongs to an element");
            &mut self.elements[element].ports
        } else {
            &mut self.scopes[scope].symbols
        };
        if let Some(&first) = names.get(name) {
            let first_kind = self.symbols[first].kind.clone();
            if let SymbolKind::Port { direction } = first_kind {
                if split_port_type(direction, &kind) && self.split_ports.remove(&first) {
                    return Some(first);
                }
            }
            let both_imports = matches!(
                (&first_kind, &kind),
                (SymbolKind::Imported { .. }, SymbolKind::Imported { .. })
            );
            if both_imports {
                return Some(first);
            }
            // A class is the definition of a forward typedef of its name
            // declared before it in the scope (IEEE 1800 §6.18, §8.27): the
            // forward declaration stays the symbol of the name, which is
            // declared from there on and is the class from here on.
            if let SymbolKind::Element(element) = kind {
                if self.elements[element].kind == ElementKind::Class
                    && self.completes_forward_typedef(first, file, &node)
                {
                    self.symbols[first].kind = kind;
                    return Some(first);
                }
            }
            let first = &self.symbols[first];
            let (first_file, first_node) = first.declared_from();
            let message = if matches!(&first_kind, SymbolKind::Imported { .. })
                || matches!(&kind, SymbolKind::Imported { .. })
            {
                format!(
                    "`{name}` is imported into this scope and also declared here; the import is at {}",
                    self.position(first_file, first_node.text_range())
                )
            } else {
                format!(
                    "`{name}` is already declared in this scope as {}; the first declaration is at {}",
                    first_kind.as_str(),
                    self.position(first_file, first_node.text_range())
                )
            };
            self.error(file, node.text_range(), message);
            return None;
        }
        let id = self.symbols.len();
        self.symbols.push(Symbol {
            name: name.to_owned(),
            kind,
            net_type: None,
            scope,
            file,
            node,
            forward: None,
            members: None,
            array: false,
        });
        names.insert(name.to_owned(), id);
        self.declare_index_keys(scope, file, id);
        Some(id)
    }

    /// Declares an inline associative key in its lexical scope along with
    /// the array `symbol` declares. Hierarchical uses may be walked before
    /// this declaration.
    fn declare_index_keys(&mut self, scope: ScopeId, file: FileId, symbol: SymbolId) {
        let declaration = self.symbols[symbol].node.clone();
        for key in declaration
            .child_nodes(UNPACKED_DIMENSION)
            .filter_map(|dim| dim.child_node(DATA_TYPE).and_then(DataType::cast))
        {
            let members = self.inline_members(scope, file, None, &key);
            let node = key.syntax().clone();
            let location = resolve::source_loc(file, &node);
            let ty = TypeRef {
                shape: ArrayShape::of_type(scope, &key),
                name: TypeName::Inline {
                    scope,
                    node,
                    members,
                },
                arguments: Vec::new(),
            };
            self.class_type_uses.insert(location, (scope, ty));
        }
    }

    fn new_element(
        &mut self,
        kind: ElementKind,
        name: &str,
        parent: ScopeId,
        node: SyntaxNode,
        file: FileId,
    ) -> ElementId {
        // The scope and element carry the name the symbol table keys.
        let name = identifier_key(name);
        let scope_kind = match kind {
            ElementKind::Module | ElementKind::Macromodule => ScopeKind::Module,
            ElementKind::Interface => ScopeKind::Interface,
            ElementKind::Program => ScopeKind::Program,
            ElementKind::Package => ScopeKind::Package,
            ElementKind::Class => ScopeKind::Class,
            ElementKind::Checker => ScopeKind::Checker,
            _ => ScopeKind::Block,
        };
        let id = self.elements.len();
        let scope = self.new_scope(
            scope_kind,
            Some(name.to_owned()),
            Some(parent),
            Some(node.clone()),
            file,
        );
        self.scopes[scope].element = Some(id);
        self.elements.push(Element {
            kind,
            name: name.to_owned(),
            scope,
            node: node.clone(),
            file,
            scopes: Vec::new(),
            ports: BTreeMap::new(),
            port_order: Vec::new(),
            modports: BTreeMap::new(),
            reexports: BTreeMap::new(),
            exports: Vec::new(),
            base: None,
            base_arguments: Vec::new(),
            further_bases: Vec::new(),
            implemented: Vec::new(),
            interface_class: kind == ElementKind::Class
                && ClassDecl::from_syntax(node.clone()).is_interface(),
        });
        if let Some(symbol) = self.declare(parent, name, SymbolKind::Element(id), node, file) {
            self.symbols[symbol].members = Some(scope);
        }
        id
    }

    /// The first pass: every compilation-unit definition, by name.
    fn collect_elements(&mut self) {
        for file in 0..self.files.len() {
            let root = self.files[file].parse.syntax();
            let source = ast::SourceFile::cast(root).expect("the root is a source file");
            for description in source.definitions() {
                let kind = match &description {
                    Description::Module(module) => {
                        if module.keyword() == Some("macromodule") {
                            ElementKind::Macromodule
                        } else {
                            ElementKind::Module
                        }
                    }
                    Description::Udp(_) => ElementKind::Primitive,
                    Description::Config(_) => ElementKind::Config,
                    Description::Interface(_) => ElementKind::Interface,
                    Description::Package(_) => ElementKind::Package,
                    Description::Program(_) => ElementKind::Program,
                    Description::Class(_) => ElementKind::Class,
                    Description::Checker(_) => ElementKind::Checker,
                };
                let Some(name) = description.name() else {
                    continue;
                };
                self.new_element(kind, name, self.unit, description.syntax().clone(), file);
            }
        }
    }

    /// Reads the built-in package `std` (IEEE 1800 §26.7) when a file names
    /// it, as a file after the others. A package of that name the files
    /// declare is the one `std::` reads.
    fn declare_std(&mut self) {
        if !self.files.iter().any(|file| builtin::is_named(&file.parse)) {
            return;
        }
        let parse = iapyx_syntax::Language::SystemVerilog.parse(builtin::SOURCE);
        let node = parse
            .syntax()
            .child_node(PACKAGE_DECL)
            .expect("the source of `std` is one package");
        let file = self.files.len();
        self.files.push(File {
            name: builtin::PACKAGE.to_owned(),
            parse,
        });
        let declared = self.packages.remove(builtin::PACKAGE);
        let kind = ElementKind::Package;
        self.std = Some(self.new_element(kind, builtin::PACKAGE, self.unit, node, file));
        if let Some(declared) = declared {
            self.packages.insert(builtin::PACKAGE.to_owned(), declared);
        }
    }

    /// The file of the built-in package `std`, when it is read.
    pub(super) fn std_file(&self) -> Option<FileId> {
        self.std.map(|package| self.elements[package].file)
    }

    /// Declares what the files declare outside every description.
    fn declare_unit(&mut self) {
        for file in 0..self.files.len() {
            let root = self.files[file].parse.syntax();
            for item in root.child_nodes(MODULE_ITEM) {
                self.declare_item(self.unit, file, Item::from_node(item));
            }
        }
    }

    fn build_element(&mut self, element: ElementId) {
        let (kind, scope, node, file) = {
            let element = &self.elements[element];
            (
                element.kind,
                element.scope,
                element.node.clone(),
                element.file,
            )
        };
        match kind {
            kind if kind.is_instantiated() => {
                let header = node
                    .child_node(MODULE_HEADER)
                    .and_then(ast::ModuleHeader::cast);
                let ports = header.as_ref().and_then(ast::ModuleHeader::ports);
                self.declare_header(scope, file, header);
                for item in node.child_nodes(MODULE_ITEM).map(Item::from_node) {
                    self.declare_item(scope, file, item);
                }
                if let Some(ports) = ports {
                    self.index_ports(element, scope, file, &ports);
                }
            }
            ElementKind::Package => {
                let package = ast::PackageDecl::from_syntax(node);
                for item in package.items() {
                    self.declare_item(scope, file, item);
                }
            }
            ElementKind::Class => self.build_class(scope, &ClassDecl::from_syntax(node)),
            ElementKind::Checker => {
                let checker = ast::CheckerDecl::from_syntax(node);
                self.build_checker(element, scope, file, &checker);
            }
            ElementKind::Config => {
                // A configuration declares local parameters (IEEE 1800 §33.4.3).
                let config = ast::ConfigDecl::from_syntax(node);
                for param in config.localparams() {
                    self.declare_params(scope, file, &param, false);
                }
            }
            _ => {}
        }
    }

    /// A checker is a scope (IEEE 1800 §17.2): its formal arguments and what
    /// its body declares are its names. An omitted direction inherits from
    /// the previous formal and defaults to input for the first formal.
    /// When neither direction nor type is written, the formal inherits the
    /// previous type and defaults to untyped for the first formal. An
    /// explicit direction requires a type. Each formal is a port an
    /// instantiation connects (§17.3).
    fn build_checker(
        &mut self,
        element: ElementId,
        scope: ScopeId,
        file: FileId,
        checker: &ast::CheckerDecl,
    ) {
        if let Some(ports) = checker.ports() {
            let mut direction = Direction::Input;
            let mut ty = None;
            let mut symbols = Vec::new();
            for port in ports.ports() {
                if !port.inherits_type() {
                    self.bind_declared_type(scope, file, ty.take(), std::mem::take(&mut symbols));
                    ty = port.child(DATA_TYPE).and_then(DataType::cast);
                }
                if let Some(written) = port.direction().and_then(Direction::parse) {
                    direction = written;
                }
                let node = port.syntax().clone();
                let Some(symbol) = port.name().and_then(|name| {
                    self.declare(scope, name, SymbolKind::Port { direction }, node, file)
                }) else {
                    continue;
                };
                let name = self.symbols[symbol].name.clone();
                self.elements[element].ports.insert(name, symbol);
                self.push_port_slot(element, Some(symbol), None);
                symbols.push(symbol);
            }
            self.bind_declared_type(scope, file, ty, symbols);
        }
        for item in checker.items() {
            self.declare_item(scope, file, Item::from_node(item.syntax().clone()));
        }
    }

    fn declare_header(&mut self, scope: ScopeId, file: FileId, header: Option<ast::ModuleHeader>) {
        let Some(header) = header else {
            return;
        };
        for import in header.imports() {
            self.declare_import(scope, file, &import);
        }
        if let Some(params) = header.params() {
            self.declare_params(scope, file, &params, false);
        }
        if let Some(ports) = header.ports() {
            let mut ports = ports.ports().filter_map(ast::PortDecl::cast).peekable();
            let mut direction = Direction::Inout;
            while let Some(header) = ports.next() {
                if let Some(written) = header.direction().and_then(Direction::parse) {
                    direction = written;
                }
                if header.syntax().child_node(ARG_LIST).is_some() {
                    // An explicit .external(expression) has no type for the next port to inherit.
                    continue;
                }
                let mut items = header.names();
                // With no header of its own a declarator inherits the preceding
                // port's type, including its interface and modport (§23.2.2.3).
                while let Some(port) = ports.next_if(ast::PortDecl::inherits_type) {
                    items.extend(port.names());
                }
                self.declare_port(scope, file, &header, direction, items, false);
            }
        }
    }

    /// Index the names available for named connections after non-ANSI body
    /// declarations are known, with the order of the header, which an
    /// ordered connection connects by (IEEE 1800 §23.3.2.1). An empty slot,
    /// unnamed select or concatenation holds its position and names no port.
    fn index_ports(
        &mut self,
        element: ElementId,
        scope: ScopeId,
        file: FileId,
        ports: &ast::PortList,
    ) {
        for port in ports.ports() {
            if let Some(args) = port.child_node(ARG_LIST).and_then(ast::ArgList::cast) {
                let alias = port.child_text(NAME).and_then(|name| {
                    self.declare(scope, name, SymbolKind::PortAlias, port.clone(), file)
                });
                let backing = simple_port_alias(&args)
                    .and_then(|name| self.scopes[scope].symbols.get(&name).copied());
                self.push_port_slot(element, alias, backing);
                continue;
            }
            let plain = port
                .child_node(PATH_EXPR)
                .and_then(|path| plain_port_name(&path));
            let before = self.elements[element].port_order.len();
            for item in port.child_nodes(DECL_ITEM).chain(plain) {
                let Some(name) = path::identifier(&item) else {
                    self.elements[element].port_order.push(None);
                    continue;
                };
                let Some(&symbol) = self.scopes[scope].symbols.get(&name) else {
                    self.elements[element].port_order.push(None);
                    continue;
                };
                // A header name is a port only when the body declares it as
                // one (IEEE 1800 §23.2.2.1). A body declaration with a named
                // type may turn out to be an interface port; the type
                // resolves later.
                let named_type = || {
                    self.types[scope]
                        .iter()
                        .any(|pending| pending.symbols.contains(&symbol))
                };
                let port = (self.symbols[symbol].kind.is_port_declaration()
                    || (self.symbols[symbol].kind == SymbolKind::Var && named_type()))
                .then_some(symbol);
                if let Some(port) = port {
                    self.elements[element].ports.insert(name, port);
                }
                self.push_port_slot(element, port, port);
            }
            if self.elements[element].port_order.len() == before {
                self.elements[element].port_order.push(None);
            }
        }
    }

    fn push_port_slot(
        &mut self,
        element: ElementId,
        formal: Option<SymbolId>,
        backing: Option<SymbolId>,
    ) {
        let ports = &mut self.elements[element].port_order;
        let position = ports.len();
        ports.push(formal);
        if let Some(formal) = formal {
            let backing = backing.unwrap_or(formal);
            let slot = PortSlot {
                position,
                formal,
                backing,
            };
            // The external name always identifies its own slot, including when
            // an earlier alias also mentions that name in its backing expression.
            self.port_slots.insert(formal, slot);
            self.port_slots.entry(backing).or_insert(slot);
        }
    }

    fn declare_params(
        &mut self,
        scope: ScopeId,
        file: FileId,
        params: &ParamDecl,
        body_local: bool,
    ) {
        // Header entries have individual PARAM_DECL wrappers. In a body their
        // types and assignments are siblings in a single declaration.
        let mut entries = params.syntax().child_nodes(PARAM_DECL).peekable();
        let body = entries.peek().is_none().then(|| params.syntax().clone());
        let mut local = body_local;
        let mut type_parameter = false;
        let mut has_overridable_type = false;
        let mut ty = None;
        let mut symbols = Vec::new();
        for entry in entries.chain(body) {
            for child in entry.children_with_tokens() {
                match child {
                    SyntaxElement::Node(node) if node.kind() == PARAM_ASSIGN => {
                        let assign = ParamAssign::from_syntax(node);
                        if let Some(name) = assign.name() {
                            let kind = if type_parameter {
                                SymbolKind::TypeParam { local }
                            } else {
                                SymbolKind::Param { local }
                            };
                            if let Some(symbol) =
                                self.declare(scope, name, kind, assign.syntax().clone(), file)
                            {
                                // The declaration groups below drain `symbols`.
                                // Remember every successfully declared overridable type.
                                has_overridable_type |= type_parameter && !local;
                                symbols.push(symbol);
                            }
                        }
                    }
                    child
                        if matches!(
                            child.kind(),
                            DATA_TYPE
                                | KW_parameter
                                | KW_localparam
                                | KW_type
                                | KW_event
                                | SIGNING
                                | DIMENSION
                        ) || child.kind().is_data_type_keyword() =>
                    {
                        self.bind_declared_type(
                            scope,
                            file,
                            ty.take(),
                            std::mem::take(&mut symbols),
                        );
                        type_parameter = child.kind() == KW_type;
                        match child {
                            SyntaxElement::Node(node) => ty = DataType::cast(node),
                            SyntaxElement::Token(token)
                                if matches!(token.kind(), KW_parameter | KW_localparam) =>
                            {
                                local = body_local || token.kind() == KW_localparam;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(element) = self.scopes[scope].element {
            if self.elements[element].kind.is_instantiated() && has_overridable_type {
                self.modules_with_type_parameters.insert(element);
            }
        }
        self.bind_declared_type(scope, file, ty, symbols);
    }

    /// Declares ports that share a header, keeping unpacked dimensions per name.
    fn declare_port(
        &mut self,
        scope: ScopeId,
        file: FileId,
        port: &ast::PortDecl,
        direction: Direction,
        items: Vec<ast::DeclItem>,
        body_declaration: bool,
    ) {
        let node = port.syntax();
        let generic = node.first_token().is_some_and(|t| t.kind() == KW_interface);
        let mut names = node.child_nodes(NAME);
        let interface_name = if generic { None } else { names.next() };
        let modport = names.next().and_then(|name| path::identifier(&name));
        let data_type = port.data_type();
        let named = interface_name.or_else(|| {
            data_type
                .as_ref()?
                .type_name()
                .map(|path| path.syntax().clone())
        });
        // Without a direction, a lone type name can denote either an interface
        // or a data type. Resolve it after the package imports are bound.
        let interface_candidate = port.direction().is_none()
            && named.is_some()
            && !port.is_var()
            && port.net_type().is_none();
        let kind = if generic || modport.is_some() {
            SymbolKind::InterfacePort {
                interface: None,
                modport,
                generic,
            }
        } else {
            SymbolKind::Port { direction }
        };
        let split = body_declaration
            && port.direction().is_some()
            && port.net_type().is_none()
            && !port.is_var()
            && named.is_none()
            && data_type.is_none();
        // A net port writes no `var`, and a `ref` port is no net (A.2.2.1).
        let net = !port.is_var() && port.net_type().is_none() && direction != Direction::Ref;
        let mut symbols = Vec::new();
        let mut members = None;
        for item in items {
            let name = item.name().unwrap_or_default();
            let prior = self.scopes[scope]
                .symbols
                .get(identifier_key(name))
                .copied()
                .filter(|&symbol| {
                    split
                        && (split_port_type(direction, &self.symbols[symbol].kind)
                            || direction != Direction::Ref
                                && self.net_candidates.contains_key(&symbol))
                });
            let symbol = if let Some(symbol) = prior {
                // `nt n; output n;`: keep where the net is declared.
                if let Some(declarator) = self.net_candidates.remove(&symbol) {
                    self.typed_net_ports.insert(symbol, declarator);
                }
                let declaration = &mut self.symbols[symbol];
                declaration.kind = kind.clone();
                declaration.node = item.syntax().clone();
                symbol
            } else {
                let Some(symbol) =
                    self.declare(scope, name, kind.clone(), item.syntax().clone(), file)
                else {
                    continue;
                };
                if split {
                    self.split_ports.insert(symbol);
                }
                symbol
            };
            if let Some(net) = port.net_type().and_then(NetType::parse) {
                self.symbols[symbol].net_type = Some(net);
            }
            self.symbols[symbol].array |= item.dimensions().next().is_some();
            if let Some(ty) = &data_type {
                self.symbols[symbol].members = *members
                    .get_or_insert_with(|| self.inline_members(scope, file, Some(symbol), ty));
            }
            // Only a header declaration gives a default: a non-ANSI
            // declaration in the body takes no initializer (A.2.1.2).
            if item.value().is_some()
                && !body_declaration
                && matches!(
                    kind,
                    SymbolKind::Port {
                        direction: Direction::Input
                    }
                )
            {
                self.defaulted_ports.insert(symbol);
            }
            symbols.push(symbol);
        }
        if let Some(node) = named {
            self.types[scope].push(PendingType {
                node,
                symbols,
                interface_candidate,
                data_type,
                net,
                delayed: false,
            });
        }
    }

    /// The members of a type declared in place: a struct, a union or an
    /// enum written in the declaration itself. `owner` is the symbol whose
    /// type it is, when a declaration writes it; `None` where a type
    /// parameter is given the type.
    pub(super) fn inline_members(
        &mut self,
        scope: ScopeId,
        file: FileId,
        owner: Option<SymbolId>,
        data_type: &DataType,
    ) -> Option<ScopeId> {
        if let Some(structure) = data_type.struct_decl() {
            return Some(self.member_scope(scope, file, owner, structure.members()));
        }
        if let Some(union) = data_type.union_decl() {
            let members = self.member_scope(scope, file, owner, union.members());
            self.union_members.insert(members);
            return Some(members);
        }
        if let Some(enumeration) = data_type.enum_decl() {
            let members = self.new_scope(ScopeKind::Enum, None, Some(scope), None, file);
            self.scopes[members].owner = owner;
            for literal in enumeration.names() {
                let Some(identifier) = literal.name() else {
                    continue;
                };
                let names = match enum_member_names(identifier, literal.range()) {
                    Ok(names) => names,
                    Err((range, message)) => {
                        self.error(file, range, message);
                        continue;
                    }
                };
                for name in names {
                    if let Some(symbol) = self.declare(
                        scope,
                        &name,
                        SymbolKind::EnumLiteral,
                        literal.syntax().clone(),
                        file,
                    ) {
                        self.scopes[members]
                            .symbols
                            .insert(self.symbols[symbol].name.clone(), symbol);
                    }
                }
            }
            return Some(members);
        }
        None
    }

    /// The scope of the members of a struct or a union written in place
    /// (IEEE 1800 §7.2, §7.3). Its parent is the scope the type is written
    /// in, where the types of its fields are read.
    fn member_scope(
        &mut self,
        parent: ScopeId,
        file: FileId,
        owner: Option<SymbolId>,
        members: impl Iterator<Item = StructMember>,
    ) -> ScopeId {
        let scope = self.new_scope(ScopeKind::Struct, None, Some(parent), None, file);
        self.scopes[scope].owner = owner;
        for member in members {
            let mut symbols = Vec::new();
            for item in member.names() {
                let name = item.name().unwrap_or_default();
                if let Some(symbol) =
                    self.declare(scope, name, SymbolKind::Var, item.syntax().clone(), file)
                {
                    self.symbols[symbol].array = item.dimensions().next().is_some();
                    if writes_event(member.syntax()) {
                        self.event_typed.insert(symbol);
                    }
                    symbols.push(symbol);
                }
            }
            // Field types are looked up where the aggregate was declared.
            self.bind_declared_type(parent, file, member.data_type(), symbols);
        }
        scope
    }

    pub(super) fn declare_item(&mut self, scope: ScopeId, file: FileId, item: Item) {
        match item {
            Item::Port(port) => {
                let direction = port
                    .direction()
                    .and_then(Direction::parse)
                    .unwrap_or(Direction::Inout);
                self.declare_port(scope, file, &port, direction, port.names(), true);
            }
            Item::Param(param) => {
                // Even an empty parameter port list makes body parameters local (§6.20.4).
                let body_local = self.scopes[scope]
                    .node
                    .as_ref()
                    .and_then(|node| node.child_node(MODULE_HEADER))
                    .is_some_and(|header| header.child_node(PARAM_DECL).is_some());
                self.declare_params(scope, file, &param, body_local);
            }
            Item::Net(net) => {
                let mut symbols = Vec::new();
                let net_type = net.net_type().and_then(NetType::parse);
                for item in net.names() {
                    let name = item.name().unwrap_or_default();
                    if let Some(symbol) =
                        self.declare(scope, name, SymbolKind::Net, item.syntax().clone(), file)
                    {
                        self.symbols[symbol].net_type = net_type;
                        self.symbols[symbol].array |= item.dimensions().next().is_some();
                        symbols.push(symbol);
                    }
                }
                self.bind_declared_type(
                    scope,
                    file,
                    net.child(DATA_TYPE).and_then(DataType::cast),
                    symbols,
                );
            }
            Item::Var(var) => self.declare_var(scope, file, &var),
            Item::Event(node) | Item::Genvar(node) => {
                let kind = if node.kind() == EVENT_DECL {
                    SymbolKind::Event
                } else {
                    SymbolKind::Genvar
                };
                for item in node.child_nodes(DECL_ITEM) {
                    let item = ast::DeclItem::from_syntax(item);
                    let name = item.name().unwrap_or_default();
                    let declared =
                        self.declare(scope, name, kind.clone(), item.syntax().clone(), file);
                    if let Some(symbol) = declared {
                        self.symbols[symbol].array |= item.dimensions().next().is_some();
                    }
                }
            }
            Item::Specparam(specparam) => {
                for assign in specparam.assignments() {
                    let name = assign.name().unwrap_or_default();
                    self.declare(
                        scope,
                        name,
                        SymbolKind::Specparam,
                        assign.syntax().clone(),
                        file,
                    );
                }
            }
            Item::Instantiation(instantiation) => {
                let gate = instantiation.is_gate();
                let target = instantiation.syntax().child_node(PATH_EXPR);
                // The bare `#value` counts as a value here, though it is
                // the delay of a primitive's instance: no primitive has a
                // type parameter.
                let mut parameterized_instantiation =
                    (!instantiation.param_values(false).is_empty())
                        .then(|| instantiation.syntax().clone());
                for instance in instantiation.instances() {
                    let Some(name) = instance.name().map(str::to_owned) else {
                        continue;
                    };
                    let Some(symbol) = self.declare(
                        scope,
                        &name,
                        SymbolKind::Instance { target: None, gate },
                        instance.syntax().clone(),
                        file,
                    ) else {
                        continue;
                    };
                    self.symbols[symbol].array = instance.array().is_some();
                    if let Some(target) = &target {
                        self.targets.push(PendingTarget {
                            scope,
                            symbol,
                            node: target.clone(),
                            parameterized_instantiation: parameterized_instantiation.take(),
                            procedural: None,
                        });
                    }
                }
            }
            Item::Function(_) => {
                let node = item.syntax().clone();
                self.declare_subprogram(
                    scope,
                    file,
                    &node,
                    ScopeKind::Function,
                    SymbolKind::Function,
                );
            }
            Item::Task(_) => {
                let node = item.syntax().clone();
                self.declare_subprogram(scope, file, &node, ScopeKind::Task, SymbolKind::Task);
            }
            Item::Generate(region) => {
                for item in region.items() {
                    self.declare_generate_item(scope, file, &item);
                }
            }
            Item::GenerateConstruct(node) => self.declare_generate(scope, file, &node),
            Item::Typedef(typedef) => self.declare_typedef(scope, file, &typedef),
            Item::Import(import) => self.declare_import(scope, file, &import),
            Item::Export(node) => self.scopes[scope].exports.push(node),
            Item::Modport(modport) => {
                if let Some(element) = self.element_of(scope) {
                    for item in modport.items() {
                        if let Some(owner) = item.name().and_then(|name| {
                            self.declare(
                                scope,
                                name,
                                SymbolKind::Modport,
                                item.syntax().clone(),
                                file,
                            )
                        }) {
                            self.modport_items.push((element, owner, item));
                        }
                    }
                }
            }
            Item::Nettype(node) => self.declare_nettype(scope, file, &node),
            Item::Let(node) => {
                self.declare_subprogram(scope, file, &node, ScopeKind::Block, SymbolKind::Let);
            }
            Item::Class(_) => {
                let class = ClassDecl::from_syntax(item.syntax().clone());
                let name = class.name().unwrap_or_default();
                let node = class.syntax().clone();
                let element = self.new_element(ElementKind::Class, name, scope, node.clone(), file);
                self.build_class(self.elements[element].scope, &ClassDecl::from_syntax(node));
            }
            Item::Clocking(clocking) => self.build_clocking(scope, file, &clocking),
            Item::Property(property) => {
                let node = property.syntax().clone();
                self.declare_subprogram(scope, file, &node, ScopeKind::Block, SymbolKind::Property);
            }
            Item::Sequence(sequence) => {
                let node = sequence.syntax().clone();
                self.declare_subprogram(scope, file, &node, ScopeKind::Block, SymbolKind::Sequence);
            }
            Item::Constraint(constraint) => self.declare_constraint(scope, file, &constraint),
            Item::Covergroup(covergroup) => self.build_covergroup(scope, file, &covergroup),
            Item::Checker(_) => {
                let checker = ast::CheckerDecl::from_syntax(item.syntax().clone());
                let name = checker.name().unwrap_or_default();
                let element = self.new_element(
                    ElementKind::Checker,
                    name,
                    scope,
                    checker.syntax().clone(),
                    file,
                );
                self.build_checker(element, self.elements[element].scope, file, &checker);
            }
            Item::Specify(block) => {
                for item in block.items() {
                    if let ast::SpecifyKind::Specparam(specparam) = item.kind() {
                        for assign in specparam.assignments() {
                            let name = assign.name().unwrap_or_default();
                            self.declare(
                                scope,
                                name,
                                SymbolKind::Specparam,
                                assign.syntax().clone(),
                                file,
                            );
                        }
                    }
                }
            }
            Item::Process(node) => self.walk_statements(scope, file, &node, Some(node.kind())),
            Item::Assertion(node) => {
                // The assertion item's label names the block around the
                // assertion and its actions (§9.3.5, §16.3, §16.14).
                let inner = node.child_node(NAME).map_or(scope, |label| {
                    self.declare_statement_block(scope, file, &node, Some(label))
                });
                self.walk_statements(inner, file, &node, None);
            }
            Item::Bind(node) => self.binds.push(PendingBind {
                scope,
                file,
                node,
                form: BindForm::Unread,
                placed: Vec::new(),
            }),
            Item::Module(_) | Item::Interface(_) | Item::Program(_) => {
                self.declare_nested_element(scope, file, &item);
            }
            Item::Assign(_)
            | Item::Defparam(_)
            | Item::Timeunit(_)
            | Item::Macro(_)
            | Item::DefaultDisable(_)
            | Item::Dpi(_)
            | Item::ExternHeader(_)
            | Item::Error(_) => {}
        }
    }

    /// A module, interface or program declared in a body (IEEE 1800 §23.4, §24.3, §25.3;
    /// §A.1.4, §A.1.6). Its name is one of the names of that body and not
    /// of the definitions name space (§3.13 a, e), so two bodies each
    /// declare their own. Its own body is a scope inside the one that
    /// declares it: a name declared there is visible in it unless a local
    /// name hides it (§23.4).
    fn declare_nested_element(&mut self, scope: ScopeId, file: FileId, item: &Item) {
        let (kind, name) = match item {
            Item::Interface(interface) => (ElementKind::Interface, interface.name()),
            Item::Program(program) => (ElementKind::Program, program.name()),
            Item::Module(module) => {
                let kind = if module.keyword() == Some("macromodule") {
                    ElementKind::Macromodule
                } else {
                    ElementKind::Module
                };
                (kind, module.name())
            }
            _ => unreachable!("a nested declaration"),
        };
        if let Some(name) = name {
            self.new_element(kind, name, scope, item.syntax().clone(), file);
        }
    }

    /// Whether a module, an interface or a program is declared in the body
    /// of another and so is no definition of the compilation unit.
    pub(super) fn is_nested(&self, element: ElementId) -> bool {
        self.elements[element].kind.is_instantiated()
            && self.scopes[self.elements[element].scope].parent != Some(self.unit)
    }

    /// A clocking block has its own scope for assertion item declarations
    /// (IEEE 1800 §14.2, A.6.11), even when its header omits the name.
    fn build_clocking(&mut self, scope: ScopeId, file: FileId, clocking: &ast::ClockingDecl) {
        if clocking.is_default_reference() {
            return;
        }
        let node = clocking.syntax();
        let name = clocking.name();
        let symbol = name
            .and_then(|name| self.declare(scope, name, SymbolKind::Clocking, node.clone(), file));
        let inner = self.new_scope(
            ScopeKind::Clocking,
            name.map(|name| identifier_key(name).to_owned()),
            Some(scope),
            Some(node.clone()),
            file,
        );
        for item in clocking.items() {
            self.declare_item(inner, file, Item::from_node(item.syntax().clone()));
        }
        if let Some(symbol) = symbol {
            self.declare_clocking_members(symbol, inner, file, clocking);
        }
    }

    /// What `cb.name` reads: the assertion items the block declares and its
    /// signals (IEEE 1800 §14.2). The signals are kept out of the lexical
    /// scope, so that the event and the expressions of the block go on
    /// reading the declarations they are written over. A signal declared
    /// twice is left to elaboration, which reports it.
    fn declare_clocking_members(
        &mut self,
        owner: SymbolId,
        inner: ScopeId,
        file: FileId,
        clocking: &ast::ClockingDecl,
    ) {
        let name = self.symbols[owner].name.clone();
        let parent = self.symbols[owner].scope;
        let members = self.new_scope(ScopeKind::Clocking, Some(name), Some(parent), None, file);
        self.scopes[members].symbols = self.scopes[inner].symbols.clone();
        for signal in clocking.items().flat_map(|item| item.signals()) {
            let node = signal.syntax();
            let Some(name) = node
                .child_node(NAME)
                .and_then(|name| path::identifier(&name))
            else {
                continue;
            };
            if !self.scopes[members].symbols.contains_key(&name) {
                self.declare(
                    members,
                    &name,
                    SymbolKind::ClockingSignal,
                    node.clone(),
                    file,
                );
            }
        }
        self.symbols[owner].members = Some(members);
    }

    /// A covergroup is a scope (IEEE 1800 §19.3): its formal arguments, those
    /// of `with function sample` included, are its names, and its coverpoints
    /// and crosses are its coverage items. A covergroup declared in a class
    /// is embedded: it declares an instance variable of an anonymous
    /// covergroup type, and its name names that variable (§19.4). Anywhere
    /// else its name is the covergroup type, which `new` instantiates.
    fn build_covergroup(&mut self, scope: ScopeId, file: FileId, covergroup: &ast::CovergroupDecl) {
        let Some(name) = covergroup.name().map(str::to_owned) else {
            return;
        };
        let node = covergroup.syntax().clone();
        let group = self.new_scope(
            ScopeKind::Covergroup,
            Some(identifier_key(&name).to_owned()),
            Some(scope),
            Some(node.clone()),
            file,
        );
        let sample_at = node
            .descendant_tokens()
            .find(|token| token.kind() == KW_function)
            .map(|token| token.text_range().start);
        for list in node.child_nodes(ARG_LIST) {
            let sample = sample_at.is_some_and(|at| list.text_range().start >= at);
            self.declare_covergroup_formals(group, file, &list, sample);
        }
        // Names are registered in source order, so that a duplicate is
        // reported at the second declaration; a cross lists coverpoints
        // declared before or after it, so the implicit coverpoints of the
        // crosses come last.
        for item in node.children() {
            match item.kind() {
                COVERPOINT_DECL => self.declare_coverpoint(group, file, &item),
                CROSS_DECL => self.declare_cross(group, file, &item),
                _ => {}
            }
        }
        for item in node.child_nodes(CROSS_DECL) {
            self.declare_implicit_coverpoints(group, file, &item);
        }
        let embedded = self.scopes[scope].kind == ScopeKind::Class;
        let kind = if embedded {
            SymbolKind::Var
        } else {
            SymbolKind::Covergroup
        };
        if let Some(symbol) = self.declare(scope, &name, kind, node, file) {
            self.symbols[symbol].members = Some(group);
        }
    }

    /// The formal arguments of a covergroup, and those of its sample method:
    /// one lexical scope, so a name in both is declared twice (§19.3,
    /// §19.8.1). A formal with no direction is an input (§13.5.1). An
    /// `output` or an `inout` is illegal as a formal argument of a
    /// covergroup, and a formal of the sample method does not take an
    /// `output` either.
    fn declare_covergroup_formals(
        &mut self,
        group: ScopeId,
        file: FileId,
        list: &SyntaxNode,
        sample: bool,
    ) {
        let mut ty = None;
        let mut symbols = Vec::new();
        let mut event = false;
        for port in list.child_nodes(TF_PORT).map(TfPort::from_syntax) {
            if !port.inherits_type() {
                event = writes_event(port.syntax());
                self.bind_declared_type(group, file, ty.take(), std::mem::take(&mut symbols));
                ty = port.child(DATA_TYPE).and_then(DataType::cast);
            }
            for token in port.syntax().descendant_tokens() {
                let written = match token.kind() {
                    KW_output => "output",
                    KW_inout if !sample => "inout",
                    _ => continue,
                };
                let rule = if sample {
                    "a formal argument of the sample method does not take an output direction (§19.8.1)"
                } else {
                    "an output or an inout is illegal as a formal argument of a covergroup (§19.3)"
                };
                self.error(
                    file,
                    token.text_range(),
                    format!(
                        "`{written}` is written before a formal argument of a covergroup: {rule}"
                    ),
                );
            }
            if let Some(name) = port.name() {
                let declared =
                    self.declare(group, name, SymbolKind::Var, port.syntax().clone(), file);
                self.event_typed.extend(declared.filter(|_| event));
                symbols.extend(declared);
            }
        }
        self.bind_declared_type(group, file, ty, symbols);
    }

    /// A coverpoint is named by its label. With no label it takes the name
    /// of the single variable its expression is; a coverpoint of another
    /// expression has no name the language can use (§19.5), but it has bins,
    /// so it has a symbol no name reaches. A data type is written with a
    /// label only. The bins are declared in a scope of the coverpoint, which
    /// a hierarchical name reaches.
    fn declare_coverpoint(&mut self, group: ScopeId, file: FileId, node: &SyntaxNode) {
        if node.child_node(DATA_TYPE).is_some() && coverpoint_label(node).is_none() {
            self.error(
                file,
                node.text_range(),
                "a coverpoint with a data type is named by its label (§19.5)".to_owned(),
            );
        }
        let named = coverpoint_name(node);
        let bins = self.new_scope(
            ScopeKind::Coverpoint,
            named.as_ref().map(|(name, _)| name.clone()),
            Some(group),
            None,
            file,
        );
        self.declare_bins(bins, file, node);
        let symbol = match named {
            Some((name, written)) => self.declare_coverage_item(
                group,
                Some(&name),
                SymbolKind::Coverpoint,
                written,
                file,
            ),
            None => {
                self.declare_coverage_item(group, None, SymbolKind::Coverpoint, node.clone(), file)
            }
        };
        let Some(symbol) = symbol else {
            return;
        };
        self.scopes[bins].owner = Some(symbol);
        self.symbols[symbol].members = Some(bins);
        self.coverage_owner
            .insert((file, node.text_range().start), symbol);
        // The type written before the coverpoint is read where it is.
        if let Some(named) = node
            .child_node(DATA_TYPE)
            .and_then(DataType::cast)
            .and_then(|ty| ty.type_name().map(|named| named.syntax().clone()))
        {
            self.types[group].push(PendingType {
                node: named,
                symbols: vec![symbol],
                interface_candidate: false,
                data_type: node.child_node(DATA_TYPE).and_then(DataType::cast),
                net: false,
                delayed: false,
            });
        }
    }

    fn declare_bins(&mut self, bins: ScopeId, file: FileId, node: &SyntaxNode) {
        for bin in node.child_nodes(BINS_DECL) {
            if let Some(written) = bin.child_node(NAME) {
                if let Some(text) = path::identifier(&written) {
                    self.declare(bins, &text, SymbolKind::Bin, written.clone(), file);
                }
            }
        }
    }

    /// A cross is named by its label, if it has one (§19.6); one with no
    /// label has a symbol no name reaches. The names its list gives are
    /// read in `resolve_cross`.
    fn declare_cross(&mut self, group: ScopeId, file: FileId, node: &SyntaxNode) {
        let label = cross_label(node)
            .and_then(|label| path::identifier(&label).map(|name| (name, label.clone())));
        let bins = self.new_scope(
            ScopeKind::Cross,
            label.as_ref().map(|(name, _)| name.clone()),
            Some(group),
            None,
            file,
        );
        self.declare_bins(bins, file, node);
        let symbol = match label {
            Some((name, _)) => self.declare_coverage_item(
                group,
                Some(&name),
                SymbolKind::Cross,
                node.clone(),
                file,
            ),
            None => self.declare_coverage_item(group, None, SymbolKind::Cross, node.clone(), file),
        };
        if let Some(symbol) = symbol {
            self.scopes[bins].owner = Some(symbol);
            self.symbols[symbol].members = Some(bins);
            self.coverage_owner
                .insert((file, node.text_range().start), symbol);
        }
    }

    /// Each item of the list of a cross that no coverpoint or cross of the
    /// covergroup names is a coverpoint as if `coverpoint V ;` were written,
    /// named after the item. Whether it names a variable visible in the
    /// covergroup is read in `resolve_cross`, with the lookup of any other
    /// name, so that an import and a shadowing declaration count (§19.6).
    fn declare_implicit_coverpoints(&mut self, group: ScopeId, file: FileId, node: &SyntaxNode) {
        for item in cross_items(node) {
            let Some(name) = path::identifier(&item) else {
                continue;
            };
            if self.scopes[group].coverage.contains_key(&name) {
                continue;
            }
            self.declare_coverage_item(group, Some(&name), SymbolKind::Coverpoint, item, file);
        }
    }

    /// Declares a coverage item of a covergroup, a coverpoint or a cross,
    /// in the name space of the coverage items; with no name it is declared
    /// nowhere. A name declared twice there is reported at the second
    /// declaration.
    fn declare_coverage_item(
        &mut self,
        group: ScopeId,
        name: Option<&str>,
        kind: SymbolKind,
        node: SyntaxNode,
        file: FileId,
    ) -> Option<SymbolId> {
        let name = name.map(identifier_key);
        if let Some(name) = name {
            if let Some(&first) = self.scopes[group].coverage.get(name) {
                let first = &self.symbols[first];
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "`{name}` is already {} of this covergroup; the first declaration is at {}",
                        first.kind.as_str(),
                        self.position(first.file, first.node.text_range())
                    ),
                );
                return None;
            }
        }
        let id = self.symbols.len();
        self.symbols.push(Symbol {
            name: name.unwrap_or_default().to_owned(),
            kind,
            net_type: None,
            scope: group,
            file,
            node,
            forward: None,
            members: None,
            array: false,
        });
        if let Some(name) = name {
            self.scopes[group].coverage.insert(name.to_owned(), id);
        }
        Some(id)
    }

    /// A variable, or an interface instance: `bus b ;` declares an instance
    /// when `bus` names an interface, and its members are a class's when
    /// `bus` names a class. The third pass decides.
    fn declare_var(&mut self, scope: ScopeId, file: FileId, var: &VarDecl) {
        let qualifiers = (self.scopes[scope].kind == ScopeKind::Class)
            .then(|| MemberQualifiers::read(var.syntax()));
        if qualifiers.is_some_and(|q| q.is_static) {
            let range = var.syntax().text_range();
            self.static_property_ranges
                .insert((file, range.start), range.end);
        }
        let automatic = var.lifetime().map(|lifetime| lifetime == "automatic");
        // A net declaration writes none of these (A.2.1.3), and stands
        // where a net may: not in a procedure, a class or a checker.
        let net = matches!(
            self.scopes[scope].kind,
            ScopeKind::Unit
                | ScopeKind::Module
                | ScopeKind::Interface
                | ScopeKind::Program
                | ScopeKind::Package
                | ScopeKind::GenerateBlock
                | ScopeKind::GenerateLoop
        ) && !var.syntax().children_with_tokens().any(|child| {
            matches!(
                child.kind(),
                KW_var | KW_const | KW_static | KW_automatic | KW_rand | KW_randc
            )
        });
        let named = var.data_type().and_then(|ty| ty.type_name()).is_some();
        let mut symbols = Vec::new();
        for item in var.names() {
            let name = item.name().unwrap_or_default();
            // `input a; nt a;`: the type, once bound, says whether this
            // declares the net of the port.
            let port = self.scopes[scope]
                .symbols
                .get(identifier_key(name))
                .copied()
                .filter(|&symbol| {
                    net && named
                        && matches!(
                            self.symbols[symbol].kind,
                            SymbolKind::Port {
                                direction: Direction::Input | Direction::Inout | Direction::Output
                            }
                        )
                        && self.split_ports.remove(&symbol)
                });
            let declared = if let Some(port) = port {
                self.typed_net_ports.insert(port, item.syntax().clone());
                Some(port)
            } else {
                self.declare(scope, name, SymbolKind::Var, item.syntax().clone(), file)
            };
            let Some(symbol) = declared else {
                continue;
            };
            if let Some(q) = qualifiers {
                self.member_qualifiers.insert(symbol, q);
            }
            self.symbols[symbol].array |= item.dimensions().next().is_some();
            if let Some(automatic) = automatic {
                self.variable_lifetimes.insert(symbol, automatic);
            }
            if net && named && self.symbols[symbol].kind == SymbolKind::Var {
                self.net_candidates.insert(symbol, item.syntax().clone());
            }
            if writes_event(var.syntax()) {
                self.event_typed.insert(symbol);
            }
            symbols.push(symbol);
        }
        let delayed = var.syntax().child_node(DELAY).is_some();
        let first = symbols.first().copied();
        self.bind_declared_type(scope, file, var.data_type(), symbols);
        if let Some(pending) = self.types[scope]
            .last_mut()
            .filter(|pending| pending.symbols.first().copied() == first)
        {
            pending.net = net;
            pending.delayed = delayed;
        }
    }

    /// `nettype data_type name` (IEEE 1800 §6.6.7). Its data type is read
    /// as that of a typedef: the nets declared with the name have it.
    fn declare_nettype(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        let Some(name) = node.child_node(NAME) else {
            return;
        };
        let Some(text) = path::identifier(&name) else {
            return;
        };
        let Some(symbol) = self.declare(scope, &text, SymbolKind::Nettype, name, file) else {
            return;
        };
        let data_type = node.child_node(DATA_TYPE).and_then(DataType::cast);
        if data_type.as_ref().and_then(DataType::type_name).is_some() {
            self.bind_declared_type(scope, file, data_type, vec![symbol]);
            return;
        }
        let members = data_type
            .as_ref()
            .and_then(|ty| self.inline_members(scope, file, Some(symbol), ty));
        self.symbols[symbol].members = members;
        self.named_types.insert(
            symbol,
            TypeRef {
                shape: data_type.as_ref().map_or_else(
                    || ArrayShape::of_node(scope, node),
                    |ty| ArrayShape::of_type(scope, ty),
                ),
                name: TypeName::Inline {
                    scope,
                    node: node.clone(),
                    members,
                },
                arguments: Vec::new(),
            },
        );
    }

    fn bind_declared_type(
        &mut self,
        scope: ScopeId,
        file: FileId,
        ty: Option<DataType>,
        symbols: Vec<SymbolId>,
    ) {
        let (Some(ty), Some(&first)) = (ty, symbols.first()) else {
            return;
        };
        if let Some(named) = ty.type_name() {
            self.types[scope].push(PendingType {
                node: named.syntax().clone(),
                symbols,
                interface_candidate: false,
                data_type: Some(ty),
                net: false,
                delayed: false,
            });
        } else if let Some(members) = self.inline_members(scope, file, Some(first), &ty) {
            for symbol in symbols {
                self.symbols[symbol].members = Some(members);
                if ty.packed_dimensions().next().is_some() {
                    self.named_types.insert(
                        symbol,
                        TypeRef {
                            shape: ArrayShape::of_type(scope, &ty),
                            name: TypeName::Inline {
                                scope,
                                node: ty.syntax().clone(),
                                members: Some(members),
                            },
                            arguments: Vec::new(),
                        },
                    );
                }
            }
        }
    }

    /// Completes the forward typedef `symbol` with the definition of its
    /// type at `node`, a typedef or a class (IEEE 1800 §6.18, §8.27): the
    /// symbol is that definition from here on, with its file, and stays
    /// declared from its first forward declaration. `false`, with nothing
    /// done, when no forward typedef declares `symbol` or a definition has
    /// completed it already.
    fn completes_forward_typedef(
        &mut self,
        symbol: SymbolId,
        file: FileId,
        node: &SyntaxNode,
    ) -> bool {
        let Some(declarations) = self.forward_typedefs.get_mut(&symbol) else {
            return false;
        };
        if declarations.iter().any(|declaration| !declaration.forward) {
            return false;
        }
        declarations.push(TypeDeclaration {
            file,
            node: node.clone(),
            forward: false,
            basic: None,
        });
        let declared = &mut self.symbols[symbol];
        let first = (
            std::mem::replace(&mut declared.file, file),
            std::mem::replace(&mut declared.node, node.clone()),
        );
        declared.forward = None;
        self.declared_forward(symbol, first.0, &first.1);
        true
    }

    /// Notes the forward typedef at `node` of the type `symbol`: the name
    /// is declared from the first of its forward declarations written
    /// before the definition of the type (IEEE 1800 §6.18, §8.27).
    fn declared_forward(&mut self, symbol: SymbolId, file: FileId, node: &SyntaxNode) {
        let at = |file: FileId, node: &SyntaxNode| resolve::Use {
            file,
            start: node.text_range().start,
        };
        let declared = &mut self.symbols[symbol];
        let (from_file, from_node) = declared.declared_from();
        if at(file, node) < at(from_file, from_node) {
            declared.forward = Some((file, node.clone()));
        }
    }

    /// What the definition of the type `symbol` defines, for the basic data
    /// type a forward declaration of it names (IEEE 1800 §6.18): the class
    /// or the interface class a class is, the struct, the union or the enum
    /// a typedef writes, and what the type a typedef names defines, through
    /// each typedef in turn. A definition with a dimension defines an array
    /// of its element, and one of a built-in type none of the basic data
    /// types. `None` when the type is not known here: a type parameter, the
    /// type of an expression, a name that did not resolve, an alias cycle
    /// or a forward declaration nothing completes. A typedef is followed
    /// through the type the third pass has read for it, so one that pass
    /// has not reached is not known here either.
    pub(super) fn defined_as(&self, mut symbol: SymbolId) -> Option<Declared> {
        let mut visited = BTreeSet::new();
        while visited.insert(symbol) {
            let declaration = &self.symbols[symbol];
            match declaration.kind {
                SymbolKind::Element(element) => {
                    let element = &self.elements[element];
                    return Some(match element.kind {
                        ElementKind::Class if element.interface_class => {
                            Declared::Basic("interface class")
                        }
                        ElementKind::Class => Declared::Basic("class"),
                        // A virtual interface.
                        _ => Declared::Other,
                    });
                }
                SymbolKind::Covergroup => return Some(Declared::Other),
                SymbolKind::Typedef { .. } => {}
                _ => return None,
            }
            let typedef = ast::TypedefDecl::cast(declaration.node.clone())?;
            if typedef.is_forward() {
                return None;
            }
            if declaration
                .node
                .child_nodes(UNPACKED_DIMENSION)
                .next()
                .is_some()
            {
                return Some(Declared::Array);
            }
            // A built-in type is written in the declaration itself.
            let Some(ty) = typedef.data_type() else {
                return Some(Declared::Other);
            };
            let dimensioned = ty.packed_dimensions().next().is_some();
            let basic = if ty.struct_decl().is_some() {
                Some("struct")
            } else if ty.union_decl().is_some() {
                Some("union")
            } else if ty.enum_decl().is_some() {
                Some("enum")
            } else {
                None
            };
            if let Some(basic) = basic {
                return Some(if dimensioned {
                    Declared::Array
                } else {
                    Declared::Basic(basic)
                });
            }
            if ty.type_expression().is_some() {
                return None;
            }
            if ty.type_name().is_none() {
                return Some(Declared::Other);
            }
            if dimensioned {
                return Some(Declared::Array);
            }
            symbol = self.named_types.get(&symbol)?.symbol()?;
        }
        None
    }

    /// Reports the declaration `later` of the type `name`, which says
    /// another basic data type than the declaration `earlier` of it written
    /// before (IEEE 1800 §6.18): "It shall be an error if a basic data type
    /// was specified by the forward type declaration and the actual type
    /// definition does not conform to the specified basic data type." The
    /// report is at the later of the two and names the earlier where it is
    /// written, with its file when that is another.
    fn nonconforming(
        &mut self,
        name: &str,
        later: (&TypeDeclaration, Declared),
        earlier: (&TypeDeclaration, Declared),
    ) {
        let article = |basic: &str| {
            if basic.starts_with(['a', 'e', 'i', 'o']) {
                "an"
            } else {
                "a"
            }
        };
        // What a declaration says, beside what the `other` one does.
        let said = |(declaration, declared): (&TypeDeclaration, Declared), other: Declared| match (
            declared, other,
        ) {
            (Declared::Basic(basic), _) if declaration.forward => {
                format!("declared forward as {} {basic}", article(basic))
            }
            (Declared::Basic(basic), _) => format!("defined as {} {basic}", article(basic)),
            (Declared::Array, _) => "defined as an array".to_owned(),
            (Declared::Other, Declared::Basic(basic)) => {
                format!("defined as a type that is not {} {basic}", article(basic))
            }
            (Declared::Other, _) => "defined as another type".to_owned(),
        };
        let position = self.position(earlier.0.file, named_range(&earlier.0.node));
        let position = if earlier.0.file == later.0.file {
            position
        } else {
            format!("{}:{position}", self.files[earlier.0.file].name)
        };
        self.error(
            later.0.file,
            named_range(&later.0.node),
            format!(
                "`{name}` is {}, but it is {} at {position}; the actual type definition of a forward typedef shall conform to the basic data type its forward declaration names (§6.18)",
                said(later, earlier.1),
                said(earlier, later.1),
            ),
        );
    }

    /// The rules of a forward typedef that are read once every type of the
    /// design is resolved (IEEE 1800 §6.18). One that nothing completes in
    /// its scope is reported at its first declaration: "The actual data
    /// type definition of a forward typedef declaration shall be resolved
    /// within the same local scope or generate block. It shall be an error
    /// if the type_identifier does not resolve to a data type." And each
    /// declaration of the type, read in the order written, conforms to the
    /// basic data type the declarations before it name: the definition once
    /// it is written, which is what the type is, and the first forward
    /// declaration that names one until then. A forward declaration by name
    /// alone conforms to any.
    pub(super) fn check_forward_typedefs(&mut self) {
        let forward_typedefs: Vec<(SymbolId, Vec<TypeDeclaration>)> = self
            .forward_typedefs
            .iter()
            .map(|(&symbol, declarations)| (symbol, declarations.clone()))
            .collect();
        for (symbol, mut declarations) in forward_typedefs {
            let name = self.symbols[symbol].name.clone();
            // The classes of the compilation unit are read before its
            // typedefs.
            declarations.sort_by_key(|declaration| resolve::Use {
                file: declaration.file,
                start: declaration.node.text_range().start,
            });
            let complete = declarations.iter().any(|declaration| !declaration.forward);
            if !complete {
                let first = &declarations[0];
                self.error(
                    first.file,
                    named_range(&first.node),
                    format!(
                        "`{name}` is declared forward as a typedef, and no definition of the type is declared in the scope; the actual data type definition of a forward typedef shall be resolved within the same local scope (§6.18)"
                    ),
                );
            }
            let defined = complete.then(|| self.defined_as(symbol)).flatten();
            let mut held: Option<(usize, Declared)> = None;
            for (index, declaration) in declarations.iter().enumerate() {
                let said = if declaration.forward {
                    declaration.basic.map(Declared::Basic)
                } else {
                    defined
                };
                let Some(said) = said else {
                    continue;
                };
                if let Some((earlier, before)) = held {
                    if before != said {
                        self.nonconforming(
                            &name,
                            (declaration, said),
                            (&declarations[earlier], before),
                        );
                    }
                }
                if held.is_none() || !declaration.forward {
                    held = Some((index, said));
                }
            }
        }
    }

    fn declare_typedef(&mut self, scope: ScopeId, file: FileId, typedef: &ast::TypedefDecl) {
        let range = typedef.syntax().text_range();
        self.typedef_ranges.insert((file, range.start, range.end));
        let Some(name) = typedef.name() else {
            return;
        };
        let forward = typedef.is_forward();
        let node = typedef.syntax().clone();
        let declaration = TypeDeclaration {
            file,
            node: node.clone(),
            forward,
            basic: typedef.basic_data_type().filter(|_| forward),
        };
        // A forward typedef of a name its scope declares as a type already
        // is another forward declaration of that type, before or after the
        // definition, and a definition of a name a forward typedef declared
        // completes it: the name stays one symbol, declared from its first
        // forward declaration on (IEEE 1800 §6.18, §8.27).
        let mut completed = None;
        if let Some(&existing) = self.scopes[scope].symbols.get(identifier_key(name)) {
            let is_type = match self.symbols[existing].kind {
                SymbolKind::Typedef { .. } => true,
                SymbolKind::Element(element) => self.elements[element].kind == ElementKind::Class,
                _ => false,
            };
            if forward && is_type {
                // Without a forward declaration so far, the symbol is the
                // definition of the type.
                let defined = TypeDeclaration {
                    file: self.symbols[existing].file,
                    node: self.symbols[existing].node.clone(),
                    forward: false,
                    basic: None,
                };
                self.forward_typedefs
                    .entry(existing)
                    .or_insert_with(|| vec![defined])
                    .push(declaration);
                self.declared_forward(existing, file, &node);
                return;
            }
            if !forward && self.completes_forward_typedef(existing, file, &node) {
                self.declare_index_keys(scope, file, existing);
                completed = Some(existing);
            }
        }
        let symbol = match completed {
            Some(symbol) => Some(symbol),
            None => self.declare(
                scope,
                name,
                SymbolKind::Typedef { members: None },
                node,
                file,
            ),
        };
        let Some(symbol) = symbol else {
            return;
        };
        if writes_event(typedef.syntax()) {
            self.event_typed.insert(symbol);
        }
        if forward {
            self.forward_typedefs.insert(symbol, vec![declaration]);
        }
        let data_type = typedef.data_type();
        if let Some(named) = data_type.as_ref().and_then(DataType::type_name) {
            self.types[scope].push(PendingType {
                node: named.syntax().clone(),
                symbols: vec![symbol],
                interface_candidate: false,
                data_type,
                net: false,
                delayed: false,
            });
        } else if !typedef.is_forward() {
            let members = data_type
                .as_ref()
                .and_then(|data_type| self.inline_members(scope, file, Some(symbol), data_type));
            self.named_types.insert(
                symbol,
                TypeRef {
                    shape: data_type.as_ref().map_or_else(
                        || ArrayShape::of_node(scope, typedef.syntax()),
                        |ty| ArrayShape::of_type(scope, ty),
                    ),
                    name: TypeName::Inline {
                        scope,
                        node: typedef.syntax().clone(),
                        members,
                    },
                    arguments: Vec::new(),
                },
            );
            if let Some(members) = members {
                self.symbols[symbol].members = Some(members);
                self.symbols[symbol].kind = SymbolKind::Typedef {
                    members: Some(members),
                };
            }
        }
    }

    fn declare_import(&mut self, scope: ScopeId, file: FileId, import: &ast::ImportDecl) {
        for item in import.items() {
            let Some(package) = item.package().map(str::to_owned) else {
                continue;
            };
            let package = self.package_named(&package);
            if item.is_wildcard() {
                let node = item.syntax().clone();
                self.scopes[scope].wildcard_imports.push(WildcardImport {
                    package,
                    node,
                    file,
                });
            } else if let Some(name) = item.item() {
                if let Some(symbol) = self.declare(
                    scope,
                    name,
                    SymbolKind::Imported { package },
                    item.syntax().clone(),
                    file,
                ) {
                    self.explicit_imports[scope].push((symbol, item.syntax().clone(), file));
                }
            }
        }
    }

    /// Resolve the port list after the interface's declarations are collected:
    /// a modport may precede the items it exposes.
    fn define_modport(&mut self, element: ElementId, owner: SymbolId, item: &ModportItem) {
        #[derive(Clone, Copy)]
        enum Entry {
            Signal(Direction),
            Import,
            Export,
            Clocking,
        }

        let name = self.symbols[owner].name.clone();
        let file = self.symbols[owner].file;
        let scope = self.symbols[owner].scope;
        let mut declaration = Modport {
            node: item.syntax().clone(),
            ports: BTreeMap::new(),
            aliases: None,
            subprograms: BTreeSet::new(),
            clocking: BTreeSet::new(),
        };
        let mut seen = BTreeSet::new();
        let mut group = None;
        for port in item.ports() {
            if let Some(direction) = port.direction().and_then(Direction::parse) {
                group = Some(Entry::Signal(direction));
            } else if port.is_import() {
                group = Some(Entry::Import);
            } else if port.is_export() {
                group = Some(Entry::Export);
            } else if port.is_clocking() {
                group = Some(Entry::Clocking);
            }
            let Some(group) = group else { continue };
            // A signal group has a declarator per name. Subprogram and clocking
            // entries have a direct NAME, including continuations after a comma.
            for entry in port.children_of(DECL_ITEM).chain(port.child(NAME)) {
                let node = entry.child_node(NAME).unwrap_or_else(|| entry.clone());
                let Some(member) = path::identifier(&node) else {
                    continue;
                };
                if !seen.insert(member.clone()) {
                    self.error(
                        file,
                        node.text_range(),
                        format!("duplicate member `{member}` in modport `{name}`"),
                    );
                    continue;
                }
                let target = self.scopes[scope].symbols.get(&member).copied();
                let kind = target.map(|id| &self.symbols[id].kind);
                let (expected, valid) = match group {
                    Entry::Signal(direction) => {
                        declaration.ports.insert(member.clone(), direction);
                        if entry.first_token().is_some_and(|token| token.kind() == DOT) {
                            let aliases = *declaration.aliases.get_or_insert_with(|| {
                                let id = self.new_scope(
                                    ScopeKind::Modport,
                                    Some(name.clone()),
                                    Some(scope),
                                    None,
                                    file,
                                );
                                self.scopes[id].owner = Some(owner);
                                id
                            });
                            self.declare(aliases, &member, SymbolKind::ModportAlias, entry, file);
                            continue;
                        }
                        (
                            "signal",
                            kind.is_some_and(|kind| {
                                kind.is_value()
                                    || matches!(kind, SymbolKind::EnumLiteral | SymbolKind::Event)
                            }),
                        )
                    }
                    Entry::Clocking => {
                        declaration.clocking.insert(member.clone());
                        ("clocking block", matches!(kind, Some(SymbolKind::Clocking)))
                    }
                    Entry::Import | Entry::Export => {
                        declaration.subprograms.insert(member.clone());
                        // Exported implementations are supplied by connected modules (§25.7).
                        if matches!(group, Entry::Export) {
                            continue;
                        }
                        (
                            "task or function",
                            matches!(kind, Some(SymbolKind::Task | SymbolKind::Function)),
                        )
                    }
                };
                if !valid {
                    let message = if matches!(group, Entry::Import)
                        && port
                            .syntax()
                            .children_with_tokens()
                            .any(|token| matches!(token.kind(), KW_task | KW_function))
                        && target.is_none()
                    {
                        format!("imported subprogram `{member}` in modport `{name}` has no interface declaration; resolving an external implementation requires connection elaboration")
                    } else {
                        format!("modport `{name}` refers to `{member}`, which is not a {expected} declared in the interface")
                    };
                    self.error(file, node.text_range(), message);
                }
                self.references.push(Reference {
                    node,
                    scope,
                    file,
                    target: target.filter(|_| valid).map(super::Target::Symbol),
                    instance: None,
                    sites: Vec::new(),
                });
            }
        }
        self.elements[element].modports.insert(name, declaration);
    }

    fn declare_subprogram(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        kind: ScopeKind,
        symbol_kind: SymbolKind,
    ) -> Option<SymbolId> {
        let name_node = node.child_node(NAME)?;
        // A method declared outside its class, `function C::m`, is not
        // declared here: its scope is the class, which declares the
        // prototype it gives its body to (IEEE 1800 §8.24).
        if name_node.child_node(PATH_EXPR).is_some() {
            self.out_of_block.entry(scope).or_default().push((
                file,
                node.clone(),
                OutsideClass::Method(kind),
            ));
            return None;
        }
        let name = path::identifier(&name_node)?;
        let symbol = self.declare(scope, &name, symbol_kind, node.clone(), file)?;
        let inner = self.new_scope(kind, Some(name), Some(scope), Some(node.clone()), file);
        self.scopes[inner].owner = Some(symbol);
        if matches!(kind, ScopeKind::Function | ScopeKind::Task) {
            self.symbols[symbol].members = Some(inner);
        }
        // A named return type is a use of that type even if no variable of
        // that type is declared in the subprogram.
        if kind == ScopeKind::Function {
            if let Some(ty) = node.child_node(DATA_TYPE).and_then(DataType::cast) {
                if ty.type_name().is_some() {
                    self.bind_declared_type(inner, file, Some(ty), vec![symbol]);
                } else if let Some(members) = self.inline_members(scope, file, Some(symbol), &ty) {
                    // An inline return type is declared in the enclosing
                    // scope, including its enum literals (§6.19).
                    // An aggregate written in place as the return type gives
                    // the result of a call its members (§7.2, §6.19), read
                    // through the type of the result alone: the subprogram's
                    // own scope stays what its name denotes.
                    let node = ty.syntax().clone();
                    self.named_types.insert(
                        symbol,
                        TypeRef {
                            shape: ArrayShape::of_type(scope, &ty),
                            name: TypeName::Inline {
                                scope,
                                node,
                                members: Some(members),
                            },
                            arguments: Vec::new(),
                        },
                    );
                }
            }
        }
        for list in node
            .children()
            .filter(|child| matches!(child.kind(), ARG_LIST | BLOCK_ITEM))
        {
            let mut ty = None;
            let mut symbols = Vec::new();
            let mut event = false;
            for port in list.child_nodes(TF_PORT).map(TfPort::from_syntax) {
                if !port.inherits_type() {
                    event = writes_event(port.syntax());
                    self.bind_declared_type(inner, file, ty.take(), std::mem::take(&mut symbols));
                    ty = port.child(DATA_TYPE).and_then(DataType::cast);
                }
                if let Some(name) = port.name() {
                    let declared =
                        self.declare(inner, name, SymbolKind::Var, port.syntax().clone(), file);
                    self.event_typed.extend(declared.filter(|_| event));
                    symbols.extend(declared);
                }
            }
            self.bind_declared_type(inner, file, ty, symbols);
        }
        for item in node.child_nodes(BLOCK_ITEM) {
            self.declare_item(inner, file, Item::from_node(item));
        }
        self.walk_statements(inner, file, node, Some(node.kind()));
        Some(symbol)
    }

    /// Declares a constraint or its prototype. One written outside its
    /// class, `constraint C::k { ... }`, is not declared here: it gives its
    /// block to the prototype the class declares (IEEE 1800 §18.5.1).
    fn declare_constraint(
        &mut self,
        scope: ScopeId,
        file: FileId,
        constraint: &ast::ConstraintDecl,
    ) {
        let node = constraint.syntax().clone();
        if completes_constraint(&node) {
            self.out_of_block.entry(scope).or_default().push((
                file,
                node,
                OutsideClass::Constraint,
            ));
            return;
        }
        let name = constraint.name().unwrap_or_default();
        self.declare(scope, name, SymbolKind::Constraint, node, file);
    }

    fn build_class(&mut self, scope: ScopeId, class: &ClassDecl) {
        let file = self.scopes[scope].file;
        // Whether the class is an interface class is read once, from the
        // flag its element stores: finding the keyword walks the children of
        // the class, its items included, so asking per item is quadratic in
        // the items of every class.
        let interface = self.scopes[scope]
            .element
            .is_some_and(|element| self.elements[element].interface_class);
        // An interface class shall not be nested within another class
        // (§8.26).
        if interface {
            let outer = self.scopes[scope]
                .parent
                .filter(|&outer| self.scopes[outer].kind == ScopeKind::Class);
            if let Some(outer) = outer {
                self.error(
                    file,
                    named_range(class.syntax()),
                    format!(
                        "interface class `{}` is nested in class `{}`; an interface class shall not be nested within another class (§8.26)",
                        class.name().unwrap_or_default(),
                        self.scopes[outer].name.clone().unwrap_or_default()
                    ),
                );
            }
        }

        if let Some(params) = class.parameters() {
            self.declare_params(scope, file, &params, false);
        }
        let name = class.name().unwrap_or_default();
        for item in class.items() {
            if interface {
                self.check_interface_class_item(file, name, &item);
            }
            match item.kind() {
                ast::ClassItemKind::Method(method) => {
                    if let Some(body) = method.body() {
                        let (kind, symbol_kind) = match &body {
                            ast::MethodBody::Function(_) => {
                                (ScopeKind::Function, SymbolKind::Function)
                            }
                            ast::MethodBody::Task(_) => (ScopeKind::Task, SymbolKind::Task),
                        };
                        if let Some(symbol) =
                            self.declare_subprogram(scope, file, body.syntax(), kind, symbol_kind)
                        {
                            self.member_qualifiers
                                .insert(symbol, MemberQualifiers::read(method.syntax()));
                            if method.is_extern() {
                                self.extern_methods.insert(symbol);
                            }
                        }
                    }
                }
                ast::ClassItemKind::Property(property) => self.declare_var(scope, file, &property),
                ast::ClassItemKind::Constraint(constraint) => {
                    self.declare_constraint(scope, file, &constraint);
                }
                ast::ClassItemKind::Param(param) => self.declare_params(scope, file, &param, false),
                ast::ClassItemKind::Typedef(typedef) => self.declare_typedef(scope, file, &typedef),
                ast::ClassItemKind::Import(import) => self.declare_import(scope, file, &import),
                ast::ClassItemKind::Class(nested) => {
                    // A nested class is a member of the outer class,
                    // declared in its scope and named through it outside
                    // it, `C::D` (IEEE 1800 §8.23).
                    let name = nested.name().unwrap_or_default();
                    let node = nested.syntax().clone();
                    let element = self.new_element(ElementKind::Class, name, scope, node, file);
                    self.build_class(self.elements[element].scope, &nested);
                }
                ast::ClassItemKind::Covergroup(covergroup) => {
                    self.build_covergroup(scope, file, &covergroup);
                }
                // An event is a data type (§6.17), so a declaration of one
                // is a property of the class, which the class item reader
                // gives no kind of its own.
                ast::ClassItemKind::Error(node) if node.kind() == EVENT_DECL => {
                    self.declare_event_property(scope, file, &node);
                }
                ast::ClassItemKind::Error(_) => {}
            }
        }
    }

    /// `event a, b[2];` as an item of a class: properties of the class like
    /// any other, under the rules of one that is not static (§8.10).
    fn declare_event_property(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        for item in node.child_nodes(DECL_ITEM) {
            let item = ast::DeclItem::from_syntax(item);
            let name = item.name().unwrap_or_default();
            let declared = self.declare(scope, name, SymbolKind::Var, item.syntax().clone(), file);
            if let Some(symbol) = declared {
                self.member_qualifiers
                    .insert(symbol, MemberQualifiers::read(node));
                self.event_typed.insert(symbol);
                self.symbols[symbol].array |= item.dimensions().next().is_some();
            }
        }
    }

    /// What an interface class may contain (IEEE 1800 §8.26, Syntax 8-3):
    /// type declarations, pure virtual methods, parameter declarations and
    /// the empty item. A method is `pure virtual method_prototype ;`: both
    /// keywords in that order, no other qualifier, and the prototype of a
    /// function or a task, which a constructor is not. A property, an event
    /// included, a method written another way, a constraint block, a
    /// covergroup, a nested class, an import declaration and any other item
    /// the parser read are each reported at the item.
    fn check_interface_class_item(&mut self, file: FileId, class: &str, item: &ast::ClassItem) {
        const ONLY: &str =
            "an interface class shall only contain pure virtual methods, type declarations and parameter declarations (§8.26)";
        const METHOD: &str =
            "a method of an interface class is `pure virtual method_prototype ;` (§8.26, Syntax 8-3)";
        let (range, message) = match item.kind() {
            ast::ClassItemKind::Method(method) => {
                let named = method
                    .body()
                    .and_then(|body| body.syntax().child_node(NAME));
                let name = named.as_ref().and_then(path::identifier).unwrap_or_default();
                let range = named.as_ref().map_or_else(
                    || item.syntax().text_range(),
                    SyntaxNode::text_range,
                );
                // The qualifiers are the tokens written before the
                // `function` or the `task`, in the order they are written.
                let qualifiers: Vec<_> = method
                    .syntax()
                    .children_with_tokens()
                    .filter_map(|part| match part {
                        SyntaxElement::Token(token) if !token.is_trivia() => Some(token),
                        _ => None,
                    })
                    .collect();
                let constructor = named
                    .as_ref()
                    .and_then(SyntaxNode::first_token)
                    .is_some_and(|token| token.kind() == KW_new);
                let message = if !(method.is_pure() && method.is_virtual()) {
                    format!("`{name}` is a method of interface class `{class}` that is not pure virtual; {ONLY}")
                } else if constructor {
                    format!("`new` is a constructor of interface class `{class}`; a constructor is not the prototype of a function or a task, and {METHOD}")
                } else if !qualifiers
                    .iter()
                    .map(|qualifier| qualifier.kind())
                    .eq([KW_pure, KW_virtual])
                {
                    let written = qualifiers
                        .iter()
                        .map(|qualifier| qualifier.text())
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("`{name}` is a method of interface class `{class}` written `{written}`; {METHOD}")
                } else {
                    return;
                };
                (range, message)
            }
            ast::ClassItemKind::Property(property) => (
                named_range(property.syntax()),
                format!("a property of interface class `{class}`; {ONLY}"),
            ),
            ast::ClassItemKind::Constraint(constraint) => (
                named_range(constraint.syntax()),
                format!(
                    "`{}` is a constraint block of interface class `{class}`; a constraint block shall not be declared in an interface class (§8.26)",
                    constraint.name().unwrap_or_default()
                ),
            ),
            ast::ClassItemKind::Class(nested) => (
                named_range(nested.syntax()),
                format!(
                    "`{}` is a class nested in interface class `{class}`; a nested class shall not be declared in an interface class (§8.26)",
                    nested.name().unwrap_or_default()
                ),
            ),
            ast::ClassItemKind::Covergroup(covergroup) => (
                named_range(covergroup.syntax()),
                format!(
                    "`{}` is a covergroup of interface class `{class}`; a covergroup shall not be declared in an interface class (§8.26)",
                    covergroup.name().unwrap_or_default()
                ),
            ),
            // Package import items name a package. DPI imports name none.
            ast::ClassItemKind::Import(import)
                if import.items().any(|imported| imported.package().is_some()) =>
            {
                (
                    item.syntax().text_range(),
                    format!("an import declaration in interface class `{class}`; {ONLY}"),
                )
            }
            // An event is a data type (§6.17), so a declaration of one is a
            // property, which the class item reader gives no kind of its
            // own.
            ast::ClassItemKind::Error(node) if node.kind() == EVENT_DECL => (
                named_range(&node),
                format!("a property of interface class `{class}`; {ONLY}"),
            ),
            // Anything else the parser read as an item: a net, a process, a
            // continuous assignment, an export declaration. The empty item
            // has no node and is legal, and an item the parser could not
            // read is its to report.
            ast::ClassItemKind::Error(node) if node != *item.syntax() && node.kind() != ERROR => (
                item.syntax().text_range(),
                format!("an item of interface class `{class}` that an interface class may not contain; {ONLY}"),
            ),
            _ => return,
        };
        self.error(file, range, message);
    }

    /// The number of the next generate construct directly in `scope`: each
    /// takes the next number, a block it names as one it leaves unnamed
    /// (§27.6), and the alternatives of one conditional and the blocks a
    /// loop repeats share the number of their construct.
    fn next_generate_number(&mut self, scope: ScopeId) -> u32 {
        let number = self.generate_constructs.entry(scope).or_default();
        *number += 1;
        *number
    }

    fn declare_generate(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        let number = self.next_generate_number(scope);
        match node.kind() {
            GENERATE_FOR => {
                let generate = GenerateFor::from_syntax(node.clone());
                let Some(body) = generate.body() else {
                    return;
                };
                let block = GenerateBlock::cast(body.clone());
                let name = block
                    .as_ref()
                    .and_then(|block| block.name())
                    .map(str::to_owned);
                let scope_node = if block.is_some() { &body } else { node };
                let inner = self.new_scope(
                    ScopeKind::GenerateLoop,
                    name.clone(),
                    Some(scope),
                    Some(scope_node.clone()),
                    file,
                );
                self.generate_sources.insert(inner, node.text_range());
                self.guarded_scopes.insert(inner);
                if let Some(name) = &name {
                    if let Some(symbol) =
                        self.declare(scope, name, SymbolKind::Scope, body.clone(), file)
                    {
                        self.symbols[symbol].members = Some(inner);
                    }
                } else {
                    self.implicit_generate_numbers.insert(inner, number);
                }
                if let Some(spec) = generate.spec() {
                    let genvar = spec
                        .descendants()
                        .find(|node| node.kind() == LVALUE)
                        .and_then(|lvalue| lvalue.child_node(PATH_EXPR))
                        .and_then(|path| path.child_node(PATH_NAME));
                    if let Some((node, text)) =
                        genvar.and_then(|node| path::identifier(&node).map(|text| (node, text)))
                    {
                        // Each block of the loop declares an implicit
                        // localparam of the genvar's name (§27.4), for a
                        // genvar declared in the loop header as for one
                        // declared before the loop.
                        let at = node.text_range();
                        self.declare(inner, &text, SymbolKind::Genvar, node, file);
                        self.loop_indices.insert(inner, text.clone());
                        // Inside a block of the loop that name is the
                        // localparam, so a loop nested in the block cannot
                        // use the same genvar (§27.4). A loop whose header
                        // declares a genvar of its own can.
                        let declares = spec.child_node(BLOCKING_ASSIGN).is_some_and(|init| {
                            init.descendant_tokens()
                                .any(|token| token.kind() == KW_genvar)
                        });
                        if !declares && self.enclosing_loop(scope, &text) {
                            self.error(
                                file,
                                at,
                                format!(
                                    "`{text}` is the index of an enclosing loop generate \
                                     construct: two nested loop generate constructs cannot use \
                                     the same genvar"
                                ),
                            );
                        }
                    }
                }
                if let Some(block) = block {
                    for item in block.items() {
                        self.declare_generate_item(inner, file, &item);
                    }
                } else if let Some(item) = GenerateItem::cast(body) {
                    self.declare_generate_item(inner, file, &item);
                }
            }
            GENERATE_IF | GENERATE_CASE => {
                self.conditional_generate(scope, file, node, &mut BTreeMap::new(), number);
            }
            _ => {}
        }
    }

    /// Whether a loop generate construct whose index is `name` encloses
    /// `scope`: the generate blocks and the conditionals between the two
    /// loops do not end the nesting, and a design element does (§27.4).
    fn enclosing_loop(&self, scope: ScopeId, name: &str) -> bool {
        let mut current = Some(scope);
        while let Some(id) = current {
            match self.scopes[id].kind {
                ScopeKind::GenerateLoop | ScopeKind::GenerateBlock => {
                    if self
                        .loop_indices
                        .get(&id)
                        .is_some_and(|declared| declared == name)
                    {
                        return true;
                    }
                    current = self.scopes[id].parent;
                }
                _ => return false,
            }
        }
        false
    }

    // Directly nested conditionals (including else-if) form one set of
    // alternatives. Crossing a begin/end boundary starts a fresh set (§27.5).
    // A conditional nested directly in a branch of another is part of it and
    // keeps its number (§27.6).
    fn conditional_generate(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        labels: &mut BTreeMap<String, SymbolId>,
        number: u32,
    ) {
        let items: Vec<_> = if node.kind() == GENERATE_IF {
            let generate = GenerateIf::from_syntax(node.clone());
            [generate.then_item(), generate.else_item()]
                .into_iter()
                .flatten()
                .collect()
        } else {
            GenerateCase::from_syntax(node.clone())
                .arms()
                .flat_map(|arm| {
                    arm.child_nodes(GENERATE_ITEM)
                        .filter_map(GenerateItem::cast)
                })
                .collect()
        };
        for item in items {
            let inner = match item.kind() {
                GenerateKind::Block(block) => {
                    self.generate_block(scope, file, &block, labels, number)
                }
                GenerateKind::If(branch) => {
                    self.conditional_generate(scope, file, branch.syntax(), labels, number);
                    continue;
                }
                GenerateKind::Case(branch) => {
                    self.conditional_generate(scope, file, branch.syntax(), labels, number);
                    continue;
                }
                kind => {
                    let source = match kind {
                        GenerateKind::For(inner) => inner.syntax().text_range(),
                        GenerateKind::Item(item) => item.syntax().text_range(),
                        _ => item.syntax().text_range(),
                    };
                    let inner = self.new_scope(
                        ScopeKind::GenerateBlock,
                        None,
                        Some(scope),
                        Some(item.syntax().clone()),
                        file,
                    );
                    self.generate_sources.insert(inner, source);
                    self.implicit_generate_numbers.insert(inner, number);
                    self.declare_generate_item(inner, file, &item);
                    inner
                }
            };
            self.guarded_scopes.insert(inner);
        }
    }

    fn generate_block(
        &mut self,
        scope: ScopeId,
        file: FileId,
        block: &GenerateBlock,
        labels: &mut BTreeMap<String, SymbolId>,
        number: u32,
    ) -> ScopeId {
        let node = block.syntax();
        let name = block.name().map(str::to_owned);
        let inner = self.new_scope(
            ScopeKind::GenerateBlock,
            name.clone(),
            Some(scope),
            Some(node.clone()),
            file,
        );
        self.generate_sources.insert(inner, node.text_range());
        if let Some(name) = name {
            if let Some(&symbol) = labels.get(&name) {
                let symbol = &mut self.symbols[symbol];
                if let Some(first) = symbol.members.take() {
                    symbol.kind = SymbolKind::ConditionalScope(vec![first, inner]);
                } else if let SymbolKind::ConditionalScope(alternatives) = &mut symbol.kind {
                    alternatives.push(inner);
                }
            } else if let Some(symbol) =
                self.declare(scope, &name, SymbolKind::Scope, node.clone(), file)
            {
                self.symbols[symbol].members = Some(inner);
                labels.insert(name, symbol);
            }
        } else {
            self.implicit_generate_numbers.insert(inner, number);
        }
        for item in block.items() {
            self.declare_generate_item(inner, file, &item);
        }
        inner
    }

    /// Gives each generate block that declares no name its implicit name,
    /// `genblk<n>` (§27.6; IEEE 1364-2005 §12.4): `n` is the number of its
    /// construct among those directly in the scope around it, and a zero goes
    /// before the number while the scope declares the name. The block is
    /// declared in that scope under the name, as one it names itself is; the
    /// alternatives of one conditional share a symbol (§27.5). This runs once
    /// every scope declares its names, as a declaration after the block takes
    /// the name as one before it does.
    fn name_generate_blocks(&mut self) {
        let mut shared: BTreeMap<(ScopeId, u32), SymbolId> = BTreeMap::new();
        for (scope, number) in std::mem::take(&mut self.implicit_generate_numbers) {
            let parent = self.scopes[scope]
                .parent
                .expect("a generate block is declared in a scope");
            let file = self.scopes[scope].file;
            let node = self.scopes[scope]
                .node
                .clone()
                .expect("a generate block has a construct");
            let mut digits = number.to_string();
            while self.scopes[parent]
                .symbols
                .contains_key(&format!("genblk{digits}"))
            {
                digits.insert(0, '0');
            }
            let name = format!("genblk{digits}");
            self.scopes[scope].name = Some(name.clone());
            match shared.get(&(parent, number)) {
                Some(&symbol) => {
                    let symbol = &mut self.symbols[symbol];
                    if let Some(first) = symbol.members.take() {
                        symbol.kind = SymbolKind::ConditionalScope(vec![first, scope]);
                    } else if let SymbolKind::ConditionalScope(alternatives) = &mut symbol.kind {
                        alternatives.push(scope);
                    }
                }
                None => {
                    if let Some(symbol) = self.declare(parent, &name, SymbolKind::Scope, node, file)
                    {
                        self.symbols[symbol].members = Some(scope);
                        shared.insert((parent, number), symbol);
                    }
                }
            }
        }
    }

    fn declare_generate_item(&mut self, scope: ScopeId, file: FileId, item: &GenerateItem) {
        match item.kind() {
            GenerateKind::Block(block) => {
                let number = self.next_generate_number(scope);
                self.generate_block(scope, file, &block, &mut BTreeMap::new(), number);
            }
            GenerateKind::If(_) | GenerateKind::Case(_) | GenerateKind::For(_) => {
                if let Some(node) = item.syntax().child_after_attributes() {
                    self.declare_generate(scope, file, &node);
                }
            }
            GenerateKind::Item(inner) => match inner {
                // An item the view does not type is read from its node.
                Item::Error(_) => {
                    self.declare_item(scope, file, Item::from_node(item.syntax().clone()))
                }
                item => self.declare_item(scope, file, item),
            },
            // What a generate construct of a checker repeats is a checker
            // item (§A.4.2), declared in the scope of the iteration or of
            // the branch as any other.
            GenerateKind::CheckerItem(item) => {
                self.declare_item(scope, file, Item::from_node(item.syntax().clone()))
            }
        }
    }

    /// Declares the blocks of the statements under `node`, each in a scope
    /// of its own: a named block is reached by hierarchical name, and what
    /// a block declares is not visible outside it.
    /// `procedure` is the enclosing procedure's kind, absent for an
    /// assertion item.
    ///
    /// The nodes still to read sit in a work list, one level of the tree
    /// per entry, and not in a stack frame per level: every node under a
    /// statement is read down to its operands, and a chain of operators is
    /// as deep as it is long.
    pub(super) fn walk_statements(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        procedure: Option<SyntaxKind>,
    ) {
        let mut levels = vec![self.scoped_children(scope, file, node)];
        while let Some(children) = levels.last_mut() {
            let Some(step) = children.next() else {
                levels.pop();
                continue;
            };
            let (Step::Read((scope, child))
            | Step::Constant((scope, child))
            | Step::Selector((scope, child))) = step
            else {
                continue;
            };
            // The scope the children of `child` are read in, with `child`.
            let next = match child.kind() {
                PRODUCTION_ITEM if opens_scope(&child) => {
                    let inner = self.declare_statement_block(scope, file, &child, None);
                    Some((inner, child))
                }
                FOR_STMT if !opens_scope(&child) => Some((scope, child)),
                FOR_STMT | FOREACH_STMT => {
                    let inner = self.new_scope(
                        ScopeKind::Block,
                        None,
                        Some(scope),
                        Some(child.clone()),
                        file,
                    );
                    if child.kind() == FOR_STMT {
                        if let Some(spec) = child.child_node(FOR_SPEC) {
                            for var in spec.child_nodes(VAR_DECL) {
                                self.declare_var(inner, file, &VarDecl::from_syntax(var));
                            }
                        }
                    } else if let Some(foreach) = ast::ForeachStmt::cast(child.clone()) {
                        for name in foreach.loop_variables() {
                            self.declare(inner, name, SymbolKind::Var, child.clone(), file);
                        }
                    }
                    Some((inner, child))
                }
                STMT => {
                    let statement = ast::Stmt::from_syntax(child.clone());
                    let (inner, node) = match statement.block_scope() {
                        None => (scope, child),
                        Some((block, label)) => (
                            self.declare_statement_block(scope, file, block, label),
                            block.clone(),
                        ),
                    };
                    // A checker instantiated here (§17.3) is declared in
                    // the block it is written in: that of its label (§9.3.5)
                    // or else the block around it, with a name or without.
                    if let ast::StmtKind::CheckerInstantiation(instantiation) = statement.kind() {
                        self.declare_statement_checker(inner, file, instantiation, procedure);
                    }
                    Some((inner, node))
                }
                FUNCTION_DECL | TASK_DECL | CLASS_DECL => None,
                _ => Some((scope, child)),
            };
            if let Some((scope, node)) = next {
                levels.push(self.scoped_children(scope, file, &node));
            }
        }
    }

    fn declare_statement_block(
        &mut self,
        scope: ScopeId,
        file: FileId,
        block: &SyntaxNode,
        label_node: Option<SyntaxNode>,
    ) -> ScopeId {
        let label = label_node.as_ref().and_then(path::identifier);
        let inner = self.new_scope(
            ScopeKind::Block,
            label.clone(),
            Some(scope),
            Some(block.clone()),
            file,
        );
        if let Some((label, label_node)) = label.as_ref().zip(label_node) {
            let declaration_scope = self.block_label_scope(scope);
            if let Some(symbol) = self.declare(
                declaration_scope,
                label,
                SymbolKind::Scope,
                label_node,
                file,
            ) {
                self.symbols[symbol].members = Some(inner);
            }
        }
        for item in block.child_nodes(BLOCK_ITEM) {
            self.declare_item(inner, file, Item::from_node(item));
        }
        inner
    }

    fn declare_statement_checker(
        &mut self,
        scope: ScopeId,
        file: FileId,
        instantiation: &ast::Instantiation,
        procedure: Option<SyntaxKind>,
    ) {
        let node = instantiation.syntax();
        self.procedural_instantiations
            .insert((file, node.text_range().start), procedure);
        let Some(procedure) = procedure else {
            if let Some(target) = node.child_node(PATH_EXPR) {
                let name = path::parse(&target).text();
                self.error(
                    file,
                    target.text_range(),
                    format!("checker `{name}` shall not be instantiated in an assertion action outside an initial or always procedure (§17.3)"),
                );
            }
            return;
        };
        let pending = self.targets.len();
        self.declare_item(scope, file, Item::Instantiation(instantiation.clone()));
        for target in &mut self.targets[pending..] {
            target.procedural = Some(procedure);
        }
    }

    /// An unnamed block without declarations still tracks lexical lookup
    /// within its range. The labels inside it belong to the surrounding
    /// hierarchy, as they do in elaboration.
    fn block_label_scope(&self, mut scope: ScopeId) -> ScopeId {
        while let Some(parent) = self.scopes[scope].parent {
            let block = &self.scopes[scope];
            if block.name.is_some()
                || !block.node.as_ref().is_some_and(|node| {
                    matches!(node.kind(), SEQ_BLOCK | PAR_BLOCK)
                        && node.child_node(BLOCK_ITEM).is_none()
                })
            {
                break;
            }
            scope = parent;
        }
        scope
    }

    /// Gives every scope the element it is written in, and the element the
    /// list of its scopes.
    fn index_scopes(&mut self) {
        for scope in 0..self.scopes.len() {
            self.index_scope(scope);
        }
    }

    /// [`Self::index_scopes`] for one scope, for a scope the third pass
    /// declares after the builder has indexed the others.
    pub(super) fn index_scope(&mut self, scope: ScopeId) {
        if let Some(element) = self.element_of(scope) {
            self.elements[element].scopes.push(scope);
            // The scopes of a checker exist in each instance of the
            // element it is declared in too: its names are resolved from
            // there (§17.2), an upward hierarchical name included.
            let mut checker = Some(element);
            while let Some(declared) =
                checker.filter(|&declared| self.elements[declared].kind == ElementKind::Checker)
            {
                let around = self.scopes[self.elements[declared].scope]
                    .parent
                    .and_then(|parent| self.element_of(parent));
                let Some(around) = around else {
                    break;
                };
                self.elements[around].scopes.push(scope);
                checker = Some(around);
            }
        }
    }

    /// Finds the first element on the lexical parent chain, starting at `scope`.
    pub(super) fn element_of(&self, mut scope: ScopeId) -> Option<ElementId> {
        loop {
            let current = &self.scopes[scope];
            if let Some(element) = current.element {
                return Some(element);
            }
            scope = current.parent?;
        }
    }
}

/// The name a coverpoint takes and where it is written: its label, or the
/// single variable its expression is (IEEE 1800 §19.5). A coverpoint of
/// another expression, with no label, has none.
pub(super) fn coverpoint_name(node: &SyntaxNode) -> Option<(String, SyntaxNode)> {
    if let Some(label) = coverpoint_label(node) {
        return path::identifier(&label).map(|name| (name, label.clone()));
    }
    let mut after = false;
    for child in node.children_with_tokens() {
        match child.kind() {
            KW_coverpoint => after = true,
            KW_iff => break,
            EXPR if after => {
                let SyntaxElement::Node(expression) = child else {
                    return None;
                };
                let mut parts = expression.children();
                let path = parts.next().filter(|part| part.kind() == PATH_EXPR)?;
                if parts.next().is_some() {
                    return None;
                }
                let mut names = path.children();
                let name_node = names.next().filter(|part| part.kind() == PATH_NAME)?;
                if names.next().is_some() {
                    return None;
                }
                return path::identifier(&name_node).map(|name| (name, name_node.clone()));
            }
            _ => {}
        }
    }
    None
}

/// The label of a coverpoint, `[ [ type ] label : ] coverpoint ...`
/// (IEEE 1800 §19.5).
pub(super) fn coverpoint_label(node: &SyntaxNode) -> Option<SyntaxNode> {
    node.children()
        .take_while(|child| child.kind() != KW_coverpoint)
        .find(|child| child.kind() == NAME)
}

/// The label of a cross, `[ label : ] cross ...` (IEEE 1800 §19.6).
pub(super) fn cross_label(node: &SyntaxNode) -> Option<SyntaxNode> {
    let mut elements = node
        .children_with_tokens()
        .filter(|element| !element.is_trivia());
    match (elements.next(), elements.next()) {
        (Some(SyntaxElement::Node(first)), Some(next))
            if first.kind() == NAME && next.kind() == COLON =>
        {
            Some(first)
        }
        _ => None,
    }
}

/// The names in the list of a cross, after `cross` (IEEE 1800 §19.6).
pub(super) fn cross_items(node: &SyntaxNode) -> Vec<SyntaxNode> {
    let mut items = Vec::new();
    let mut listed = false;
    for child in node.children_with_tokens() {
        match child.kind() {
            KW_cross => listed = true,
            KW_iff | LBRACE | SEMI => break,
            NAME if listed => {
                if let iapyx_syntax::syntax::SyntaxElement::Node(node) = child {
                    items.push(node);
                }
            }
            _ => {}
        }
    }
    items
}

fn split_port_type(direction: Direction, kind: &SymbolKind) -> bool {
    matches!(kind, SymbolKind::Net)
        || (direction == Direction::Output && matches!(kind, SymbolKind::Var))
}

impl Export {
    pub(crate) fn new(package: ElementId, item: Option<String>, node: SyntaxNode) -> Self {
        Self {
            package,
            item,
            node,
        }
    }
}

impl Instance {
    pub(crate) fn new(
        name: String,
        symbol: Option<SymbolId>,
        element: Option<ElementId>,
        parent: Option<InstanceId>,
        scope: ScopeId,
        array: bool,
    ) -> Self {
        Self {
            name,
            symbol,
            element,
            parent,
            scope,
            array,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_member_access_terminates_on_a_cyclic_base_chain() {
        let source = concat!(
            "class Owner; int x; endclass\n",
            "class Reader; function int read(); return Owner::x; endfunction endclass",
        );
        let mut builder = Builder::collect(vec![SourceFile::systemverilog("t.sv", source)]);
        // Exercise member lookup even if base binding rejects cycles at declaration time.
        let reader = builder
            .elements
            .iter()
            .position(|element| element.name == "Reader")
            .unwrap();
        builder.elements[reader].base = Some(reader);
        builder.resolve();

        let [diagnostic] = builder.diagnostics.as_slice() else {
            panic!("unexpected diagnostics: {:?}", builder.diagnostics);
        };
        assert_eq!(builder.elements[reader].base, Some(reader));
        let member = source.rfind("x;").unwrap();
        assert_eq!(diagnostic.range.as_usize(), (member, member + 1));
        assert_eq!(
            diagnostic.message,
            "`x` is a property of the class `Owner` that is not static, so it is read through an object, not after `::` outside the class (Owner::x)"
        );
    }

    /// Fails unless every use of the name `text` resolved.
    fn all_resolved(builder: &Builder, text: &str) {
        let uses: Vec<_> = builder
            .references
            .iter()
            .filter(|reference| reference.node.text() == text)
            .collect();
        assert!(!uses.is_empty(), "no name {text:?} in the design");
        assert!(
            uses.iter().all(|reference| reference.target.is_some()),
            "{text:?} did not resolve: {:?}",
            builder.diagnostics
        );
    }

    #[test]
    fn a_nesting_past_the_depth_limit_of_the_walk_is_reported_once() {
        // The arguments of a call are read by a walk of their own, so calls
        // nested three deep recurse three levels. Past a limit of two the
        // outermost argument list is reported once, where the nesting is too
        // deep, and what it holds is not read; every name around it is. No
        // tree the parser accepts reaches `MAX_WALK_DEPTH`, so the limit is
        // lowered here to reach the report.
        let source = concat!(
            "module m; int w; function int f(int x); return x; endfunction\n",
            "initial w = f(f(f(1)));\n",
            "endmodule\n",
            "module n; int q; assign q = r; endmodule\n",
        );
        let mut builder = Builder::collect(vec![SourceFile::systemverilog("t.sv", source)]);
        builder.walk_depth_limit = 2;
        builder.resolve();

        let [depth, undeclared] = builder.diagnostics.as_slice() else {
            panic!("unexpected diagnostics: {:?}", builder.diagnostics);
        };
        let too_deep = source.find("(f(f(1)))").unwrap();
        assert_eq!(depth.range.as_usize(), (too_deep, too_deep + 9));
        assert_eq!(
            depth.message,
            "the names under this construct are not resolved: it is nested more than 2 levels, deeper than the resolver reads without overflowing the stack"
        );
        assert!(undeclared.message.contains("`r` is not declared"));
        // The call is read where the nesting is too deep; the calls it
        // holds are not.
        let calls = builder
            .references
            .iter()
            .filter(|reference| reference.node.text() == "f")
            .count();
        assert_eq!(calls, 1);
        for name in ["w", "f", "x", "q"] {
            all_resolved(&builder, name);
        }
    }

    #[test]
    fn a_chain_of_operators_is_not_bounded_by_the_depth_limit() {
        // A chain of operators is read without recursing, however long, so
        // it counts no level. A declaration, a statement and a continuous
        // assignment are each read by one walk within the walk of the
        // module; with the limit at that depth, a chain two thousand
        // operators long resolves whole in each, and every name in it.
        let chain = format!("w{}", " + w".repeat(2_000));
        let source = format!(
            "module m; int w; int q = {chain}; initial w = {chain}; assign q = {chain}; initial q = r; endmodule\n"
        );
        let mut builder = Builder::collect(vec![SourceFile::systemverilog("t.sv", &source)]);
        builder.walk_depth_limit = 2;
        builder.resolve();

        let [undeclared] = builder.diagnostics.as_slice() else {
            panic!("unexpected diagnostics: {:?}", builder.diagnostics);
        };
        assert!(undeclared.message.contains("`r` is not declared"));
        all_resolved(&builder, "w");
        let uses = builder
            .references
            .iter()
            .filter(|reference| reference.node.text() == "w")
            .count();
        assert_eq!(
            uses,
            3 * 2_001 + 1,
            "one use per operand, and the target of the statement"
        );
    }
}
