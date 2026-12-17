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
                    self.children.entry(range).or_default().collect(plan, id);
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
        let bodies = self.generated_bodies(&defaults);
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

    /// Project elaborated generate scopes onto the static declarations used by
    /// name resolution. Repeated iterations and instance-array elements share
    /// a declaration, while separate instantiations keep their own overrides.
    fn generated_bodies(&self, roots: &BTreeSet<ElementId>) -> BTreeMap<ElementId, ActiveBody> {
        if self.generate_sources.is_empty() || roots.is_empty() {
            return BTreeMap::new();
        }
        let files = self
            .files
            .iter()
            .map(|file| elab::SourceFile::new(&file.name, file.parse.clone()))
            .collect();
        let plan = plan::Plan::collect(files);
        let elements: BTreeMap<_, _> = roots
            .iter()
            .map(|&id| (self.elements[id].name.as_str(), id))
            .collect();
        let definitions = plan
            .definitions
            .iter()
            .enumerate()
            .filter_map(|(id, def)| {
                elements
                    .contains_key(def.name.strip_prefix('\\').unwrap_or(&def.name))
                    .then_some(id)
            })
            .collect::<Vec<_>>();
        let plan = plan.resolve_roots(&definitions);
        let mut bodies = BTreeMap::new();
        for &root in &plan.roots {
            let name = &plan.scopes[root].name;
            let element = elements[name.strip_prefix('\\').unwrap_or(name)];
            let mut body = ActiveBody::default();
            body.collect(&plan, root);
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
