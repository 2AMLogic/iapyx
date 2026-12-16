//! Elaboration: from the syntax tree to the design as a hierarchy of
//! instances (IEEE 1364-2005 clause 12; IEEE 1800 clause 27).
//!
//! [`elaborate`] reads parsed files, collects every module, interface,
//! program and primitive definition, and builds the instance tree from its
//! roots: each instantiation, with its parameter overrides, is one scope;
//! each generate block that a conditional, case or loop construct takes is a
//! scope named as the references name it, `begin : name` or `genblk<n>`; each
//! element of an instance array or of a loop is one scope, `u[2]`,
//! `blk[3]`. Parameters and localparams are evaluated per instance, with
//! their dependencies resolved and cycles reported, and a `defparam` sets the
//! parameter it names through the hierarchy.
//!
//! ```
//! let parsed = iapyx_syntax::parse_systemverilog(
//!     "module leaf; initial $display(\"%m\"); endmodule\n\
//!      module top; parameter N = 2; for (genvar i = 0; i < N; i = i + 1) begin : g leaf u(); end endmodule\n");
//! let design = iapyx::elab::elaborate(vec![iapyx::elab::SourceFile::new("top.sv", parsed)], None);
//! assert!(design.diagnostics.is_empty(), "{:?}", design.diagnostics);
//! let paths: Vec<String> = design.scopes().map(|scope| design.path(scope)).collect();
//! assert_eq!(paths, ["top", "top.g[0]", "top.g[0].u", "top.g[1]", "top.g[1].u"]);
//! ```
//!
//! What is elaborated and what is not is tracked by language section in
//! `docs/elaboration-coverage.md`.

pub mod eval;
pub mod param;
pub mod probe;
pub mod value;

mod hierarchy;

use std::collections::BTreeMap;
use std::fmt;

use iapyx_syntax::ast::{self, AstNode, Item};
use iapyx_syntax::{Parse, TextRange};

pub use param::{Declared, ParamType};
pub use value::Value;
/// One file of a design, with the name its diagnostics print.
#[derive(Clone)]
pub struct SourceFile {
    pub name: String,
    pub parse: Parse,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, parse: Parse) -> Self {
        Self {
            name: name.into(),
            parse,
        }
    }
}

/// An error of elaboration: a message and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The file, as an index into the design's files.
    pub file: usize,
    pub range: TextRange,
    pub message: String,
}

/// Which kind of definition a scope is an instance of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionKind {
    Module,
    Interface,
    Program,
    /// A user-defined primitive (IEEE 1364-2005 clause 8).
    Primitive,
}

/// A module, interface, program or primitive the design declares.
#[derive(Clone, Debug)]
pub struct Definition {
    pub kind: DefinitionKind,
    pub name: String,
    /// The file the definition is in.
    pub file: usize,
    /// The parameters an instantiation may override and the localparams, the
    /// header's first, in the order they are declared. A parameter declared
    /// inside a generate block belongs to the block's scopes instead.
    pub params: Vec<Declared>,
    has_parameter_ports: bool,
    port_names: Vec<String>,
    /// The items of the body, in order.
    pub items: Vec<Item>,
}

/// The generate construct a block was taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerateConstruct {
    If,
    Case,
    For,
    /// A `begin : name` block that stands in a generate region or a body,
    /// taken by no construct.
    Block,
}

/// What a scope of the hierarchy is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    /// A root: a module nobody instantiates, or the top the caller named.
    Top,
    /// An instance of a definition, one element of an instance array included.
    Instance { definition: usize },
    /// A gate, switch or pull instance (IEEE 1364-2005 §7).
    Gate { kind: String },
    /// A generate block: named, or `genblk<n>` when it is not. A block of a
    /// loop carries its genvar and the value the iteration gives it.
    Generate {
        construct: GenerateConstruct,
        named: bool,
        genvar: Option<(String, i128)>,
    },
}

/// How a parameter got its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The default of its declaration.
    Default,
    /// A positional override, `#( ... )`.
    Positional,
    /// A named override, `#(.name( ... ))`.
    Named,
    /// A `defparam`.
    Defparam,
}

/// A parameter with its value in one scope.
#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub value: Value,
    packed_range: Option<(i128, i128)>,
    /// A `localparam`.
    pub local: bool,
    pub origin: Origin,
    /// The expression that gave the value, and its file.
    pub node: Option<iapyx_syntax::SyntaxNode>,
    pub file: usize,
}

