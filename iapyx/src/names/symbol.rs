//! The scopes, symbols, design elements and instances a design is resolved
//! into.

use std::collections::{BTreeMap, BTreeSet};

use iapyx_syntax::SyntaxNode;

use super::build::ClassBindings;
use super::{ElementId, FileId, InstanceId, ScopeId, SymbolId, TextRange};
use crate::design::NetType;

/// A declaration at the compilation unit or nested in another element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementKind {
    Module,
    Macromodule,
    Interface,
    Program,
    Package,
    Class,
    Primitive,
    Checker,
    Config,
}

impl ElementKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Macromodule => "macromodule",
            Self::Interface => "interface",
            Self::Program => "program",
            Self::Package => "package",
            Self::Class => "class",
            Self::Primitive => "primitive",
            Self::Checker => "checker",
            Self::Config => "configuration",
        }
    }

    /// The kind with its article, for a diagnostic: `a module`,
    /// `an interface`.
    pub fn with_article(self) -> &'static str {
        match self {
            Self::Module => "a module",
            Self::Macromodule => "a macromodule",
            Self::Interface => "an interface",
            Self::Program => "a program",
            Self::Package => "a package",
            Self::Class => "a class",
            Self::Primitive => "a primitive",
            Self::Checker => "a checker",
            Self::Config => "a configuration",
        }
    }

    /// Whether the element is instantiated: a module, an interface or a
    /// program.
    pub fn is_instantiated(self) -> bool {
        matches!(
            self,
            Self::Module | Self::Macromodule | Self::Interface | Self::Program
        )
    }
}

/// A modport of an interface (IEEE 1800 §25.5): the names it lets a
/// module reach.
#[derive(Clone, Debug)]
pub struct Modport {
    /// The `modport` declaration.
    pub node: SyntaxNode,
    /// Each net or variable by name, with the direction the modport gives it.
    pub ports: BTreeMap<String, Direction>,
    /// Scope of the explicit aliases declared by this modport.
    pub aliases: Option<ScopeId>,
    /// Each task or function the modport imports or exports.
    pub subprograms: BTreeSet<String>,
    /// Each clocking block the modport names.
    pub clocking: BTreeSet<String>,
}

/// An `export` of a package (IEEE 1800 clause 26): a name the package makes
/// visible to whoever imports it.
#[derive(Clone, Debug)]
pub struct Export {
    /// The package the name comes from.
    pub package: ElementId,
    /// The name; `None` for the wildcard `pkg::*`.
    pub item: Option<String>,
    /// The item of the `export` declaration.
    pub node: SyntaxNode,
}

/// A module, an interface, a program, a package, a primitive, a checker, a
/// class or a configuration.
#[derive(Clone, Debug)]
pub struct Element {
    pub kind: ElementKind,
    pub name: String,
    /// The scope of its body.
    pub scope: ScopeId,
    /// The declaration.
    pub node: SyntaxNode,
    pub file: FileId,
    /// Every scope nested in the body, the body's own scope first, and
    /// those of a checker declared in the body, whose names are resolved
    /// from there (IEEE 1800 §17.2).
    pub scopes: Vec<ScopeId>,
    /// Named ports as seen by an instantiation. An explicit external name
    /// belongs to this namespace even when the body uses a different name.
    pub ports: BTreeMap<String, SymbolId>,
    /// The ports in the order the header lists them, each at the position an
    /// ordered connection reaches it by (IEEE 1800 §23.3.2.1); `None` where
    /// the header lists a name that is no port.
    pub port_order: Vec<Option<SymbolId>>,
    /// The modports, for an interface.
    pub modports: BTreeMap<String, Modport>,
    /// Imported declarations this package makes visible through an export.
    pub(crate) reexports: BTreeMap<String, SymbolId>,
    /// The exports, for a package.
    pub exports: Vec<Export>,
    /// The base class of a class with an `extends` clause.
    pub base: Option<ElementId>,
    /// What the `extends` clause gives the type parameters of the base
    /// class (§8.25.1, §8.26): the specialization its members are read in.
    pub(super) base_arguments: ClassBindings,
    /// The interface classes an interface class extends after the first
    /// (§8.26), each with what the clause gives its type parameters.
    pub(super) further_bases: Vec<(ElementId, ClassBindings)>,
    /// The interface classes the `implements` clause of a class names
    /// (§8.26), each with what the clause gives its type parameters and
    /// where its name is written in the clause.
    pub(super) implemented: Vec<(ElementId, ClassBindings, TextRange)>,
    /// Whether the class is an `interface class` (§8.26).
    pub interface_class: bool,
}

