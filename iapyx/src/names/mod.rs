//! Name resolution: what each name of a design refers to.
//!
//! [`Design::resolve`] takes parsed files and builds the three structures a
//! later stage needs to find a name: the scopes (IEEE 1800 §23.9, the
//! compilation-unit scope `$unit`, and the scope of every design element,
//! subprogram, generate block and named block), the symbols each scope
//! declares, and the static tree of instances. It then resolves every name
//! the files use and reports the ones it cannot.
//!
//! Element names, symbol names and lookup keys use the same spelling as
//! elaboration. An escaped simple identifier such as `\leaf ` names `leaf`
//! (IEEE 1800 §5.6.1). Other escaped identifiers keep the leading backslash
//! in the key, so `\a+b ` is stored as `\a+b`.
//!
//! A simple name is found in its own scope first, then in each enclosing
//! scope up to `$unit`; a scope also holds its package imports (IEEE 1800
//! clause 26), an explicit import before a wildcard import, and both before
//! the search moves outward (§23.8). A type and a name before `::` that
//! none of them declares is searched last in the built-in package `std`
//! (§26.7). A net or a variable is found only after its declaration (§6.5),
//! and in the compilation unit so is every name but a task or a function
//! (§3.12.1): a use before the declaration resolves to what else is
//! visible, and is reported when nothing is. A hierarchical name is
//! resolved in two halves (§23.6–§23.8): its first name is searched in the
//! scopes that enclose the reference, instance by instance up to `$root`,
//! and the search goes on past a scope that has the name without the rest
//! of the path; each name after it is searched in the scope the name
//! before it denotes, a module instance, an interface, a generate block or
//! a named block.
//!
//! Nothing here fails: a name that cannot be resolved is a diagnostic with
//! its file, line and column, and the design is returned with the rest of
//! its names resolved. What is resolved and what is not is tracked by
//! language section in `docs/name-resolution-coverage.md`.
//!
//! A long expression is no failure either: the tree is read with a work
//! list and not with one stack frame per level of nesting, so a chain of
//! operators, or of members, resolves however deep it is. The walk recurses
//! only into what a function of its own reads, a call's arguments or a
//! select's index, which the parser bounds; a nesting deeper still is a
//! diagnostic, in place of a stack overflow.
//!
//! ```
//! let design = iapyx::names::Design::resolve_one("top.sv", "module m; wire w; assign w = q; endmodule");
//! assert_eq!(design.diagnostics().len(), 1);
//! assert_eq!(design.diagnostics()[0].message, "`q` is not declared: no declaration in this scope, its enclosing scopes, `$unit` or a package import");
//! ```

mod build;
mod builtin;
mod instances;
mod path;
mod resolve;
mod symbol;

use std::collections::BTreeMap;
use std::fmt;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{Language, SyntaxKind, SyntaxNode};

pub use symbol::{
    Direction, Element, ElementKind, Export, Instance, Modport, Scope, ScopeKind, Symbol,
    SymbolKind, WildcardImport,
};

/// A file among those a design was resolved from.
pub type FileId = usize;
/// A scope of a design; an index into its scopes.
pub type ScopeId = usize;
/// A symbol of a design; an index into its symbols.
pub type SymbolId = usize;
/// A design element of a design; an index into its elements.
pub type ElementId = usize;
/// An instance of a design; an index into its instances. Instance 0 is `$root`.
pub type InstanceId = usize;

/// The instance everything is instantiated under, the `$root` of IEEE 1800
/// §23.6.
pub const ROOT: InstanceId = 0;

/// A file to resolve, with the name its diagnostics carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    pub name: String,
    pub language: Language,
    pub text: String,
}

impl SourceFile {
    /// A file read in `language`.
    pub fn new(name: impl Into<String>, text: impl Into<String>, language: Language) -> Self {
        Self {
            name: name.into(),
            language,
            text: text.into(),
        }
    }

    /// A file read as IEEE 1800 SystemVerilog.
    pub fn systemverilog(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new(name, text, Language::SystemVerilog)
    }

    /// A file read as Verilog-2005, where the words IEEE 1800 reserves are
    /// identifiers.
    pub fn verilog2005(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new(name, text, Language::Verilog2005)
    }
}

/// What a name resolved to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A symbol of a scope.
    Symbol(SymbolId),
    /// A scope a hierarchical name stops at: a generate block or a named
    /// block.
    Scope(ScopeId),
    /// An instance of the static instance tree.
    Instance(InstanceId),
    /// A member of a value: a struct member, an enum name or a class member.
    Member(SymbolId),
    /// A built-in method of its value, such as `size` of an array. It names
    /// nothing a scope declares.
    Builtin,
}