/// One scope of the hierarchy: a root, an instance, a gate or a generate
/// block.
#[derive(Clone, Debug)]
pub struct Scope {
    /// The scope's own name: `top`, `u0`, `u[2]`, `blk` or `genblk3`.
    pub name: String,
    segment: ScopeSegment,
    pub kind: ScopeKind,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// The file the scope's definition or construct is in.
    pub file: usize,
    /// The parameters and localparams in effect here. An instance holds its
    /// own; a generate block holds those declared inside it.
    pub params: Vec<Parameter>,
    /// The genvars declared directly in this scope.
    pub genvars: Vec<String>,
    /// The processes (`initial`, `always`, `final`) declared directly in
    /// this scope, their nodes.
    pub processes: Vec<iapyx_syntax::SyntaxNode>,
    /// The instance or construct the scope comes from.
    pub node: Option<iapyx_syntax::SyntaxNode>,
}

impl Scope {
    fn loop_index(&self, name: &str) -> Option<i128> {
        match &self.kind {
            ScopeKind::Generate {
                genvar: Some((variable, value)),
                ..
            } if variable == name => Some(*value),
            _ => None,
        }
    }
}

/// One component of a path. An index is distinct from brackets in an escaped
/// identifier, and a dot in an escaped identifier is part of that component.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ScopeSegment {
    identifier: String,
    index: Option<i128>,
}

impl ScopeSegment {
    fn new(identifier: impl Into<String>, index: Option<i128>) -> Self {
        Self {
            identifier: identifier.into(),
            index,
        }
    }

    fn local_name(&self) -> String {
        match self.index {
            Some(_) => self.to_string(),
            None => self.identifier.clone(),
        }
    }
}

impl fmt::Display for ScopeSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.identifier)?;
        if self.identifier.starts_with('\\') {
            f.write_str(" ")?;
        }
        if let Some(index) = self.index {
            write!(f, "[{index}]")?;
        }
        Ok(())
    }
}

