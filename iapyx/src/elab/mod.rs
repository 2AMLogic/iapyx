//! Elaboration: from a syntax tree to a [`Design`](crate::design::Design)
//! (IEEE 1364-2005 clause 12; IEEE 1800 clause 23).
//!
//! What elaboration reads is tracked by language section in
//! `docs/elaboration-coverage.md`. A construct it does not read is
//! reported where it stands, under its section, and the design it is in
//! is not complete ([`Design::is_complete`](crate::design::Design::is_complete));
//! nothing is dropped silently.
//!
//! The elaborator lists the definitions of the text once, then elaborates
//! a top instance for every top module. An instance is elaborated in two
//! passes over its module's body: the first declares what the body
//! declares, the second lowers its processes and its child instances, so a
//! name is known before the process that uses it, wherever it is declared.
//! Every position it records is a [`Loc`](crate::design::Loc) in the parsed
//! text.

pub mod decl;
pub mod expr;
pub mod items;
pub mod stmt;

use std::collections::HashMap;

use iapyx_syntax::ast::{self, AstNode, Item, ModuleDecl, TimeunitDecl};
use iapyx_syntax::{
    Parse,
    SyntaxKind::{self, *},
    SyntaxNode, SyntaxToken, TextRange,
};

use crate::design::{
    Builder, Code, Def, DefId, DefKind, Diagnostic, Direction, Element, ExprId, ExprKind, GateKind,
    Instance, InstanceId, Loc, NetType, ObjKind, Object, ObjectId, Override, Param, Port, Scale,
    Scope, ScopeId, Section, Severity, SourceUnit, Sources, StmtId, TimeScale, Type, TypeId,
};

/// What a design elaborates from and how.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// The module to elaborate as the top of the design. When no module is
    /// named, every module that nothing instantiates is a top (IEEE
    /// 1364-2005 §12.1).
    pub top: Option<String>,
}

/// A design and everything elaboration found about it.
#[derive(Debug)]
pub struct Elaborated {
    pub design: crate::design::Design,
    /// Every diagnostic, in the order found.
    pub diagnostics: Vec<Diagnostic>,
}

impl Elaborated {
    /// Whether elaboration found an error. A design with an error is not
    /// run.
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    /// The sections with a construct elaboration did not read.
    pub fn unsupported(&self) -> impl Iterator<Item = Section> + '_ {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::Unsupported)
            .filter_map(|diagnostic| diagnostic.section)
    }

    /// Every diagnostic rendered, sorted by position.
    pub fn render(&self) -> String {
        crate::design::render_all(&self.diagnostics, &self.design.sources)
    }
}

/// Where and how an instance is instantiated: its name in its parent,
/// its parent, where it was written, and what it connects and overrides.
pub(crate) struct Site {
    pub name: String,
    pub parent: Option<InstanceId>,
    pub loc: Loc,
    pub connections: Vec<crate::design::Connection>,
    pub params: Vec<Override>,
}

/// A scope names are resolved in: an instance's own, or a named block's
/// inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ctx {
    pub instance: InstanceId,
    pub scope: ScopeId,
}

/// The state of the directives that apply where a construct stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Directives {
    /// What an implicit net is declared as; `None` after
    /// `` `default_nettype none ``.
    default_nettype: Option<NetType>,
    time_scale: Option<TimeScale>,
}

impl Default for Directives {
    /// Before any directive: an implicit net is a `wire`.
    fn default() -> Self {
        Directives {
            default_nettype: Some(NetType::Wire),
            time_scale: None,
        }
    }
}

pub(crate) struct Elaborator<'a> {
    builder: Builder,
    /// The root of the syntax tree.
    root: SyntaxNode,
    /// The unit every location of this text is in.
    unit: u32,
    options: &'a Options,
    diagnostics: Vec<Diagnostic>,
    /// Every definition, by name.
    defs: HashMap<String, DefId>,
    /// The module declaration of each definition, by definition index.
    modules: Vec<Option<ModuleDecl>>,
    /// The directives in force from each `` `default_nettype `` or
    /// `` `timescale `` on, by the offset of the directive.
    directives: Vec<(u32, Directives)>,
    /// The time unit and precision the compilation unit declares before
    /// any module.
    unit_time_scale: Option<TimeScale>,
    /// What an `input`, `output` or `inout` declaration of a body says
    /// about a port, by instance and name.
    port_views: HashMap<(InstanceId, String), decl::View>,
    /// What a net or variable declaration of a body says about a port, by
    /// instance and name.
    port_data: HashMap<(InstanceId, String), decl::View>,
    /// The named blocks a statement is in, innermost last.
    blocks: Vec<(String, StmtId)>,
    /// The diagnostics already reported, by severity, code, position and
    /// message.
    reported: std::collections::HashSet<(Severity, Code, Option<Loc>, String)>,
}