/// What a hierarchical name resolved to in one instance of the element it is
/// written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    /// The instance the name is read in: the instance an upward search
    /// started from, the instance a generic interface port is connected in,
    /// or the starting instance of a downward path. This is an instance
    /// of the element the name is written in, or `$root` for
    /// a non-instance context such as a package.
    pub instance: InstanceId,
    /// What the name resolved to in that instance; `None` when it did not
    /// resolve there, in which case a diagnostic names the instance.
    pub target: Option<Target>,
    /// The instance the name descended through in that instance.
    pub descended: Option<InstanceId>,
}

/// A name of the source and what it resolved to.
#[derive(Clone, Debug)]
pub struct Reference {
    /// The name as written: the whole hierarchical or qualified path.
    pub node: SyntaxNode,
    /// The scope the name is written in.
    pub scope: ScopeId,
    /// The file the name is in.
    pub file: FileId,
    /// What it resolved to; `None` when it did not resolve, in which case a
    /// diagnostic says why when the reference is active. For a name read in
    /// each instance this is the first site’s target, or `None` when there
    /// are no sites.
    pub target: Option<Target>,
    /// The instance a hierarchical name descended through, when it did.
    pub instance: Option<InstanceId>,
    /// A name read in each instance of the element where the reference
    /// exists: the first name of an upward search (IEEE 1800 §23.8), or a
    /// generic interface port (§25.3.3). What the name resolved to in each,
    /// in the order of the instance tree. `target` and `instance` are those
    /// of the first. A lexical path also records its sites when it resolves
    /// to different targets across instances.
    pub sites: Vec<Site>,
}

/// A name that did not resolve, with its file and range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: FileId,
    pub range: TextRange,
    pub message: String,
}

/// A design whose names are resolved.
#[derive(Debug)]
pub struct Design {
    /// The files of the design, then that of `std` when it was read.
    files: Vec<build::File>,
    /// The built-in package `std` (IEEE 1800 §26.7), when a file names it.
    std: Option<ElementId>,
    unit: ScopeId,
    elements: Vec<Element>,
    scopes: Vec<Scope>,
    symbols: Vec<Symbol>,
    instances: Vec<Instance>,
    references: Vec<Reference>,
    diagnostics: Vec<Diagnostic>,
}

impl Design {
    /// Resolves the names of `files` together, as one compilation.
    pub fn resolve(files: Vec<SourceFile>) -> Self {
        build::Builder::run(files)
    }

    /// Resolves the names of one file read as IEEE 1800 SystemVerilog.
    pub fn resolve_one(name: &str, text: &str) -> Self {
        Self::resolve(vec![SourceFile::systemverilog(name, text)])
    }

    /// The compilation-unit scope, `$unit`.
    pub fn unit(&self) -> ScopeId {
        self.unit
    }

    /// The name of a file.
    pub fn file_name(&self, file: FileId) -> &str {
        &self.files[file].name
    }