fn render_path(segments: impl IntoIterator<Item = impl fmt::Display>) -> String {
    segments
        .into_iter()
        .map(|segment| segment.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

pub type ScopeId = usize;

/// The elaborated design.
#[derive(Clone)]
pub struct Design {
    pub files: Vec<SourceFile>,
    pub definitions: Vec<Definition>,
    pub scopes: Vec<Scope>,
    pub roots: Vec<ScopeId>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Parses nothing and elaborates everything: the definitions of `files`, and
/// the hierarchy from `top` when it is named, else from every module no
/// other module instantiates (IEEE 1364-2005 §12.1.3).
pub fn elaborate(files: Vec<SourceFile>, top: Option<&str>) -> Design {
    Design::build(files).elaborate(top)
}

impl Design {
    /// Collects the definitions of `files` without building the hierarchy.
    pub fn build(files: Vec<SourceFile>) -> Design {
        let mut design = Design {
            files,
            definitions: Vec::new(),
            scopes: Vec::new(),
            roots: Vec::new(),
            diagnostics: Vec::new(),
        };
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut unsupported: Vec<(usize, TextRange, String)> = Vec::new();
        let entries: Vec<(usize, String, DefinitionKind, iapyx_syntax::SyntaxNode)> = design
            .files
            .iter()
            .enumerate()
            .flat_map(|(file, source)| {
                let root = source.parse.syntax();
                ast::SourceFile::from_syntax(root)
                    .descriptions()
                    .filter_map(|description| {
                        let (kind, node) = match &description {
                            ast::Description::Module(module) => {
                                (DefinitionKind::Module, module.syntax())
                            }
                            ast::Description::Interface(interface) => {
                                (DefinitionKind::Interface, interface.syntax())
                            }
                            ast::Description::Program(program) => {
                                (DefinitionKind::Program, program.syntax())
                            }
                            ast::Description::Udp(udp) => (DefinitionKind::Primitive, udp.syntax()),
                            ast::Description::Config(config) => {
                                unsupported.push((
                                    file,
                                    config.syntax().text_range(),
                                    "not supported yet: a configuration and its library mapping"
                                        .to_owned(),
                                ));
                                return None;
                            }
                            ast::Description::Package(_)
                            | ast::Description::Class(_)
                            | ast::Description::Checker(_) => return None,
                        };
                        Some((file, simple_name(description.name()?), kind, node.clone()))
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        for (file, range, message) in unsupported {
            design.diagnostics.push(Diagnostic {
                file,
                range,
                message,
            });
        }
        for (file, name, kind, node) in entries {
            if let Some(&first) = seen.get(name.as_str()) {
                design.diagnostics.push(Diagnostic {
                    file,
                    range: node.text_range(),
                    message: format!(
                        "the {} `{name}` is declared twice; the first declaration is in {}",
                        kind_name(kind),
                        design.files[first].name
                    ),
                });
                continue;
            }
            seen.insert(name.clone(), file);
            let mut definition = Definition {
                kind,
                name,
                file,
                params: Vec::new(),
                has_parameter_ports: false,
                port_names: Vec::new(),
                items: Vec::new(),
            };
            if kind != DefinitionKind::Primitive {
                let items: Vec<Item> = match kind {
                    DefinitionKind::Interface => ast::InterfaceDecl::from_syntax(node.clone())
                        .items()
                        .collect(),
                    _ => ast::ModuleDecl::from_syntax(node.clone()).items().collect(),
                };
                let header = match kind {
                    DefinitionKind::Interface => ast::InterfaceDecl::from_syntax(node).header(),
                    _ => ast::ModuleDecl::from_syntax(node).header(),
                };
                if let Some(header) = header {
                    if let Some(params) = header.params() {
                        definition.has_parameter_ports = true;
                        for declared in param::collect(&params, true) {
                            push_param(&mut design.diagnostics, &mut definition, declared, file);
                        }
                    }
                    if let Some(ports) = header.ports() {
                        for port in ports.ports() {
                            if let Some(name) = ast::Port::cast(port.clone())
                                .and_then(|port| port.name().map(str::to_owned))
                            {
                                definition.port_names.push(name);
                            }
                            definition.port_names.extend(
                                port.child_nodes(iapyx_syntax::SyntaxKind::DECL_ITEM)
                                    .filter_map(ast::DeclItem::cast)
                                    .filter_map(|decl| decl.name().map(str::to_owned)),
                            );
                        }
                    }
                }
                for item in body_items(&items) {
                    if let ast::GenerateKind::Item(Item::Param(decl)) = item {
                        for mut declared in param::collect(&decl, false) {
                            // With a parameter port list, a parameter of the body is a
                            // localparam (IEEE 1800 §6.20.4).
                            declared.local |= definition.has_parameter_ports;
                            push_param(&mut design.diagnostics, &mut definition, declared, file);
                        }
                    }
                }
                definition.items = items;
            }
            design.definitions.push(definition);
        }
        design
    }

    /// Builds the hierarchy from `top` when it is named, else from every
    /// module no other module instantiates.
    pub fn elaborate(mut self, top: Option<&str>) -> Design {
        hierarchy::run(&mut self, top);
        self
    }

    /// The definitions of a file, in order.
    pub fn definition(&self, name: &str) -> Option<usize> {
        self.definitions
            .iter()
            .position(|definition| definition.name == name)
    }

    /// The hierarchical name of a scope, `top.u0.blk[2].x`. An escaped
    /// identifier keeps its backslash and ends at the space that terminates
    /// it (IEEE 1364-2005 §2.7.1), so a dot inside it is not a separator.
    pub fn path(&self, scope: ScopeId) -> String {
        render_path(self.scope_path(scope).into_iter().rev())
    }

    fn scope_path(&self, scope: ScopeId) -> Vec<&ScopeSegment> {
        let mut names = Vec::new();
        let mut current = Some(scope);
        while let Some(id) = current {
            names.push(&self.scopes[id].segment);
            current = self.scopes[id].parent;
        }
        names
    }

    /// The scope a hierarchical name names, when the design has one.
    pub fn find(&self, path: &str) -> Option<ScopeId> {
        let mut at: Option<ScopeId> = None;
        for segment in path_segments(path)? {
            let candidates = match at {
                Some(parent) => &self.scopes[parent].children,
                None => &self.roots,
            };
            at = Some(
                *candidates
                    .iter()
                    .find(|&&candidate| self.scopes[candidate].segment == segment)?,
            );
        }
        at
    }

    /// The value of the parameter `name` in `scope`, or in the generate
    /// blocks that enclose it up to its module instance.
    pub fn parameter(&self, scope: ScopeId, name: &str) -> Option<&Parameter> {
        let mut current = Some(scope);
        while let Some(id) = current {
            if let Some(parameter) = self.scopes[id].params.iter().find(|p| p.name == name) {
                return Some(parameter);
            }
            match self.scopes[id].kind {
                ScopeKind::Generate { .. } => current = self.scopes[id].parent,
                _ => return None,
            }
        }
        None
    }

    /// Every scope, roots first, each before its children.
    pub fn scopes(&self) -> impl Iterator<Item = ScopeId> {
        let mut order = Vec::with_capacity(self.scopes.len());
        let mut stack: Vec<ScopeId> = self.roots.clone();
        stack.reverse();
        while let Some(id) = stack.pop() {
            order.push(id);
            stack.extend(self.scopes[id].children.iter().rev().copied());
        }
        order.into_iter()
    }

    /// The diagnostics, each as `file:line:column: error: message`, sorted by
    /// position.
    pub fn render_diagnostics(&self) -> String {
        let mut out = String::new();
        for (file, source) in self.files.iter().enumerate() {
            let mine: Vec<iapyx_syntax::Diagnostic> = self
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.file == file)
                .map(|diagnostic| {
                    iapyx_syntax::Diagnostic::error(diagnostic.range, diagnostic.message.clone())
                })
                .collect();
            if !mine.is_empty() {
                out.push_str(&iapyx_syntax::diagnostics::render_all(
                    &mine,
                    &source.name,
                    source.parse.source(),
                    source.parse.line_index(),
                ));
            }
        }
        out
    }
}

impl fmt::Debug for Design {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Design")
            .field(
                "definitions",
                &self.definitions.iter().map(|d| &d.name).collect::<Vec<_>>(),
            )
            .field("diagnostics", &self.diagnostics)
            .finish()
    }
}

/// The names of a hierarchical path, split at the dots that are not inside an
/// escaped identifier. An escaped identifier starts with a backslash and ends
/// at white space, which is not part of its name.
fn path_segments(mut path: &str) -> Option<Vec<ScopeSegment>> {
    let mut segments = Vec::new();
    loop {
        let boundary = if path.starts_with('\\') {
            path.find(char::is_whitespace)
        } else {
            path.find(['.', '['])
        };
        let (identifier, rest) = path.split_at(boundary.unwrap_or(path.len()));
        if identifier.is_empty() {
            return None;
        }
        let rest = rest.trim_start();
        let (index, rest) = if let Some(select) = rest.strip_prefix('[') {
            let (index, rest) = select.split_once(']')?;
            (Some(index.trim().parse().ok()?), rest.trim_start())
        } else {
            (None, rest)
        };
        segments.push(ScopeSegment::new(identifier, index));
        if rest.is_empty() {
            return Some(segments);
        }
        path = rest.strip_prefix('.')?;
    }
}

/// Adds a declared parameter to a definition, reporting a name that the
/// definition's header or body already declares.
fn push_param(
    diagnostics: &mut Vec<Diagnostic>,
    definition: &mut Definition,
    declared: Declared,
    file: usize,
) {
    if definition
        .params
        .iter()
        .any(|existing| existing.name == declared.name)
    {
        diagnostics.push(Diagnostic {
            file,
            range: declared.decl.text_range(),
            message: format!(
                "the parameter `{}` is declared twice in `{}`",
                declared.name, definition.name
            ),
        });
    } else {
        definition.params.push(declared);
    }
}

fn kind_name(kind: DefinitionKind) -> &'static str {
    match kind {
        DefinitionKind::Module => "module",
        DefinitionKind::Interface => "interface",
        DefinitionKind::Program => "program",
        DefinitionKind::Primitive => "primitive",
    }
}

// A generate region contributes its items directly to the enclosing scope.
fn body_items(items: &[Item]) -> impl Iterator<Item = ast::GenerateKind> + '_ {
    items.iter().flat_map(|item| match item {
        Item::Generate(region) => region.items().map(|item| item.kind()).collect(),
        item => vec![ast::GenerateKind::Item(item.clone())],
    })
}

/// The name an identifier is compared by. An escaped identifier whose
/// characters are those of a simple identifier is that identifier (IEEE
/// 1364-2005 §2.7.1), so `\leaf ` names `leaf`; any other escaped identifier
/// keeps its backslash.
pub(crate) fn simple_name(text: &str) -> String {
    let Some(rest) = text.strip_prefix('\\') else {
        return text.to_owned();
    };
    let rest = rest.trim_end();
    let mut chars = rest.chars();
    let simple = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if simple {
        rest.to_owned()
    } else {
        text.to_owned()
    }
}
