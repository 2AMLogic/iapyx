//! Building the scopes, the symbols and the design elements from the files.
//!
//! Three passes run over the trees. The first collects every design element
//! by name, so that a module may be instantiated before its declaration is
//! read. The second walks each element and declares what it declares into a
//! scope per design element, subprogram, generate block and named block.
//! The third resolves names; it is in `resolve`.

use std::collections::{BTreeMap, BTreeSet};

use iapyx_syntax::ast::{
    self, AstNode, ClassDecl, DataType, Description, GenerateBlock, GenerateCase, GenerateFor,
    GenerateIf, GenerateItem, GenerateKind, Item, ModportItem, ParamAssign, StructMember, TfPort,
    VarDecl,
};
use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode};
use iapyx_syntax::Parse;
use iapyx_syntax::SyntaxKind::*;

use super::symbol::{
    Direction, Element, ElementKind, Export, Instance, Modport, Scope, ScopeKind, Symbol,
    SymbolKind, WildcardImport,
};
use super::{
    path, resolve, Design, Diagnostic, ElementId, FileId, InstanceId, Reference, ScopeId,
    SourceFile, SymbolId, TextRange,
};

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
}

/// A declaration whose named type decides what it declares: a variable
/// whose type may be an interface or a class, or a port of an interface.
pub(super) struct PendingType {
    /// The name of the type.
    pub node: SyntaxNode,
    /// Every name declared with that type.
    pub symbols: Vec<SymbolId>,
}

pub(crate) struct Builder {
    pub files: Vec<File>,
    pub unit: ScopeId,
    pub elements: Vec<Element>,
    pub scopes: Vec<Scope>,
    pub symbols: Vec<Symbol>,
    pub instances: Vec<Instance>,
    pub references: Vec<Reference>,
    pub diagnostics: Vec<Diagnostic>,
    pub(super) targets: Vec<PendingTarget>,
    pub(super) types: Vec<PendingType>,
    /// The type names the third pass has read, so that the walk of names
    /// does not read them again.
    pub(super) typed: Vec<SyntaxNode>,
}

impl Builder {
    pub(crate) fn run(sources: Vec<SourceFile>) -> Design {
        let files: Vec<File> = sources
            .into_iter()
            .map(|source| File {
                parse: source.language.parse(&source.text),
                name: source.name,
            })
            .collect();
        let mut builder = Self {
            files,
            unit: 0,
            elements: Vec::new(),
            scopes: Vec::new(),
            symbols: Vec::new(),
            instances: Vec::new(),
            references: Vec::new(),
            diagnostics: Vec::new(),
            targets: Vec::new(),
            types: Vec::new(),
            typed: Vec::new(),
        };
        builder.unit = builder.new_scope(ScopeKind::Unit, None, None, None, 0);
        builder.collect_elements();
        builder.declare_unit();
        // A package is built before what imports it.
        for element in 0..builder.elements.len() {
            if builder.elements[element].kind == ElementKind::Package {
                builder.build_element(element);
            }
        }
        for element in 0..builder.elements.len() {
            if builder.elements[element].kind != ElementKind::Package {
                builder.build_element(element);
            }
        }
        builder.index_scopes();
        builder.resolve();
        builder.diagnostics.sort_by(|a, b| {
            (a.file, a.range.start, a.range.end).cmp(&(b.file, b.range.start, b.range.end))
        });
        let Builder {
            files,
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
            unit,
            elements,
            scopes,
            symbols,
            instances,
            references,
            diagnostics,
        }
    }