impl Element {
    /// The direct bases of a class, in the order of its `extends` clause.
    pub(super) fn bases(&self) -> impl DoubleEndedIterator<Item = ElementId> + '_ {
        self.base
            .into_iter()
            .chain(self.further_bases.iter().map(|&(base, _)| base))
    }
}

/// What a scope belongs to.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ScopeKind {
    /// The compilation unit, `$unit` (IEEE 1800 §23.9).
    Unit,
    /// The body of a module.
    Module,
    /// The body of an interface.
    Interface,
    /// The body of a program.
    Program,
    /// The body of a package.
    Package,
    /// The body of a class.
    Class,
    /// The body of a checker.
    Checker,
    /// The body of a clocking block (IEEE 1800 §14.2).
    Clocking,
    Function,
    Task,
    /// A sequential or parallel block, or the header of a `for`.
    Block,
    /// A named or unnamed generate block, including a single conditional branch item.
    GenerateBlock,
    /// The body of a loop generate; each iteration is a scope of its own
    /// (IEEE 1800 clause 27).
    GenerateLoop,
    /// The members of a struct or a union.
    Struct,
    /// The names of an enum.
    Enum,
    /// The aliases declared by a modport.
    Modport,
    /// The body of a covergroup (IEEE 1800 §19.3): its formal arguments are
    /// its names, and its coverpoints and crosses are in `coverage`.
    Covergroup,
    /// The scope a coverpoint creates for its bins (§19.5).
    Coverpoint,
    /// The scope a cross creates for its bins (§19.6).
    Cross,
}

impl ScopeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unit => "the compilation unit",
            Self::Module => "module",
            Self::Interface => "interface",
            Self::Program => "program",
            Self::Package => "package",
            Self::Class => "class",
            Self::Checker => "checker",
            Self::Clocking => "clocking block",
            Self::Function => "function",
            Self::Task => "task",
            Self::Block => "block",
            Self::GenerateBlock => "generate block",
            Self::GenerateLoop => "loop generate block",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Modport => "modport",
            Self::Covergroup => "covergroup",
            Self::Coverpoint => "coverpoint",
            Self::Cross => "cross",
        }
    }
}

/// A `import pkg::* ;` of a scope.
#[derive(Clone, Debug)]
pub struct WildcardImport {
    /// File containing the import, including one at compilation-unit scope.
    pub file: FileId,
    /// The package; `None` until the name resolves, and when it does not.
    pub package: Option<ElementId>,
    /// The `pkg::*` item.
    pub node: SyntaxNode,
}