/// Elaborates a parsed text into a design.
///
/// `unit` is the text `parse` read and the map from it back to the
/// original files; `options` names the top module or lets every module
/// that nothing instantiates be one.
pub fn elaborate(parse: &Parse, unit: SourceUnit, options: &Options) -> Elaborated {
    let mut sources = Sources::new();
    let index = sources.add(unit);
    let mut elaborator = Elaborator {
        builder: Builder::new(sources),
        root: parse.syntax(),
        unit: index,
        options,
        diagnostics: Vec::new(),
        defs: HashMap::new(),
        modules: Vec::new(),
        directives: Vec::new(),
        unit_time_scale: None,
        port_views: HashMap::new(),
        port_data: HashMap::new(),
        blocks: Vec::new(),
        reported: std::collections::HashSet::new(),
    };
    elaborator.run(parse);
    Elaborated {
        design: elaborator.builder.finish(),
        diagnostics: elaborator.diagnostics,
    }
}

impl Elaborator<'_> {
    fn run(&mut self, parse: &Parse) {
        for found in parse.diagnostics() {
            let range = found.range;
            let mut diagnostic =
                Diagnostic::error(Code::Syntax, self.range(range), found.message.clone());
            diagnostic.severity = match found.severity {
                iapyx_syntax::Severity::Error => Severity::Error,
                iapyx_syntax::Severity::Warning => Severity::Warning,
            };
            self.diagnostics.push(diagnostic);
        }
        self.collect_directives();
        self.collect_definitions();
        self.elaborate_roots();
    }

    // ---- positions and diagnostics --------------------------------------

    /// Where a node was written.
    pub(crate) fn loc(&self, node: &SyntaxNode) -> Loc {
        self.range(node.text_range())
    }

    /// Where a token was written.
    pub(crate) fn token_loc(&self, token: &SyntaxToken) -> Loc {
        self.range(token.text_range())
    }

    /// The location of the first `NAME` a node holds, or of the node.
    pub(crate) fn name_loc(&self, node: &SyntaxNode) -> Loc {
        node.child_node(NAME)
            .map_or_else(|| self.loc(node), |name| self.loc(&name))
    }

    pub(crate) fn range(&self, range: TextRange) -> Loc {
        Loc::new(self.unit, range.start.as_usize(), range.end.as_usize())
    }

    /// The first `name` token of a node as its own location.
    pub(crate) fn word_loc(&self, node: &SyntaxNode) -> Loc {
        node.first_token()
            .map_or_else(|| self.loc(node), |token| self.token_loc(&token))
    }

    pub(crate) fn error(&mut self, code: Code, loc: Loc, message: String) {
        self.report(Diagnostic::error(code, loc, message));
    }

    /// A construct elaboration does not read yet.
    pub(crate) fn unsupported(&mut self, section: Section, loc: Loc, what: &str) {
        self.builder.add_unread(loc);
        self.report(Diagnostic::unsupported(section, loc, what));
    }

    /// Reports a diagnostic. A module elaborated for several instances
    /// reports each of its constructs once.
    pub(crate) fn report(&mut self, diagnostic: Diagnostic) {
        let key = (
            diagnostic.severity,
            diagnostic.code,
            diagnostic.loc,
            diagnostic.message.clone(),
        );
        if !self.reported.insert(key) {
            return;
        }
        self.diagnostics.push(diagnostic);
    }

    fn design(&self) -> &crate::design::Design {
        self.builder.design()
    }

    // ---- the directives -------------------------------------------------

    /// Records the `` `default_nettype `` and `` `timescale `` directives
    /// of the text, by position (IEEE 1364-2005 clause 19).
    fn collect_directives(&mut self) {
        let mut state = Directives::default();
        for token in self.root.descendant_tokens() {
            if token.kind() != DIRECTIVE {
                continue;
            }
            // A comment after the operands is not part of the directive.
            let text = strip_comments(token.text());
            let words: Vec<&str> = text.split_whitespace().collect();
            let loc = self.token_loc(&token);
            match words.first().copied() {
                Some("`resetall") => state = Directives::default(),
                Some("`default_nettype") => match words.get(1).copied() {
                    Some("none") => state.default_nettype = None,
                    Some(name) => match net_type(name) {
                        Some(kind) => state.default_nettype = Some(kind),
                        None => self.error(
                            Code::TimeScale,
                            loc,
                            format!("`default_nettype {name}` names no net type"),
                        ),
                    },
                    None => {
                        self.error(
                            Code::TimeScale,
                            loc,
                            "`default_nettype` names no net type".to_owned(),
                        );
                    }
                },
                Some("`timescale") => match words.get(1..).map(|parts| parts.join(" ")) {
                    Some(text) => match parse_time_scale(&text) {
                        Some(found) => state.time_scale = Some(found),
                        None => self.error(
                            Code::TimeScale,
                            loc,
                            format!("`timescale` reads `{text}`, which is not a time unit with an optional precision"),
                        ),
                    },
                    None => self.error(
                        Code::TimeScale,
                        loc,
                        "`timescale` gives no time unit".to_owned(),
                    ),
                },
                _ => {}
            }
            self.directives
                .push((token.text_range().start.as_u32(), state));
        }
    }

    /// The directives in force at an offset.
    fn directives_at(&self, offset: u32) -> Directives {
        let index = self.directives.partition_point(|(at, _)| *at <= offset);
        index
            .checked_sub(1)
            .map_or(Directives::default(), |index| self.directives[index].1)
    }

    // ---- definitions ----------------------------------------------------

    /// Lists what the text defines: its modules, and every other
    /// description and compilation-unit item, which it reports.
    fn collect_definitions(&mut self) {
        for kind in GATES {
            let name = kind.name().to_owned();
            let def = self.builder.add_def(Def {
                name: name.clone(),
                kind: DefKind::Gate(kind),
                loc: None,
                ports: Vec::new(),
                params: Vec::new(),
            });
            self.defs.insert(name, def);
            self.modules.push(None);
        }
        for node in self.root.children() {
            match node.kind() {
                MODULE_DECL => self.add_module(node),
                UDP_DECL => self.add_primitive(node),
                CONFIG_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Config, loc, "a configuration");
                }
                INTERFACE_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Interfaces, loc, "an interface declaration");
                }
                PACKAGE_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Packages, loc, "a package declaration");
                }
                PROGRAM_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Programs, loc, "a program block");
                }
                CLASS_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Classes, loc, "a class declaration");
                }
                CHECKER_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Checkers, loc, "a checker declaration");
                }
                MODULE_ITEM => self.unit_item(Item::from_node(node)),
                _ => {}
            }
        }
    }

    /// A module: a definition with the ports and the parameters its header
    /// lists.
    fn add_module(&mut self, node: SyntaxNode) {
        let module = ModuleDecl::from_syntax(node.clone());
        let Some(name) = module.name() else {
            return;
        };
        let name_loc = self.name_loc(&node);
        if self.defs.contains_key(name) {
            let previous = self
                .defs
                .get(name)
                .and_then(|def| self.design().def(*def).loc);
            let mut diagnostic = Diagnostic::error(
                Code::Definition,
                name_loc,
                format!("the module `{name}` is defined twice"),
            );
            if let Some(previous) = previous {
                diagnostic = diagnostic.with_note(previous, "it was defined here".to_owned());
            }
            self.report(diagnostic);
            return;
        }
        let ports = self.header_ports(&module);
        let params = self.header_params(&module);
        let kind = match module.keyword() {
            Some("macromodule") => DefKind::Macromodule,
            _ => DefKind::Module,
        };
        let def = self.builder.add_def(Def {
            name: name.to_owned(),
            kind,
            loc: Some(self.loc(&node)),
            ports,
            params,
        });
        self.defs.insert(name.to_owned(), def);
        self.modules.push(Some(module));
    }

    /// A user-defined primitive: a definition to instantiate, whose body
    /// is reported (IEEE 1364-2005 clause 8).
    fn add_primitive(&mut self, node: SyntaxNode) {
        let loc = self.loc(&node);
        let name = node.descendant_text(NAME).unwrap_or_default();
        let def = self.builder.add_def(Def {
            name: name.to_owned(),
            kind: DefKind::Udp,
            loc: Some(loc),
            ports: Vec::new(),
            params: Vec::new(),
        });
        self.defs.insert(name.to_owned(), def);
        self.modules.push(None);
        self.unsupported(
            Section::Udps,
            loc,
            &format!("the user-defined primitive `{name}`"),
        );
    }

    /// The ports a module's header lists, in order. A port of a list of
    /// port declarations has its direction there; a port of a list of
    /// names has the direction its declaration in the body gives it.
    fn header_ports(&mut self, module: &ModuleDecl) -> Vec<Port> {
        let mut ports: Vec<Port> = Vec::new();
        let Some(list) = module.header().and_then(|header| header.ports()) else {
            return ports;
        };
        let nodes: Vec<SyntaxNode> = list.ports().collect();
        // A header of port declarations may list several names for one
        // declaration, `input a, b`. Read as Verilog-2005, the parser
        // gives the second a node of its own, which takes the direction of
        // the declaration before it.
        let ansi = nodes.iter().any(|node| node.kind() == PORT_DECL);
        let mut direction = Some(Direction::Inout);
        for node in nodes {
            match node.kind() {
                PORT_DECL => {
                    let decl = ast::PortDecl::from_syntax(node.clone());
                    // An interface port has no direction; elaboration
                    // reports it (IEEE 1800 clause 25).
                    if interface_port(&decl) {
                        continue;
                    }
                    direction = decl.direction().and_then(direction_of).or(direction);
                    for item in decl.names() {
                        let Some(name) = item.name() else {
                            continue;
                        };
                        ports.push(Port {
                            name: name.to_owned(),
                            direction,
                            loc: self.name_loc(item.syntax()),
                        });
                    }
                }
                PORT if ansi => {
                    let path = node.child_node(PATH_EXPR);
                    let name = path
                        .as_ref()
                        .and_then(|path| path.child_text(PATH_NAME))
                        .unwrap_or_default()
                        .to_owned();
                    let loc = path.map_or_else(|| self.loc(&node), |path| self.loc(&path));
                    ports.push(Port {
                        name,
                        direction,
                        loc,
                    });
                }
                PORT if node.children_with_tokens().any(|part| part.kind() == DOT) => {
                    // `.external(internal)` names the port apart from the
                    // object it binds; the binding is not kept, so the
                    // design is incomplete (IEEE 1364-2005 §12.3.2).
                    let loc = self.loc(&node);
                    let name = node
                        .descendant_tokens()
                        .find(|token| matches!(token.kind(), IDENT | ESCAPED_IDENT))
                        .map(|token| token.text().to_owned())
                        .unwrap_or_default();
                    self.unsupported(
                        Section::Ports,
                        loc,
                        &format!("the port `.{name}( ... )` with a name apart from its object"),
                    );
                    ports.push(Port {
                        name,
                        direction: None,
                        loc,
                    });
                }
                PORT => {
                    // A name, or a concatenation of names that has no
                    // name of its own.
                    // A name, or a concatenation of names that are ports of
                    // their own; elaboration reports the concatenation.
                    let names: Vec<SyntaxNode> = node
                        .descendants()
                        .filter(|found| found.kind() == PATH_NAME)
                        .collect();
                    if names.is_empty() {
                        continue;
                    }
                    // `bus[1]` binds one bit of `bus`; the design keeps only
                    // the name, so the select is reported (IEEE 1364-2005
                    // §12.3.2).
                    if node
                        .descendant_tokens()
                        .any(|token| token.kind() == LBRACKET)
                    {
                        let loc = self.loc(&node);
                        self.unsupported(
                            Section::Ports,
                            loc,
                            "a bit or part select in a port of the header",
                        );
                    }
                    for name in names {
                        let name = name.first_token_text().unwrap_or_default().to_owned();
                        ports.push(Port {
                            name,
                            direction: None,
                            loc: self.loc(&node),
                        });
                    }
                }
                _ => {}
            }
        }
        for item in module.items() {
            let Item::Port(decl) = item else {
                continue;
            };
            let Some(found) = decl.direction().and_then(direction_of) else {
                continue;
            };
            for item in decl.names() {
                let Some(name) = item.name() else {
                    continue;
                };
                if let Some(port) = ports.iter_mut().find(|port| port.name == name) {
                    port.direction = Some(found);
                }
            }
        }
        ports
    }

    /// The parameters a module header's `#( ... )` lists, in order.
    fn header_params(&self, module: &ModuleDecl) -> Vec<Param> {
        let Some(decl) = module.header().and_then(|header| header.params()) else {
            return Vec::new();
        };
        decl.assignments()
            .filter_map(|assign| {
                let name = assign.name()?.to_owned();
                let loc = self.name_loc(assign.syntax());
                Some(Param { name, loc })
            })
            .collect()
    }

    /// An item of the compilation unit, outside every description. A time
    /// unit it declares holds for the modules that declare none (IEEE
    /// 1800 §3.14.2).
    fn unit_item(&mut self, item: Item) {
        let loc = self.loc(item.syntax());
        match item {
            Item::Timeunit(decl) => {
                self.unit_time_scale = self.apply_time_decl(self.unit_time_scale, &decl)
            }
            Item::Error(_) => {}
            _ => self.unread_item(item, loc),
        }
    }

    fn apply_time_decl(
        &mut self,
        fallback: Option<TimeScale>,
        decl: &TimeunitDecl,
    ) -> Option<TimeScale> {
        let mut read = |text: &str| {
            let scale = Scale::parse(text);
            if scale.is_none() {
                self.error(
                    Code::TimeScale,
                    self.word_loc(decl.syntax()),
                    format!("`{text}` does not read as a time unit"),
                );
            }
            scale
        };
        let Some(first) = read(decl.unit().unwrap_or_default()) else {
            return fallback;
        };
        let mut scale = fallback.unwrap_or(TimeScale {
            unit: first,
            precision: first,
        });
        if decl.keyword() == Some("timeunit") {
            scale.unit = first;
            if let Some(text) = decl.precision() {
                let Some(precision) = read(text) else {
                    return fallback;
                };
                scale.precision = precision;
            }
        } else {
            scale.precision = first;
        }
        Some(scale)
    }

    // ---- the instance tree ----------------------------------------------

    /// Elaborates a top instance for every top module.
    fn elaborate_roots(&mut self) {
        let modules: Vec<DefId> = self
            .design()
            .defs()
            .iter()
            .enumerate()
            .filter(|(_, def)| matches!(def.kind, DefKind::Module | DefKind::Macromodule))
            .map(|(index, _)| DefId::from(index as u32))
            .collect();
        let whole = Loc::new(self.unit, 0, 0);
        if modules.is_empty() {
            self.report(Diagnostic::error(
                Code::Definition,
                None,
                "the design declares no module".to_owned(),
            ));
            return;
        }
        let roots: Vec<DefId> = match &self.options.top {
            Some(top) => match self
                .defs
                .get(top)
                .copied()
                .filter(|def| modules.contains(def))
            {
                Some(def) => vec![def],
                None => {
                    self.report(Diagnostic::error(
                        Code::Definition,
                        None,
                        format!("the design declares no module `{top}`"),
                    ));
                    return;
                }
            },
            None => {
                let instantiated: Vec<String> = self
                    .modules
                    .iter()
                    .flatten()
                    .flat_map(|module| module.syntax().descendants())
                    .filter(|node| node.kind() == INSTANTIATION)
                    .filter(|node| !ast::Instantiation::from_syntax(node.clone()).is_gate())
                    .filter_map(|node| node.first_token_text().map(str::to_owned))
                    .collect();
                modules
                    .into_iter()
                    .filter(|def| !instantiated.contains(&self.design().def(*def).name))
                    .collect()
            }
        };
        if roots.is_empty() {
            self.report(Diagnostic::error(
                Code::Definition,
                None,
                "every module is instantiated, so the design has no top-level module".to_owned(),
            ));
            return;
        }
        for def in roots {
            let (name, loc) = {
                let found = self.design().def(def);
                let name = self.modules[def.index()]
                    .as_ref()
                    .and_then(|module| module.header())
                    .and_then(|header| header.syntax().child_node(NAME));
                (
                    found.name.clone(),
                    name.map_or(found.loc.unwrap_or(whole), |name| self.loc(&name)),
                )
            };
            let root = self.instantiate(
                def,
                Site {
                    name,
                    parent: None,
                    loc,
                    connections: Vec::new(),
                    params: Vec::new(),
                },
                &mut Vec::new(),
            );
            if let Some(root) = root {
                self.builder.add_root(root);
            }
        }
    }

    /// Elaborates one instance of a module: its scope, its objects and
    /// its processes.
    fn instantiate(
        &mut self,
        def: DefId,
        site: Site,
        stack: &mut Vec<DefId>,
    ) -> Option<InstanceId> {
        let Site {
            name,
            parent,
            loc,
            connections,
            params,
        } = site;
        if stack.contains(&def) {
            let module = self.design().def(def).name.clone();
            self.error(
                Code::Recursion,
                loc,
                format!("the module `{module}` instantiates itself"),
            );
            return None;
        }
        stack.push(def);
        let instance = self.builder.add_instance(Instance {
            def,
            name: name.clone(),
            parent,
            children: Vec::new(),
            scope: None,
            processes: Vec::new(),
            connections,
            params,
            time_scale: None,
            loc,
        });
        let module = self.modules[def.index()].clone();
        let Some(module) = module else {
            stack.pop();
            return None;
        };
        let scope = self.builder.add_scope(Scope {
            name: name.to_owned(),
            parent: None,
            instance,
            objects: Vec::new(),
            loc,
        });
        self.builder.set_scope(instance, scope);
        let scale = self.time_scale_of(&module);
        self.builder.set_time_scale(instance, scale);
        let ctx = Ctx { instance, scope };
        self.declare_header(ctx, &module);
        for item in module.items() {
            self.declare_item(ctx, def, item);
        }
        self.finish_ports(ctx, def);
        if let Some(params) = module.header().and_then(|header| header.params()) {
            self.param_defaults(ctx, params.syntax());
        }
        for item in module.items() {
            self.elaborate_item(ctx, item, stack);
        }
        stack.pop();
        Some(instance)
    }

    /// The time scale a module's delays are read in: what `` `timescale ``
    /// and the compilation unit give, with the module's own `timeunit`
    /// and `timeprecision` over them (IEEE 1364-2005 clause 19; IEEE 1800
    /// §3.14.2).
    fn time_scale_of(&mut self, module: &ModuleDecl) -> Option<TimeScale> {
        let start = module.syntax().text_range().start.as_u32();
        let mut scale = self
            .directives_at(start)
            .time_scale
            .or(self.unit_time_scale);
        for decl in module.timeunits() {
            scale = self.apply_time_decl(scale, &decl);
        }
        scale.map(|scale| {
            if scale.precision.femtoseconds() > scale.unit.femtoseconds() {
                TimeScale {
                    unit: scale.unit,
                    precision: scale.unit,
                }
            } else {
                scale
            }
        })
    }

    // ---- names ----------------------------------------------------------

    /// The object a scope, or one that encloses it, declares under a
    /// name.
    pub(crate) fn lookup(&self, ctx: Ctx, name: &str) -> Option<ObjectId> {
        let mut scope = Some(ctx.scope);
        while let Some(current) = scope {
            if let Some(found) = self.design().lookup(current, name) {
                return Some(found);
            }
            scope = self.design().scope(current).parent;
        }
        None
    }

    /// Whether a bare name denotes a module scope in the instance hierarchy.
    fn is_module_scope(&self, ctx: Ctx, name: &str) -> bool {
        let ancestors =
            std::iter::successors(Some(ctx.instance), |id| self.design().instance(*id).parent);
        for id in ancestors {
            let instance = self.design().instance(id);
            if instance.name == name || self.design().def(instance.def).name == name {
                return true;
            }
            // A child can be declared after the expression that names it.
            // Read the declarations even if those instances are not built yet.
            let Some(module) = &self.modules[instance.def.index()] else {
                continue;
            };
            let child_matches = module
                .items()
                .filter_map(|item| match item {
                    Item::Instantiation(inst) => Some(inst),
                    _ => None,
                })
                .filter(|inst| {
                    inst.target()
                        .and_then(|target| self.defs.get(target))
                        .is_some_and(|def| self.modules[def.index()].is_some())
                })
                .flat_map(|inst| inst.instances())
                .any(|child| child.name() == Some(name));
            if child_matches {
                return true;
            }
        }
        false
    }

    /// Resolves a name, or reports that nothing declares it.
    pub(crate) fn resolve(&mut self, ctx: Ctx, name: &str, loc: Loc) -> Option<ObjectId> {
        self.lookup(ctx, name).or_else(|| {
            self.error(Code::Undeclared, loc, format!("nothing declares `{name}`"));
            None
        })
    }

    /// Declares an object, or reports a name declared twice and keeps the
    /// first.
    pub(crate) fn declare(&mut self, object: Object) -> Option<ObjectId> {
        let (scope, loc, name) = (object.scope, object.loc, object.name.clone());
        if let Some(previous) = self.design().lookup(scope, &name) {
            let previous = self.design().object(previous).loc;
            self.report(
                Diagnostic::error(
                    Code::Duplicate,
                    loc,
                    format!("`{name}` is declared twice in one scope"),
                )
                .with_note(previous, "it was declared here".to_owned()),
            );
            return None;
        }
        Some(self.builder.add_object(object))
    }

    /// The object an undeclared name stands for in a port connection or
    /// on the left of a continuous assignment: an implicit net (IEEE
    /// 1364-2005 clause 3; IEEE 1800 §6.10).
    fn implicit_net(&mut self, ctx: Ctx, name: &str, loc: Loc) -> Option<ObjectId> {
        let Some(net) = self.directives_at(loc.start).default_nettype else {
            self.error(
                Code::Undeclared,
                loc,
                format!(
                    "`{name}` is not declared, and `default_nettype none` forbids an implicit net"
                ),
            );
            return None;
        };
        let ty = self.builder.add_type(Type::logic(Vec::new(), false));
        self.declare(Object {
            name: name.to_owned(),
            scope: ctx.scope,
            kind: ObjKind::Net(net),
            ty,
            port: None,
            implicit: true,
            net: None,
            loc,
        })
    }

    /// A scalar of an element.
    pub(crate) fn scalar(&mut self, element: Element) -> TypeId {
        self.builder.add_type(Type::of(element))
    }

    /// The expression on the left of an assignment or in a port
    /// connection. A simple name nothing declares there is an implicit
    /// net.
    pub(crate) fn lvalue(&mut self, ctx: Ctx, node: &SyntaxNode, implicit: bool) -> ExprId {
        let loc = self.loc(node);
        let simple = expr::simple_name(node);
        if implicit && simple.is_some_and(|name| self.lookup(ctx, name).is_none()) {
            let name = simple.unwrap_or_default();
            return match self.implicit_net(ctx, name, loc) {
                Some(object) => self.builder.add_expr(crate::design::Expr {
                    kind: ExprKind::Ref(object),
                    loc,
                }),
                None => self.unread_expr(loc),
            };
        }
        self.lower_expr(ctx, node)
    }

    /// Whether an expression can take a value: a name, a select of one,
    /// or a concatenation of those.
    pub(crate) fn is_lvalue(&self, expr: ExprId) -> bool {
        match &self.design().expr(expr).kind {
            ExprKind::Ref(_) => true,
            ExprKind::Select { base, .. } => {
                matches!(self.design().expr(*base).kind, ExprKind::Ref(_))
            }
            ExprKind::Concat(parts) => parts.iter().all(|part| self.is_lvalue(*part)),
            _ => false,
        }
    }

    // ---- items ----------------------------------------------------------

    /// The first pass over an instance's body: what it declares.
    fn declare_item(&mut self, ctx: Ctx, def: DefId, item: Item) {
        match item {
            Item::Param(node) => self.declare_params(ctx, node.syntax()),
            Item::Net(node) => self.declare_net(ctx, def, node.syntax()),
            Item::Var(node) => self.declare_var(ctx, def, node.syntax()),
            Item::Event(node) => self.declare_event(ctx, def, &node),
            Item::Port(node) => self.record_port(ctx, def, node.syntax()),
            _ => {}
        }
    }

    /// The second pass over an instance's body: its processes and its
    /// child instances.
    fn elaborate_item(&mut self, ctx: Ctx, item: Item, stack: &mut Vec<DefId>) {
        let loc = self.loc(item.syntax());
        match item {
            Item::Assign(node) => self.continuous_assign(ctx, node.syntax()),
            Item::Instantiation(node) => self.instantiation(ctx, node.syntax(), stack),
            Item::Process(node) => self.process(ctx, node),
            Item::Net(node) => self.declaration_assignments(ctx, node.syntax(), false),
            Item::Var(node) => self.declaration_assignments(ctx, node.syntax(), true),
            Item::Param(node) => self.param_defaults(ctx, node.syntax()),
            Item::Port(_) | Item::Event(_) | Item::Timeunit(_) => {}
            Item::Defparam(_) => self.unsupported(Section::Parameters, loc, "a defparam"),
            Item::Function(_) => {
                self.unsupported(Section::TasksFunctions, loc, "a function declaration")
            }
            Item::Task(_) => self.unsupported(Section::TasksFunctions, loc, "a task declaration"),
            Item::Generate(_) | Item::GenerateConstruct(_) => {
                self.unsupported(Section::Generate, loc, "a generate construct")
            }
            Item::Genvar(_) => self.unsupported(Section::Generate, loc, "a genvar declaration"),
            Item::Specify(_) => self.unsupported(Section::Specify, loc, "a specify block"),
            Item::Specparam(_) => {
                self.unsupported(Section::Specify, loc, "a specparam declaration")
            }
            Item::Macro(_) => {
                self.unsupported(Section::Macros, loc, "a text macro left unexpanded")
            }
            Item::Error(_) => {}
            _ => self.unread_item(item, loc),
        }
    }

    /// An item elaboration does not read, under its section.
    fn unread_item(&mut self, item: Item, loc: Loc) {
        let (section, what) = match item {
            Item::Typedef(_) => (Section::AggregateTypes, "a typedef"),
            Item::Import(_) => (Section::Packages, "an import declaration"),
            Item::Export(_) => (Section::Packages, "an export declaration"),
            Item::Nettype(_) => (Section::Nets, "a nettype declaration"),
            Item::Let(_) => (Section::SvExpressions, "a let declaration"),
            Item::Bind(_) => (Section::Bind, "a bind directive"),
            Item::Class(_) => (Section::Classes, "a class declaration"),
            Item::Clocking(_) => (Section::Clocking, "a clocking declaration"),
            Item::DefaultDisable(_) => (Section::Assertions, "a default disable iff declaration"),
            Item::Property(_) => (Section::Assertions, "a property declaration"),
            Item::Sequence(_) => (Section::Assertions, "a sequence declaration"),
            Item::Constraint(_) => (Section::Constraints, "a constraint declaration"),
            Item::Covergroup(_) => (Section::Coverage, "a covergroup declaration"),
            Item::Checker(_) => (Section::Checkers, "a checker declaration"),
            Item::Assertion(_) => (Section::Assertions, "an assertion"),
            Item::Dpi(_) => (Section::Dpi, "a direct programming interface declaration"),
            Item::Modport(_) => (Section::Interfaces, "a modport declaration"),
            _ => (Section::SvExpressions, "an item of IEEE 1800"),
        };
        self.unsupported(section, loc, what);
    }
}