    fn new_scope(
        &mut self,
        kind: ScopeKind,
        name: Option<String>,
        parent: Option<ScopeId>,
        node: Option<SyntaxNode>,
        file: FileId,
    ) -> ScopeId {
        let id = self.scopes.len();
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
            exports: Vec::new(),
        });
        id
    }

    pub(super) fn error(&mut self, file: FileId, range: TextRange, message: String) {
        self.diagnostics.push(Diagnostic {
            file,
            range,
            message,
        });
    }

    /// `line:column` of the start of a range in its file.
    fn position(&self, file: FileId, range: TextRange) -> String {
        self.files[file]
            .parse
            .line_index()
            .span(self.files[file].parse.source(), range.start)
            .to_string()
    }

    /// Declares `name` in `scope`, or reports that the scope declares it
    /// already. Two explicit imports of one name are one symbol.
    fn declare(
        &mut self,
        scope: ScopeId,
        name: &str,
        kind: SymbolKind,
        node: SyntaxNode,
        file: FileId,
    ) -> Option<SymbolId> {
        let name = name.strip_prefix('\\').unwrap_or(name);
        if name.is_empty() {
            return None;
        }
        if let Some(&first) = self.scopes[scope].symbols.get(name) {
            let first_kind = self.symbols[first].kind.clone();
            let both_imports = matches!(
                (&first_kind, &kind),
                (SymbolKind::Imported { .. }, SymbolKind::Imported { .. })
            );
            if both_imports {
                return Some(first);
            }
            let first = &self.symbols[first];
            let message = if matches!(&first_kind, SymbolKind::Imported { .. })
                || matches!(&kind, SymbolKind::Imported { .. })
            {
                format!(
                    "`{name}` is imported into this scope and also declared here; the import is at {}",
                    self.position(first.file, first.node.text_range())
                )
            } else {
                format!(
                    "`{name}` is already declared in this scope as {}; the first declaration is at {}",
                    first_kind.as_str(),
                    self.position(first.file, first.node.text_range())
                )
            };
            self.error(file, node.text_range(), message);
            return None;
        }
        let id = self.symbols.len();
        self.symbols.push(Symbol {
            name: name.to_owned(),
            kind,
            scope,
            file,
            node,
            members: None,
            array: false,
        });
        self.scopes[scope].symbols.insert(name.to_owned(), id);
        Some(id)
    }

    fn new_element(
        &mut self,
        kind: ElementKind,
        name: &str,
        parent: ScopeId,
        node: SyntaxNode,
        file: FileId,
    ) -> ElementId {
        let scope_kind = match kind {
            ElementKind::Module | ElementKind::Macromodule => ScopeKind::Module,
            ElementKind::Interface => ScopeKind::Interface,
            ElementKind::Program => ScopeKind::Program,
            ElementKind::Package => ScopeKind::Package,
            ElementKind::Class => ScopeKind::Class,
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
            modports: BTreeMap::new(),
            exports: Vec::new(),
            base: None,
        });
        if let Some(symbol) = self.declare(parent, name, SymbolKind::Element(id), node, file) {
            self.symbols[symbol].members = Some(scope);
        }
        id
    }

    /// The first pass: every description of every file, by name.
    fn collect_elements(&mut self) {
        for file in 0..self.files.len() {
            let root = self.files[file].parse.syntax();
            let source = ast::SourceFile::cast(root).expect("the root is a source file");
            for description in source.descriptions() {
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
                let name = description
                    .name()
                    .map(|name| name.strip_prefix('\\').unwrap_or(name).to_owned());
                let Some(name) = name else {
                    continue;
                };
                self.new_element(kind, &name, self.unit, description.syntax().clone(), file);
            }
        }
    }

    /// Declares what the files declare outside every description.
    fn declare_unit(&mut self) {
        for file in 0..self.files.len() {
            let root = self.files[file].parse.syntax();
            for item in root.child_nodes(MODULE_ITEM) {
                self.declare_item(self.unit, Item::from_node(item));
            }
        }
    }

    fn scope_file(&self, scope: ScopeId) -> FileId {
        self.scopes[scope].file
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
            ElementKind::Module | ElementKind::Macromodule => {
                let module = ast::ModuleDecl::from_syntax(node);
                self.declare_header(scope, file, module.header());
                for item in module.items().collect::<Vec<_>>() {
                    self.declare_item(scope, item);
                }
            }
            ElementKind::Interface => {
                let interface = ast::InterfaceDecl::from_syntax(node);
                self.declare_header(scope, file, interface.header());
                for item in interface.items().collect::<Vec<_>>() {
                    self.declare_item(scope, item);
                }
            }
            ElementKind::Program => {
                let program = ast::ProgramDecl::from_syntax(node);
                self.declare_header(scope, file, program.header());
                for item in program.items().collect::<Vec<_>>() {
                    self.declare_item(scope, item);
                }
            }
            ElementKind::Package => {
                let package = ast::PackageDecl::from_syntax(node);
                for item in package.items().collect::<Vec<_>>() {
                    self.declare_item(scope, item);
                }
            }
            ElementKind::Class => self.build_class(scope, &ClassDecl::from_syntax(node)),
            _ => {}
        }
    }

    fn declare_header(&mut self, scope: ScopeId, file: FileId, header: Option<ast::ModuleHeader>) {
        let Some(header) = header else {
            return;
        };
        for import in header.imports().collect::<Vec<_>>() {
            self.declare_import(scope, &import);
        }
        if let Some(params) = header.params() {
            for assign in params.assignments().collect::<Vec<_>>() {
                self.declare_param(scope, file, &assign, false);
            }
        }
        if let Some(ports) = header.ports() {
            for port in ports.ports() {
                if port.kind() == PORT_DECL {
                    let port = ast::PortDecl::from_syntax(port);
                    self.declare_port(scope, &port);
                }
            }
        }
    }

    fn declare_param(&mut self, scope: ScopeId, file: FileId, assign: &ParamAssign, local: bool) {
        let name = assign.name().map(str::to_owned);
        if let Some(name) = name {
            self.declare(
                scope,
                &name,
                SymbolKind::Param { local },
                assign.syntax().clone(),
                file,
            );
        }
    }

    /// A port of a header. A port without a direction is a port of an
    /// interface (IEEE 1800 §25.8): `bus b`, `bus.slave b`, `interface b`
    /// and `interface.slave b`.
    fn declare_port(&mut self, scope: ScopeId, port: &ast::PortDecl) {
        let file = self.scope_file(scope);
        let node = port.syntax().clone();
        let Some(direction) = port.direction().and_then(Direction::parse) else {
            let generic = node
                .first_token()
                .is_some_and(|token| token.kind() == KW_interface);
            let (type_node, modport) = if generic {
                (None, node.child_text(NAME).map(str::to_owned))
            } else if let Some(data_type) = port.data_type() {
                let type_node = data_type
                    .type_name()
                    .and_then(|path| path::single_name(path.syntax()));
                (type_node, None)
            } else {
                let mut names = node.child_nodes(NAME);
                let type_node = names.next();
                (
                    type_node,
                    names.next().and_then(|name| path::identifier(&name)),
                )
            };
            let mut symbols = Vec::new();
            for item in port.names() {
                let name = item.name().unwrap_or_default();
                if let Some(symbol) = self.declare(
                    scope,
                    name,
                    SymbolKind::InterfacePort {
                        interface: None,
                        modport: modport.clone(),
                        generic,
                    },
                    item.syntax().clone(),
                    file,
                ) {
                    self.symbols[symbol].array = item.dimensions().next().is_some();
                    symbols.push(symbol);
                }
            }
            if let Some(type_node) = type_node {
                self.types.push(PendingType {
                    node: type_node,
                    symbols,
                });
            }
            return;
        };
        for item in port.names() {
            let name = item.name().unwrap_or_default();
            if let Some(symbol) = self.declare(
                scope,
                name,
                SymbolKind::Port { direction },
                item.syntax().clone(),
                file,
            ) {
                self.symbols[symbol].array = item.dimensions().next().is_some();
                let data_type = port.data_type();
                self.symbols[symbol].members = data_type
                    .as_ref()
                    .and_then(|data_type| self.inline_members(scope, file, symbol, data_type));
                let named = data_type
                    .as_ref()
                    .and_then(|data_type| data_type.type_name())
                    .and_then(|path| path::single_name(path.syntax()));
                if let Some(named) = named {
                    self.types.push(PendingType {
                        node: named,
                        symbols: vec![symbol],
                    });
                }
            }
        }
    }

    /// The member scope of a type declared in place: a struct, a union or
    /// an enum written in the declaration itself.
    fn inline_members(
        &mut self,
        scope: ScopeId,
        file: FileId,
        owner: SymbolId,
        data_type: &DataType,
    ) -> Option<ScopeId> {
        if let Some(structure) = data_type.struct_decl() {
            let names = structure
                .members()
                .flat_map(|member| self.member_names(&member))
                .collect::<Vec<_>>();
            return Some(self.member_scope(ScopeKind::Struct, scope, file, owner, names));
        }
        if let Some(union) = data_type.union_decl() {
            let names = union
                .members()
                .flat_map(|member| self.member_names(&member))
                .collect::<Vec<_>>();
            return Some(self.member_scope(ScopeKind::Struct, scope, file, owner, names));
        }
        if let Some(enumeration) = data_type.enum_decl() {
            let names = enumeration
                .names()
                .filter_map(|name| name.name().map(str::to_owned))
                .collect::<Vec<_>>();
            return Some(self.member_scope(ScopeKind::Enum, scope, file, owner, names));
        }
        None
    }

    fn member_names(&self, member: &StructMember) -> Vec<String> {
        member
            .names()
            .iter()
            .filter_map(|item| item.name().map(str::to_owned))
            .collect()
    }

    fn member_scope(
        &mut self,
        kind: ScopeKind,
        parent: ScopeId,
        file: FileId,
        owner: SymbolId,
        names: Vec<String>,
    ) -> ScopeId {
        let scope = self.new_scope(kind, None, Some(parent), None, file);
        self.scopes[scope].owner = Some(owner);
        let node = self.symbols[owner].node.clone();
        for name in names {
            self.declare(scope, &name, SymbolKind::Var, node.clone(), file);
        }
        scope
    }

    fn declare_item(&mut self, scope: ScopeId, item: Item) {
        let file = self.scope_file(scope);
        match item {
            Item::Port(port) => self.declare_port(scope, &port),
            Item::Param(param) => {
                let local = param.keyword() == Some("localparam");
                for assign in param.assignments().collect::<Vec<_>>() {
                    self.declare_param(scope, file, &assign, local);
                }
            }
            Item::Net(net) => {
                for item in net.names() {
                    let name = item.name().unwrap_or_default();
                    if let Some(symbol) =
                        self.declare(scope, name, SymbolKind::Net, item.syntax().clone(), file)
                    {
                        self.symbols[symbol].array = item.dimensions().next().is_some();
                    }
                }
            }
            Item::Var(var) => self.declare_var(scope, &var),
            Item::Event(node) | Item::Genvar(node) => {
                let kind = if node.kind() == EVENT_DECL {
                    SymbolKind::Event
                } else {
                    SymbolKind::Genvar
                };
                for item in node.child_nodes(DECL_ITEM) {
                    let item = ast::DeclItem::from_syntax(item);
                    let name = item.name().unwrap_or_default();
                    self.declare(scope, name, kind.clone(), item.syntax().clone(), file);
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
                        });
                    }
                }
            }
            Item::Function(_) => {
                let node = item.syntax().clone();
                self.declare_subprogram(scope, &node, ScopeKind::Function, SymbolKind::Function);
            }
            Item::Task(_) => {
                let node = item.syntax().clone();
                self.declare_subprogram(scope, &node, ScopeKind::Task, SymbolKind::Task);
            }
            Item::Generate(region) => {
                for item in region.items().collect::<Vec<_>>() {
                    self.declare_generate_item(scope, &item);
                }
            }
            Item::GenerateConstruct(node) => self.declare_generate(scope, &node),
            Item::Typedef(typedef) => self.declare_typedef(scope, &typedef),
            Item::Import(import) => self.declare_import(scope, &import),
            Item::Export(node) => self.scopes[scope].exports.push(node),
            Item::Modport(modport) => {
                let element = element_of(self, scope);
                if let Some(element) = element {
                    for item in modport.items().collect::<Vec<_>>() {
                        self.declare_modport(element, &item, scope, file);
                    }
                }
            }
            Item::Nettype(node) => {
                if let Some(name) = node.child_node(NAME) {
                    if let Some(text) = path::identifier(&name) {
                        self.declare(scope, &text, SymbolKind::Nettype, name, file);
                    }
                }
            }
            Item::Let(node) => {
                self.declare_subprogram(scope, &node, ScopeKind::Block, SymbolKind::Let);
            }
            Item::Class(_) => {
                let class = ClassDecl::from_syntax(item.syntax().clone());
                let name = class.name().unwrap_or_default();
                let node = class.syntax().clone();
                let element = self.new_element(ElementKind::Class, name, scope, node.clone(), file);
                self.build_class(self.elements[element].scope, &ClassDecl::from_syntax(node));
            }
            Item::Clocking(clocking) => {
                let name = clocking.name().unwrap_or_default();
                self.declare(
                    scope,
                    name,
                    SymbolKind::Clocking,
                    clocking.syntax().clone(),
                    file,
                );
            }
            Item::Property(property) => {
                let node = property.syntax().clone();
                self.declare_subprogram(scope, &node, ScopeKind::Block, SymbolKind::Property);
            }
            Item::Sequence(sequence) => {
                let node = sequence.syntax().clone();
                self.declare_subprogram(scope, &node, ScopeKind::Block, SymbolKind::Sequence);
            }
            Item::Constraint(constraint) => {
                let name = constraint.name().unwrap_or_default();
                self.declare(
                    scope,
                    name,
                    SymbolKind::Constraint,
                    constraint.syntax().clone(),
                    file,
                );
            }
            Item::Covergroup(covergroup) => {
                let name = covergroup.name().unwrap_or_default();
                self.declare(
                    scope,
                    name,
                    SymbolKind::Covergroup,
                    covergroup.syntax().clone(),
                    file,
                );
            }
            Item::Checker(_) => {
                let checker = ast::CheckerDecl::from_syntax(item.syntax().clone());
                let name = checker.name().unwrap_or_default();
                self.new_element(
                    ElementKind::Checker,
                    name,
                    scope,
                    checker.syntax().clone(),
                    file,
                );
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
            Item::Process(node) => self.walk_statements(scope, &node),
            Item::Assign(_)
            | Item::Defparam(_)
            | Item::Timeunit(_)
            | Item::Macro(_)
            | Item::Bind(_)
            | Item::DefaultDisable(_)
            | Item::Assertion(_)
            | Item::Dpi(_)
            | Item::Error(_) => {}
        }
    }

    /// A variable, or an interface instance: `bus b ;` declares an instance
    /// when `bus` names an interface, and its members are a class's when
    /// `bus` names a class. The third pass decides.
    fn declare_var(&mut self, scope: ScopeId, var: &VarDecl) {
        let file = self.scope_file(scope);
        let data_type = var.data_type();
        let named = data_type
            .as_ref()
            .and_then(|data_type| data_type.type_name())
            .and_then(|path| path::single_name(path.syntax()));
        let mut symbols = Vec::new();
        for item in var.names() {
            let name = item.name().unwrap_or_default();
            let Some(symbol) =
                self.declare(scope, name, SymbolKind::Var, item.syntax().clone(), file)
            else {
                continue;
            };
            self.symbols[symbol].array = item.dimensions().next().is_some();
            if named.is_none() {
                if let Some(data_type) = &data_type {
                    self.symbols[symbol].members =
                        self.inline_members(scope, file, symbol, data_type);
                }
            }
            symbols.push(symbol);
        }
        if let Some(named) = named {
            self.types.push(PendingType {
                node: named,
                symbols,
            });
        }
    }

    fn declare_typedef(&mut self, scope: ScopeId, typedef: &ast::TypedefDecl) {
        let file = self.scope_file(scope);
        let Some(name) = typedef.name().map(str::to_owned) else {
            return;
        };
        let Some(symbol) = self.declare(
            scope,
            &name,
            SymbolKind::Typedef { members: None },
            typedef.syntax().clone(),
            file,
        ) else {
            return;
        };
        let Some(data_type) = typedef.data_type() else {
            return;
        };
        if let Some(members) = self.inline_members(scope, file, symbol, &data_type) {
            self.symbols[symbol].members = Some(members);
            self.symbols[symbol].kind = SymbolKind::Typedef {
                members: Some(members),
            };
        }
    }

    fn declare_import(&mut self, scope: ScopeId, import: &ast::ImportDecl) {
        let file = self.scope_file(scope);
        for item in import.items() {
            let Some(package) = item.package().map(str::to_owned) else {
                continue;
            };
            let package = resolve::element_named(self, &package)
                .filter(|&element| self.elements[element].kind == ElementKind::Package);
            if item.is_wildcard() {
                let node = item.syntax().clone();
                self.scopes[scope]
                    .wildcard_imports
                    .push(WildcardImport { package, node });
            } else if let Some(name) = item.item() {
                self.declare(
                    scope,
                    name,
                    SymbolKind::Imported { package },
                    item.syntax().clone(),
                    file,
                );
            }
        }
    }

    fn declare_modport(
        &mut self,
        element: ElementId,
        item: &ModportItem,
        scope: ScopeId,
        file: FileId,
    ) {
        let Some(name) = item.name().map(str::to_owned) else {
            return;
        };
        let mut ports = BTreeMap::new();
        let mut subprograms = BTreeSet::new();
        let mut clocking = BTreeSet::new();
        for port in item.ports() {
            if port.is_import() || port.is_export() {
                if let Some(name) = port.name() {
                    subprograms.insert(name.to_owned());
                }
            } else if port.is_clocking() {
                if let Some(name) = port.name() {
                    clocking.insert(name.to_owned());
                }
            } else if let Some(direction) = port.direction().and_then(Direction::parse) {
                for declared in port.names() {
                    if let Some(name) = declared.name() {
                        ports.insert(name.to_owned(), direction);
                    }
                }
            }
        }
        self.declare(
            scope,
            &name,
            SymbolKind::Modport,
            item.syntax().clone(),
            file,
        );
        self.elements[element].modports.insert(
            name,
            Modport {
                node: item.syntax().clone(),
                ports,
                subprograms,
                clocking,
            },
        );
    }

    fn declare_subprogram(
        &mut self,
        scope: ScopeId,
        node: &SyntaxNode,
        kind: ScopeKind,
        symbol_kind: SymbolKind,
    ) {
        let file = self.scope_file(scope);
        let Some(name_node) = node.child_node(NAME) else {
            return;
        };
        // A method declared outside its class, `function C::m`, is not
        // declared here: its scope is the class.
        if name_node.child_node(PATH_EXPR).is_some() {
            return;
        }
        let Some(name) = path::identifier(&name_node) else {
            return;
        };
        let Some(symbol) = self.declare(scope, &name, symbol_kind, node.clone(), file) else {
            return;
        };
        let inner = self.new_scope(kind, Some(name), Some(scope), Some(node.clone()), file);
        self.scopes[inner].owner = Some(symbol);
        for port in node.descendants().filter(|node| node.kind() == TF_PORT) {
            if let Some(name) = TfPort::from_syntax(port.clone()).name() {
                let name = name.to_owned();
                self.declare(inner, &name, SymbolKind::Var, port, file);
            }
        }
        for item in node.child_nodes(BLOCK_ITEM) {
            self.declare_item(inner, Item::from_node(item));
        }
        self.walk_statements(inner, node);
    }

    fn build_class(&mut self, scope: ScopeId, class: &ClassDecl) {
        let file = self.scope_file(scope);
        if let Some(params) = class.parameters() {
            for assign in params.assignments().collect::<Vec<_>>() {
                self.declare_param(scope, file, &assign, false);
            }
        }
        for item in class.items().collect::<Vec<_>>() {
            match item.kind() {
                ast::ClassItemKind::Method(method) => {
                    if let Some(body) = method.body() {
                        let (kind, symbol_kind) = match &body {
                            ast::MethodBody::Function(_) => {
                                (ScopeKind::Function, SymbolKind::Function)
                            }
                            ast::MethodBody::Task(_) => (ScopeKind::Task, SymbolKind::Task),
                        };
                        self.declare_subprogram(scope, body.syntax(), kind, symbol_kind);
                    }
                }
                ast::ClassItemKind::Property(property) => self.declare_var(scope, &property),
                ast::ClassItemKind::Constraint(constraint) => {
                    let name = constraint.name().unwrap_or_default();
                    self.declare(
                        scope,
                        name,
                        SymbolKind::Constraint,
                        constraint.syntax().clone(),
                        file,
                    );
                }
                ast::ClassItemKind::Param(param) => {
                    for assign in param.assignments().collect::<Vec<_>>() {
                        self.declare_param(scope, file, &assign, false);
                    }
                }
                ast::ClassItemKind::Typedef(typedef) => self.declare_typedef(scope, &typedef),
                ast::ClassItemKind::Import(import) => self.declare_import(scope, &import),
                ast::ClassItemKind::Class(_) => {
                    let nested = ClassDecl::from_syntax(item.syntax().clone());
                    let name = nested.name().unwrap_or_default();
                    let node = nested.syntax().clone();
                    let element =
                        self.new_element(ElementKind::Class, name, scope, node.clone(), file);
                    self.build_class(self.elements[element].scope, &ClassDecl::from_syntax(node));
                }
                ast::ClassItemKind::Covergroup(covergroup) => {
                    let name = covergroup.name().unwrap_or_default();
                    self.declare(
                        scope,
                        name,
                        SymbolKind::Covergroup,
                        covergroup.syntax().clone(),
                        file,
                    );
                }
                ast::ClassItemKind::Error(_) => {}
            }
        }
    }

    fn declare_generate(&mut self, scope: ScopeId, node: &SyntaxNode) {
        match node.kind() {
            GENERATE_FOR => {
                let generate = GenerateFor::from_syntax(node.clone());
                let Some(body) = generate.body() else {
                    return;
                };
                if body.kind() != GENERATE_BLOCK {
                    if let Some(item) = GenerateItem::cast(body) {
                        self.declare_generate_item(scope, &item);
                    }
                    return;
                }
                let file = self.scope_file(scope);
                let block = GenerateBlock::from_syntax(body.clone());
                let name = block.name().map(str::to_owned);
                let inner = self.new_scope(
                    ScopeKind::GenerateLoop,
                    name.clone(),
                    Some(scope),
                    Some(body.clone()),
                    file,
                );
                if let Some(name) = &name {
                    self.declare(scope, name, SymbolKind::Scope, body.clone(), file);
                }
                if let Some(spec) = generate.spec() {
                    if spec
                        .descendant_tokens()
                        .any(|token| token.kind() == KW_genvar)
                    {
                        let genvar = spec
                            .descendants()
                            .find(|node| node.kind() == LVALUE)
                            .and_then(|lvalue| lvalue.child_node(PATH_EXPR))
                            .and_then(|path| path.child_node(PATH_NAME));
                        if let Some(genvar) = genvar {
                            if let Some(text) = path::identifier(&genvar) {
                                self.declare(inner, &text, SymbolKind::Genvar, genvar, file);
                            }
                        }
                    }
                }
                for item in block.items().collect::<Vec<_>>() {
                    self.declare_generate_item(inner, &item);
                }
            }
            GENERATE_IF => {
                let generate = GenerateIf::from_syntax(node.clone());
                for branch in [generate.then_item(), generate.else_item()]
                    .into_iter()
                    .flatten()
                {
                    self.declare_generate_item(scope, &branch);
                }
            }
            GENERATE_CASE => {
                let generate = GenerateCase::from_syntax(node.clone());
                for arm in generate.arms().collect::<Vec<_>>() {
                    for item in arm
                        .child_nodes(GENERATE_ITEM)
                        .filter_map(GenerateItem::cast)
                    {
                        self.declare_generate_item(scope, &item);
                    }
                }
            }
            _ => {}
        }
    }

    fn declare_generate_item(&mut self, scope: ScopeId, item: &GenerateItem) {
        match item.kind() {
            GenerateKind::Block(block) => {
                let file = self.scope_file(scope);
                let name = block.name().map(str::to_owned);
                let inner = self.new_scope(
                    ScopeKind::GenerateBlock,
                    name.clone(),
                    Some(scope),
                    Some(block.syntax().clone()),
                    file,
                );
                if let Some(name) = &name {
                    self.declare(scope, name, SymbolKind::Scope, block.syntax().clone(), file);
                }
                for inner_item in block.items().collect::<Vec<_>>() {
                    self.declare_generate_item(inner, &inner_item);
                }
            }
            GenerateKind::If(_) | GenerateKind::Case(_) | GenerateKind::For(_) => {
                if let Some(node) = item
                    .syntax()
                    .children()
                    .find(|child| child.kind() != ATTRIBUTE)
                {
                    self.declare_generate(scope, &node);
                }
            }
            GenerateKind::Item(inner) => match inner {
                // An item the view does not type is read from its node.
                Item::Error(_) => self.declare_item(scope, Item::from_node(item.syntax().clone())),
                item => self.declare_item(scope, item),
            },
            GenerateKind::CheckerItem(_) => {}
        }
    }

    /// Declares the blocks of the statements under `node`, each in a scope
    /// of its own: a named block is reached by hierarchical name, and what
    /// a block declares is not visible outside it.
    fn walk_statements(&mut self, scope: ScopeId, node: &SyntaxNode) {
        for child in node.children() {
            self.statement_node(scope, child);
        }
    }

    fn statement_node(&mut self, scope: ScopeId, node: SyntaxNode) {
        let file = self.scope_file(scope);
        match node.kind() {
            SEQ_BLOCK | PAR_BLOCK => {
                let label = node
                    .child_node(NAME)
                    .and_then(|name| path::identifier(&name));
                let inner = self.new_scope(
                    ScopeKind::Block,
                    label.clone(),
                    Some(scope),
                    Some(node.clone()),
                    file,
                );
                if let Some(label) = &label {
                    self.declare(scope, label, SymbolKind::Scope, node.clone(), file);
                }
                for item in node.child_nodes(BLOCK_ITEM) {
                    self.declare_item(inner, Item::from_node(item));
                }
                self.walk_statements(inner, &node);
            }
            FOR_STMT | FOREACH_STMT => {
                let inner = self.new_scope(
                    ScopeKind::Block,
                    None,
                    Some(scope),
                    Some(node.clone()),
                    file,
                );
                if node.kind() == FOR_STMT {
                    if let Some(spec) = node.child_node(FOR_SPEC) {
                        for var in spec.child_nodes(VAR_DECL) {
                            self.declare_var(inner, &VarDecl::from_syntax(var));
                        }
                    }
                } else if let Some(foreach) = ast::ForeachStmt::cast(node.clone()) {
                    for name in foreach.loop_variables() {
                        self.declare(inner, name, SymbolKind::Var, node.clone(), file);
                    }
                }
                self.walk_statements(inner, &node);
            }
            STMT => {
                let mut elements = node
                    .children_with_tokens()
                    .filter(|element| !element.is_trivia());
                let label = match (elements.next(), elements.next()) {
                    (Some(SyntaxElement::Node(first)), Some(next))
                        if first.kind() == NAME && next.kind() == COLON =>
                    {
                        path::identifier(&first).map(|label| (label, first))
                    }
                    _ => None,
                };
                if let Some((label, first)) = label {
                    self.declare(scope, &label, SymbolKind::Label, first, file);
                }
                self.walk_statements(scope, &node);
            }
            FUNCTION_DECL | TASK_DECL | CLASS_DECL => {}
            _ => self.walk_statements(scope, &node),
        }
    }

    /// Gives every scope the element it is written in, and the element the
    /// list of its scopes.
    fn index_scopes(&mut self) {
        for scope in 0..self.scopes.len() {
            let mut owner = self.scopes[scope].element;
            let mut parent = self.scopes[scope].parent;
            while owner.is_none() {
                match parent {
                    Some(next) => {
                        owner = self.scopes[next].element;
                        parent = self.scopes[next].parent;
                    }
                    None => break,
                }
            }
            if let Some(element) = owner {
                self.elements[element].scopes.push(scope);
            }
            let (name, parent) = (&self.scopes[scope].name, self.scopes[scope].parent);
            if let (Some(name), Some(parent)) = (name, parent) {
                if let Some(&symbol) = self.scopes[parent].symbols.get(name) {
                    if self.symbols[symbol].kind == SymbolKind::Scope {
                        self.symbols[symbol].members = Some(scope);
                    }
                }
            }
        }
    }

    /// The element a scope is written in.
    pub(super) fn element_of(&self, scope: ScopeId) -> Option<ElementId> {
        element_of(self, scope)
    }
}

/// The element a scope is the body of, or is written in.
fn element_of(builder: &Builder, scope: ScopeId) -> Option<ElementId> {
    let mut scope = Some(scope);
    while let Some(current) = scope {
        if let Some(element) = builder.scopes[current].element {
            return Some(element);
        }
        scope = builder.scopes[current].parent;
    }
    None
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