/// A lexical scope: a name space with a parent.
#[derive(Clone, Debug)]
pub struct Scope {
    pub kind: ScopeKind,
    /// The name a hierarchical name reaches the scope by, when it has one.
    pub name: Option<String>,
    pub parent: Option<ScopeId>,
    /// The construct whose names are written in the scope; `None` for the
    /// compilation unit and for the bindings of a successful pattern, whose
    /// uses span individual terms and branches.
    pub node: Option<SyntaxNode>,
    pub file: FileId,
    /// The design element the scope is the body of.
    pub element: Option<ElementId>,
    /// The symbol whose type has these members, for a struct or enum scope;
    /// `None` for an aggregate written in place where a type parameter is
    /// given its type.
    pub owner: Option<SymbolId>,
    /// The names declared in the scope, an explicit import included.
    pub symbols: BTreeMap<String, SymbolId>,
    /// The wildcard imports of the scope, in order.
    pub wildcard_imports: Vec<WildcardImport>,
    /// Where each explicit binding was imported, independently of where its
    /// original symbol was declared.
    pub(crate) explicit_import_sites: BTreeMap<String, (FileId, SyntaxNode)>,
    /// Wildcard names made locally visible by a reference (§26.3).
    pub(crate) active_wildcards: BTreeMap<String, super::resolve::ActiveWildcard>,
    /// Actual imports by immediate source package, for export declarations.
    pub(crate) imported: BTreeMap<ElementId, BTreeMap<String, SymbolId>>,
    /// The implicit nets `bind` directives declare here, at the very end of
    /// the scope (§23.11): no other simple name of the scope refers to one.
    pub(crate) bound_nets: BTreeSet<SymbolId>,
    /// The `export` declarations of a package.
    pub exports: Vec<SyntaxNode>,
    /// The coverage items a covergroup declares, its coverpoints and its
    /// crosses (IEEE 1800 §19.5, §19.6). They are a name space of their own:
    /// an identifier refers to a coverpoint in the list of a cross, in a
    /// hierarchical name after a covergroup variable or after `::` only.
    pub coverage: BTreeMap<String, SymbolId>,
}

/// The direction of a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
    Inout,
    Ref,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
            Self::Inout => "inout",
            Self::Ref => "ref",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "input" => Self::Input,
            "output" => Self::Output,
            "inout" => Self::Inout,
            "ref" => Self::Ref,
            _ => return None,
        })
    }
}

/// What a name declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Net,
    Var,
    Port {
        direction: Direction,
    },
    /// An explicit external port name, with its backing expression in `node`.
    PortAlias,
    Param {
        local: bool,
    },
    TypeParam {
        local: bool,
    },
    Specparam,
    Event,
    Genvar,
    EnumLiteral,
    /// A typedef; `members` is the scope of its struct, union or enum
    /// members.
    Typedef {
        members: Option<ScopeId>,
    },
    Function,
    Task,
    /// An instance of a module, an interface, a gate or a primitive.
    Instance {
        target: Option<ElementId>,
        gate: bool,
    },
    /// An instance of a checker (IEEE 1800 §17.3), of the checker `target`.
    /// It is not in the static instance tree: a hierarchical name does not
    /// reach into a checker (§23.6).
    CheckerInstance {
        target: ElementId,
    },
    /// A port of an interface (IEEE 1800 §25.3): `bus.slave b`,
    /// `interface b`. `interface` is `None` until the type name resolves,
    /// and for the generic `interface` port, which has no type of its own
    /// (`generic`).
    InterfacePort {
        interface: Option<ElementId>,
        modport: Option<String>,
        generic: bool,
    },
    /// A named block or generate block.
    Scope,
    /// Mutually exclusive generate blocks that declare the same label.
    ConditionalScope(Vec<ScopeId>),
    Modport,
    ModportAlias,
    Clocking,
    /// A signal of a clocking block, read as `cb.name` (IEEE 1800 §14.3).
    ClockingSignal,
    /// The label of a statement.
    Label,
    Let,
    Nettype,
    /// A covergroup type (§19.3); `members` is the scope of its body.
    Covergroup,
    /// A coverpoint of a covergroup, named by its label or by the variable
    /// it covers (§19.5); `members` is the scope of its bins.
    Coverpoint,
    /// A cross of a covergroup (§19.6); `members` is the scope of its bins.
    Cross,
    /// A bin of a coverpoint or of a cross.
    Bin,
    Property,
    Sequence,
    Constraint,
    /// A design element, by its name.
    Element(ElementId),
    /// A name an `import pkg::name ;` brought into the scope.
    Imported {
        package: Option<ElementId>,
    },
}

impl SymbolKind {
    /// A declaration that can supply the internal name of a non-ANSI
    /// header port (IEEE 1800 §23.2.2.1).
    pub(super) fn is_port_declaration(&self) -> bool {
        matches!(self, Self::Port { .. } | Self::InterfacePort { .. })
    }