/// Every gate and switch type of the language.
const GATES: [GateKind; 26] = [
    GateKind::And,
    GateKind::Nand,
    GateKind::Or,
    GateKind::Nor,
    GateKind::Xor,
    GateKind::Xnor,
    GateKind::Buf,
    GateKind::Not,
    GateKind::Bufif0,
    GateKind::Bufif1,
    GateKind::Notif0,
    GateKind::Notif1,
    GateKind::Nmos,
    GateKind::Pmos,
    GateKind::Cmos,
    GateKind::Rnmos,
    GateKind::Rpmos,
    GateKind::Rcmos,
    GateKind::Tran,
    GateKind::Tranif0,
    GateKind::Tranif1,
    GateKind::Rtran,
    GateKind::Rtranif0,
    GateKind::Rtranif1,
    GateKind::Pullup,
    GateKind::Pulldown,
];

/// Interface ports name an interface or modport before the declaration item.
fn interface_port(decl: &ast::PortDecl) -> bool {
    let node = decl.syntax();
    decl.direction().is_none()
        && (node.first_token_text() == Some("interface")
            || node.child_node(NAME).is_some()
            || node
                .child_node(DATA_TYPE)
                .is_some_and(|ty| ty.child_node(PATH_EXPR).is_some()))
}

/// A direction keyword.
pub(crate) fn direction_of(word: &str) -> Option<Direction> {
    match word {
        "input" => Some(Direction::Input),
        "output" => Some(Direction::Output),
        "inout" => Some(Direction::Inout),
        "ref" => Some(Direction::Ref),
        _ => None,
    }
}

