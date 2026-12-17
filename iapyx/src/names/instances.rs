//! Instance sites for upward name lookup (IEEE 1800 §23.8 and clause 27).
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use iapyx_syntax::SyntaxKind::DECL_ITEM;

use super::build::Builder;
use super::{
    ElementId, Instance, InstanceId, ScopeId, ScopeKind, SymbolId, SymbolKind, TextRange, ROOT,
};
use crate::elab::{self, plan};

/// Source ranges here belong to a single definition. Two alternatives may
/// have the same label but have different source ranges.
#[derive(Default)]
struct ActiveBody {
    /// The scopes of the plan that elaborate the instance: one for each
    /// element of an instance array and for each iteration of a generate loop
    /// that repeats its declaration. The parameters of a scope give the
    /// constant expressions written in it their values (§23.3.3.5).
    scopes: Vec<plan::ScopeId>,
    blocks: HashMap<(ScopeKind, TextRange), String>,
    children: HashMap<TextRange, ActiveBody>,
    incomplete_generates: HashSet<TextRange>,
}

impl ActiveBody {
    fn collect(&mut self, plan: &plan::Plan, parent: plan::ScopeId) {
        self.incomplete_generates
            .extend(&plan.scopes[parent].incomplete_generates);
        for &id in &plan.scopes[parent].children {
            let scope = &plan.scopes[id];
            let Some(node) = &scope.node else { continue };
            let range = node.text_range();
            match scope.kind {
                plan::ScopeKind::Generate { construct, .. } => {
                    let kind = if construct == plan::GenerateConstruct::For {
                        ScopeKind::GenerateLoop
                    } else {
                        ScopeKind::GenerateBlock
                    };
                    self.blocks
                        .entry((kind, range))
                        .or_insert_with(|| scope.identifier().to_owned());
                    self.collect(plan, id);
                }
                plan::ScopeKind::Instance { .. } => {
                    let body = self.children.entry(range).or_default();
                    body.scopes.push(id);
                    body.collect(plan, id);
                }
                _ => {}
            }
        }
    }
}

/// What an instance is declared as.
struct Declaration {
    symbol: Option<SymbolId>,
    scope: ScopeId,
    name: String,
    array: bool,
}

impl Builder {
    /// The static instance tree under `$root`: every module, interface and
    /// program nothing else instantiates is a top-level instance, and each
    /// instance contains an instance per instantiation its element writes.
    pub(super) fn build_instances(&mut self) {
        let instantiated: BTreeSet<ElementId> = self
            .symbols
            .iter()
            .filter_map(|symbol| match symbol.kind {
                SymbolKind::Instance {
                    target: Some(element),
                    ..
                } => Some(element),
                _ => None,
            })
            .collect();
        let roots: Vec<_> = (0..self.elements.len())
            .filter(|id| self.elements[*id].kind.is_instantiated() && !instantiated.contains(id))
            .collect();
        // An interface written as a typed declarator (bus b;) has default
        // parameters. Its declaration becomes an instance during type lookup,
        // so the syntax-based hierarchy has no child node for it.
        let mut defaults: BTreeSet<_> = roots.iter().copied().collect();
        defaults.extend(self.symbols.iter().filter_map(|symbol| match symbol.kind {
            SymbolKind::Instance { target, .. } if symbol.node.kind() == DECL_ITEM => target,
            _ => None,
        }));
        let plan = self.elaborated(&defaults);
        let bodies = plan
            .as_ref()
            .map(|plan| self.generated_bodies(plan, &defaults))
            .unwrap_or_default();
        self.plan = plan;
        self.instance_scopes = vec![Vec::new()];
        self.sites_of = vec![Vec::new(); self.scopes.len()];
        for element in roots {
            let declaration = Declaration {
                symbol: None,
                scope: self.elements[element].scope,
                name: self.elements[element].name.clone(),
                array: false,
            };
            let mut path = Vec::new();
            self.instantiate(
                element,
                declaration,
                ROOT,
                &mut path,
                bodies.get(&element),
                &bodies,
            );
        }
    }

    /// The elaboration plan of the design, elaborated from the elements
    /// nothing instantiates. Name resolution reads it for what only
    /// elaboration knows: which generate scopes are active in each instance
    /// (IEEE 1800 clause 27), and the value of a constant expression written
    /// in a scope, which the dimensions of an array of interface ports and
    /// of the array connected to it are (§23.3.3.5). `None` when the design
    /// has neither a generate construct nor an interface array whose size is
    /// compared, and when no element is a top to elaborate from.
    fn elaborated(&self, roots: &BTreeSet<ElementId>) -> Option<plan::Plan> {
        if roots.is_empty()
            || (self.generate_sources.is_empty() && !self.compares_interface_array_sizes())
        {
            return None;
        }
        let files = self
            .files
            .iter()
            .map(|file| elab::SourceFile::new(&file.name, file.parse.clone()))
            .collect();
        let plan = plan::Plan::collect(files);
        let definitions: Vec<_> = plan
            .definitions
            .iter()
            .enumerate()
            .filter_map(|(id, definition)| self.root_named(roots, &definition.name).map(|_| id))
            .collect();
        Some(plan.resolve_roots(&definitions))
    }