    /// Whether the symbol is a value: a net, a variable, a port or a
    /// parameter, which a `.` takes into its type's members.
    pub fn is_value(&self) -> bool {
        matches!(
            self,
            Self::Net | Self::Var | Self::Port { .. } | Self::Param { .. } | Self::Specparam
        )
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Net => "a net",
            Self::Var => "a variable",
            Self::Port { direction } => match direction {
                Direction::Input => "an input port",
                Direction::Output => "an output port",
                Direction::Inout => "an inout port",
                Direction::Ref => "a ref port",
            },
            Self::PortAlias => "an external port",
            Self::TypeParam { .. } => "a type parameter",
            Self::Param { local: true } => "a local parameter",
            Self::Param { local: false } => "a parameter",
            Self::Specparam => "a specparam",
            Self::Event => "an event",
            Self::Genvar => "a genvar",
            Self::EnumLiteral => "an enum literal",
            Self::Typedef { .. } => "a type",
            Self::Function => "a function",
            Self::Task => "a task",
            Self::Instance { gate: true, .. } => "a gate instance",
            Self::Instance { .. } => "an instance",
            Self::CheckerInstance { .. } => "a checker instance",
            Self::InterfacePort { .. } => "an interface port",
            Self::Scope | Self::ConditionalScope(_) => "a named block",
            Self::Modport => "a modport",
            Self::ModportAlias => "a modport alias",
            Self::Clocking => "a clocking block",
            Self::ClockingSignal => "a clocking signal",
            Self::Label => "a statement label",
            Self::Let => "a let declaration",
            Self::Nettype => "a net type",
            Self::Covergroup => "a covergroup",
            Self::Coverpoint => "a coverpoint",
            Self::Cross => "a cross",
            Self::Bin => "a bins",
            Self::Property => "a property",
            Self::Sequence => "a sequence",
            Self::Constraint => "a constraint",
            Self::Element(_) => "a design element",
            Self::Imported { .. } => "an imported name",
        }
    }
}

/// A name a scope declares.
#[derive(Clone, Debug)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// The built-in net type written in a net or port declaration, or
    /// the default in effect where an implicit net is declared (§6.10).
    /// User-defined nettypes and ports without a written net type have none.
    pub net_type: Option<NetType>,
    /// The scope the name is declared in.
    pub scope: ScopeId,
    pub file: FileId,
    /// The declaration of the name. For a type a forward typedef declares
    /// (IEEE 1800 §6.18), the definition of the type once one completes it.
    pub node: SyntaxNode,
    /// The first forward typedef of the name, with its file, when one is
    /// written before the definition of the type that `node` is (IEEE 1800
    /// §6.18, §8.27): the name is declared from there on.
    pub forward: Option<(FileId, SyntaxNode)>,
    /// The scope of the declared type's members or of a subprogram's locals.
    pub members: Option<ScopeId>,
    /// Whether the name is declared as an unpacked array.
    pub array: bool,
}

impl Symbol {
    /// Where the name is declared from: its first forward typedef when one
    /// is written before the definition of its type (IEEE 1800 §6.18), its
    /// declaration otherwise.
    pub fn declared_from(&self) -> (FileId, &SyntaxNode) {
        self.forward
            .as_ref()
            .map_or((self.file, &self.node), |(file, node)| (*file, node))
    }
}

/// One instantiation in the static instance tree. A module instance, an
/// interface instance and an array of either is one node; a generate loop
/// is not expanded, so a declaration inside one stands for all its
/// iterations.
#[derive(Clone, Debug)]
pub struct Instance {
    /// The name of the instance, or of the top-level element.
    pub name: String,
    /// The symbol that declares the instance; `None` for `$root`.
    pub symbol: Option<SymbolId>,
    /// The element instantiated; `None` for `$root`.
    pub element: Option<ElementId>,
    pub parent: Option<InstanceId>,
    /// The scope the instance is declared in.
    pub scope: ScopeId,
    /// Whether the instance is an array.
    pub array: bool,
}