/// A net type keyword.
pub(crate) fn net_type(word: &str) -> Option<NetType> {
    Some(match word {
        "wire" => NetType::Wire,
        "tri" => NetType::Tri,
        "tri0" => NetType::Tri0,
        "tri1" => NetType::Tri1,
        "wand" => NetType::Wand,
        "wor" => NetType::Wor,
        "triand" => NetType::Triand,
        "trior" => NetType::Trior,
        "supply0" => NetType::Supply0,
        "supply1" => NetType::Supply1,
        "trireg" => NetType::Trireg,
        "uwire" => NetType::Uwire,
        "interconnect" => NetType::Interconnect,
        _ => return None,
    })
}

/// An element its keyword names.
pub(crate) fn element_of(kind: SyntaxKind) -> Option<Element> {
    Some(match kind {
        KW_reg | KW_logic => Element::Logic,
        KW_bit => Element::Bit,
        KW_integer => Element::Integer,
        KW_time => Element::Time,
        KW_byte => Element::Byte,
        KW_shortint => Element::ShortInt,
        KW_int => Element::Int,
        KW_longint => Element::LongInt,
        KW_real => Element::Real,
        KW_shortreal => Element::ShortReal,
        KW_realtime => Element::RealTime,
        KW_string => Element::String,
        _ => return None,
    })
}

/// The directive text without its `//` and `/* */` comments, each of which
/// reads as a space (IEEE 1364-2005 §3.2).
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('/') {
        let after = &rest[at + 1..];
        if after.starts_with('/') {
            out.push_str(&rest[..at]);
            rest = after.find('\n').map_or("", |end| &after[end..]);
        } else if let Some(body) = after.strip_prefix('*') {
            out.push_str(&rest[..at]);
            out.push(' ');
            rest = body.find("*/").map_or("", |end| &body[end + 2..]);
        } else {
            out.push_str(&rest[..=at]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The scales a `` `timescale `` directive names: the unit, and the
/// precision when it gives one.
pub(crate) fn parse_time_scale(text: &str) -> Option<TimeScale> {
    let (unit, precision) = match text.split_once('/') {
        Some((unit, precision)) => (unit, Some(precision)),
        None => (text, None),
    };
    let unit = Scale::parse(unit)?;
    let precision = precision.map_or(Some(unit), Scale::parse)?;
    Some(TimeScale { unit, precision })
}