    /// Whether the sizes of interface arrays are compared with those of what
    /// they connect to, which are the values of their dimension expressions
    /// (IEEE 1800 §23.3.3.5): an element declares an array of interface
    /// ports, or an element with an interface port is instantiated as an
    /// array, which takes one element or subarray of an interface array to
    /// each of its instances.
    fn compares_interface_array_sizes(&self) -> bool {
        self.symbols.iter().enumerate().any(|(id, symbol)| {
            if self.hierarchy_rank(id) == 0 {
                return false;
            }
            match symbol.kind {
                SymbolKind::InterfacePort { .. } => true,
                SymbolKind::Instance {
                    target: Some(element),
                    gate: false,
                } => self.scopes[self.elements[element].scope]
                    .symbols
                    .values()
                    .any(|&port| {
                        matches!(self.symbols[port].kind, SymbolKind::InterfacePort { .. })
                    }),
                _ => false,
            }
        })
    }

    /// The top-level element a definition of the plan elaborates: its name
    /// without the escape marker.
    fn root_named(&self, roots: &BTreeSet<ElementId>, name: &str) -> Option<ElementId> {
        let name = name.strip_prefix('\\').unwrap_or(name);
        roots
            .iter()
            .copied()
            .find(|&id| self.elements[id].name == name)
    }

    /// The active generate scopes of each top-level element's instance, and
    /// the plan scopes that elaborate each instance below it.
    fn generated_bodies(
        &self,
        plan: &plan::Plan,
        roots: &BTreeSet<ElementId>,
    ) -> BTreeMap<ElementId, ActiveBody> {
        let mut bodies = BTreeMap::new();
        for &root in &plan.roots {
            let Some(element) = self.root_named(roots, &plan.scopes[root].name) else {
                continue;
            };
            let mut body = ActiveBody {
                scopes: vec![root],
                ..ActiveBody::default()
            };
            body.collect(plan, root);
            bodies.insert(element, body);
        }
        bodies
    }

    fn instantiate(
        &mut self,
        element: ElementId,
        declaration: Declaration,
        parent: InstanceId,
        path: &mut Vec<ElementId>,
        body: Option<&ActiveBody>,
        defaults: &BTreeMap<ElementId, ActiveBody>,
    ) {
        // The declaration graph reports cycles once, even without a top.
        if path.contains(&element) {
            return;
        }
        if let Some(body) = body {
            for &range in &body.incomplete_generates {
                let diagnostic = super::Diagnostic {
                    file: self.elements[element].file,
                    range,
                    message: "cannot determine the active generate scopes for name lookup"
                        .to_owned(),
                };
                if !self.diagnostics.contains(&diagnostic) {
                    self.diagnostics.push(diagnostic);
                }
            }
        }
        let Declaration {
            symbol,
            scope,
            name,
            array,
        } = declaration;
        let id = self.instances.len();
        self.instances.push(Instance::new(
            name,
            symbol,
            Some(element),
            Some(parent),
            scope,
            array,
        ));
        // The scopes of the plan that elaborate this instance, one per
        // element of its array and per iteration of a loop that repeats its
        // declaration: each reads the constants written in the instance.
        self.instance_scopes
            .push(body.map_or_else(Vec::new, |body| body.scopes.clone()));
        if let Some(symbol) = symbol {
            self.instance_children.insert((parent, symbol), id);
        }
        path.push(element);
        let scopes = self.elements[element].scopes.clone();
        for scope in scopes {
            // Parents are allocated before their children. An absent generate
            // block excludes its nested lexical scopes as well as its instances.
            if scope != self.elements[element].scope
                && self.scopes[scope]
                    .parent
                    .is_some_and(|parent| self.sites_of[parent].last() != Some(&id))
            {
                continue;
            }
            if let (Some(body), Some(source)) = (body, self.generate_sources.get(&scope)) {
                let Some(name) = body.blocks.get(&(self.scopes[scope].kind, *source)) else {
                    continue;
                };
                if self.scopes[scope].name.is_none() {
                    self.generate_names
                        .entry(scope)
                        .or_insert_with(|| name.clone());
                }
            }
            self.sites_of[scope].push(id);
            let symbols: Vec<_> = self.scopes[scope].symbols.values().copied().collect();
            for symbol in symbols {
                let decl = &self.symbols[symbol];
                let SymbolKind::Instance {
                    target: Some(child),
                    gate: false,
                } = decl.kind
                else {
                    continue;
                };
                let declaration = Declaration {
                    symbol: Some(symbol),
                    scope,
                    name: decl.name.clone(),
                    array: decl.array,
                };
                let child_body = if decl.node.kind() == DECL_ITEM {
                    defaults.get(&child)
                } else {
                    body.and_then(|body| body.children.get(&decl.node.text_range()))
                };
                self.instantiate(child, declaration, id, path, child_body, defaults);
            }
        }
        path.pop();
    }
}