    /// Every scope, by id.
    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }

    /// A scope.
    pub fn scope(&self, scope: ScopeId) -> &Scope {
        &self.scopes[scope]
    }

    /// Every symbol, by id.
    pub fn symbols(&self) -> &[Symbol] {
        &self.symbols
    }

    /// A symbol.
    pub fn symbol(&self, symbol: SymbolId) -> &Symbol {
        &self.symbols[symbol]
    }

    /// Every design element in the order the files declare them: modules,
    /// interfaces, programs, packages, primitives, checkers, classes and
    /// configurations. The built-in package `std` and its classes (IEEE 1800
    /// §26.7) are among them when a file names one of them.
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    /// The element named `name` at the compilation unit.
    pub fn element(&self, name: &str) -> Option<&Element> {
        self.elements.iter().find(|element| {
            self.scopes[element.scope].parent == Some(self.unit) && element.name == name
        })
    }

    /// An element.
    pub fn element_by_id(&self, element: ElementId) -> &Element {
        &self.elements[element]
    }

    /// Every instance of the static instance tree in preorder, `$root` first.
    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// An instance.
    pub fn instance(&self, instance: InstanceId) -> &Instance {
        &self.instances[instance]
    }

    /// The instances directly under `instance`.
    pub fn children(&self, instance: InstanceId) -> impl Iterator<Item = InstanceId> + '_ {
        self.instances
            .iter()
            .enumerate()
            .filter(move |(_, child)| child.parent == Some(instance))
            .map(|(id, _)| id)
    }

    /// The path of instance names from `$root` to `instance`, `$root` and
    /// the compilation unit excluded.
    pub fn instance_path(&self, instance: InstanceId) -> Vec<&str> {
        instance_path(&self.instances, instance)
    }

    /// Every name of the files in source order within each scope, with what
    /// it resolved to.
    pub fn references(&self) -> &[Reference] {
        &self.references
    }

    /// The names that did not resolve, sorted by file and position.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Whether any name did not resolve.
    pub fn has_errors(&self) -> bool {
        !self.diagnostics.is_empty()
    }

    /// Every diagnostic rendered as `file:line:column: error: message`, one
    /// per line.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for diagnostic in &self.diagnostics {
            out.push_str(&self.render_diagnostic(diagnostic));
            out.push('\n');
        }
        out
    }

    /// One diagnostic rendered as `file:line:column: error: message`.
    pub fn render_diagnostic(&self, diagnostic: &Diagnostic) -> String {
        let file = &self.files[diagnostic.file];
        let span = file
            .parse
            .line_index()
            .span(file.parse.source(), diagnostic.range.start);
        format!("{}:{}: error: {}", file.name, span, diagnostic.message)
    }

    /// The simple name `name` as seen from `scope`: the scope chain up to
    /// `$unit` and the package imports of each scope, then the built-in
    /// package `std` (§26.7) when a file of the design names it or one of
    /// its classes. `None` when none of them declares it or when two
    /// wildcard imports disagree about it. A declaration is found wherever
    /// it is in its scope: a name used before the declaration of a net or a
    /// variable is reported by `resolve` (§6.5) and still resolves here.
    pub fn lookup(&self, scope: ScopeId, name: &str) -> Option<SymbolId> {
        resolve::lookup_lexical(self, scope, name).ok()
    }

    /// The names a scope declares itself, its explicit imports included.
    pub fn symbols_of(&self, scope: ScopeId) -> &BTreeMap<String, SymbolId> {
        &self.scopes[scope].symbols
    }

    /// Whether `name` is visible from `scope` through a wildcard import.
    pub fn wildcard_sources(&self, scope: ScopeId, name: &str) -> Vec<ElementId> {
        resolve::wildcard_sources(self, scope, name)
    }
}

impl fmt::Display for Design {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} files, {} elements, {} scopes, {} symbols, {} instances, {} references, {} diagnostics",
            self.files.len() - usize::from(self.std.is_some()),
            self.elements.len(),
            self.scopes.len(),
            self.symbols.len(),
            self.instances.len(),
            self.references.len(),
            self.diagnostics.len()
        )
    }
}

/// The names of the instances from `$root` down to `instance`, `$root`
/// excluded.
pub(crate) fn instance_path(instances: &[Instance], mut instance: InstanceId) -> Vec<&str> {
    let mut path = Vec::new();
    while instance != ROOT {
        let node = &instances[instance];
        path.push(node.name.as_str());
        instance = node.parent.unwrap_or(ROOT);
    }
    path.reverse();
    path
}

/// Whether a node opens a scope of its own, so that the names inside it are
/// resolved with that scope and not the enclosing one.
pub(crate) fn opens_scope(node: &SyntaxNode) -> bool {
    use SyntaxKind::*;
    match node.kind() {
        // A `for` loop is a scope where its header declares a variable
        // (IEEE 1800 §12.7.1).
        FOR_STMT => node
            .child_node(FOR_SPEC)
            .is_some_and(|spec| spec.child_node(VAR_DECL).is_some()),
        // A label before a statement that is no block names a block around
        // it (§9.3.5), whose node is the statement itself.
        STMT => ast::Stmt::from_syntax(node.clone())
            .block_scope()
            .is_some_and(|(block, _)| block == node),
        // The parser keeps an assertion item's label on the assertion
        // node itself. A procedural assertion has its label on the STMT.
        CONCURRENT_ASSERTION | IMMEDIATE_ASSERTION => node.child_node(NAME).is_some(),
        kind => matches!(
            kind,
            FUNCTION_DECL
                | TASK_DECL
                | SEQ_BLOCK
                | PAR_BLOCK
                | GENERATE_BLOCK
                | CLASS_DECL
                | PACKAGE_DECL
                | MODULE_DECL
                | INTERFACE_DECL
                | PROGRAM_DECL
                | CHECKER_DECL
                | CLOCKING_DECL
                | COVERGROUP_DECL
                | CONFIG_DECL
                | SEQUENCE_DECL
                | PROPERTY_DECL
                | LET_DECL
                | FOREACH_STMT
        ),
    }
}
