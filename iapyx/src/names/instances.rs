//! The static instance tree: instance sites for upward name lookup (IEEE
//! 1800 §23.8 and clause 27), and the instances the `bind` directives place
//! in it (§23.11).
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use iapyx_syntax::SyntaxKind::{DECL_ITEM, INSTANTIATION, PATH_EXPR};

use super::build::{BindForm, Builder};
use super::resolve::ImplicitNetRules;
use super::{
    path, ElementId, ElementKind, Instance, InstanceId, ScopeId, ScopeKind, SymbolId, SymbolKind,
    TextRange, ROOT,
};
use crate::elab::{self, plan};

/// Source ranges here belong to a single definition. Two alternatives may
/// have the same label but have different source ranges.
#[derive(Default)]
pub(super) struct ActiveBody {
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
    pub(super) fn generate_activity(&self, kind: ScopeKind, source: TextRange) -> Option<bool> {
        if self.blocks.contains_key(&(kind, source)) {
            Some(true)
        } else if self
            .incomplete_generates
            .iter()
            .any(|range| range.contains_range(source))
        {
            None
        } else {
            Some(false)
        }
    }

    pub(super) fn child_at(&self, source: TextRange) -> Option<&Self> {
        self.children.get(&source)
    }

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
#[derive(Clone)]
pub(super) struct Declaration {
    pub(super) symbol: Option<SymbolId>,
    pub(super) scope: ScopeId,
    pub(super) name: String,
    pub(super) array: bool,
}

impl Builder {
    /// The static instance tree under `$root`: every module, interface and
    /// program nothing else instantiates is a top-level instance, and each
    /// instance contains an instance per instantiation its element writes.
    pub(super) fn build_instances(&mut self, nets: &ImplicitNetRules) {
        // An element a `bind` directive instantiates is instantiated too
        // (§23.11), though its instances are placed once the tree stands.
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
            .chain(self.elements_a_bind_instantiates())
            .collect();
        self.instantiate_implicit_children(&instantiated);
        // Nested declarations have instances only inside the enclosing
        // body (IEEE 1800 §23.4, §24.3, §25.3).
        let roots: Vec<_> = (0..self.elements.len())
            .filter(|id| {
                self.elements[*id].kind.is_instantiated()
                    && !instantiated.contains(id)
                    && !self.is_nested(*id)
            })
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
        // The instances the `bind` directives declare go into the instances
        // their targets name, which exist from here on (§23.11).
        self.place_bound_instances(&bodies, nets);
        self.order_instances();
        self.read_bound_instances();
    }

    /// A portless nested module or program with no explicit instantiation
    /// always denotes its implicit instance (§23.4, §24.3), even in bodies the
    /// plan does not elaborate. If there is an instantiation, its generate
    /// branch can be inactive. Keep the declaration in that case and
    /// decide for each parent in `instantiate`.
    fn instantiate_implicit_children(&mut self, instantiated: &BTreeSet<ElementId>) {
        for symbol in &mut self.symbols {
            let SymbolKind::Element(element) = symbol.kind else {
                continue;
            };
            let declared = &self.elements[element];
            if matches!(
                declared.kind,
                ElementKind::Module | ElementKind::Macromodule | ElementKind::Program
            ) && self.scopes[declared.scope].parent != Some(self.unit)
                && declared.port_order.is_empty()
                && !instantiated.contains(&element)
            {
                symbol.kind = SymbolKind::Instance {
                    target: Some(element),
                    gate: false,
                };
            }
        }
    }

    /// The elements the `bind` directives that are read instantiate (IEEE
    /// 1800 §23.11), so that none of them is a top-level instance.
    fn elements_a_bind_instantiates(&self) -> impl Iterator<Item = ElementId> + '_ {
        self.binds
            .iter()
            .filter(|bind| {
                self.bind_allowed_in(bind.scope) && !matches!(bind.form, BindForm::Rejected)
            })
            .filter_map(|bind| {
                let named = bind
                    .node
                    .child_node(INSTANTIATION)
                    .and_then(|instantiation| instantiation.child_node(PATH_EXPR))
                    .map(|node| path::parse(&node).text())?;
                let SymbolKind::Element(element) =
                    self.symbols[*self.definitions.get(&named)?].kind
                else {
                    return None;
                };
                self.elements[element]
                    .kind
                    .is_instantiated()
                    .then_some(element)
            })
    }

    /// The elaboration plan of the design, elaborated from the elements
    /// nothing instantiates. Name resolution reads it for what only
    /// elaboration knows: which generate scopes are active in each instance
    /// (IEEE 1800 clause 27), and the value of a constant expression written
    /// in a scope, which the dimensions of an array of interface ports and
    /// of the array connected to it are (§23.3.3.5), and which the index of
    /// an instance array or of a loop generate block in a hierarchical name
    /// is (§23.6). A module parameter can also supply an argument to a
    /// class specialization (§8.25) or the type returned by a function (§13.4.1).
    fn elaborated(&self, roots: &BTreeSet<ElementId>) -> Option<plan::Plan> {
        if roots.is_empty()
            || (self.generate_sources.is_empty()
                && !self.declares_interface_port_arrays()
                && !self.declares_instance_arrays()
                && self.modules_with_type_parameters.is_empty()
                && !self.has_module_and_class_parameters())
        {
            return None;
        }
        let files = self
            .files
            .iter()
            .take(self.std_file().unwrap_or(self.files.len()))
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

    fn has_module_and_class_parameters(&self) -> bool {
        let mut class = false;
        let mut instance = false;
        for parameter in &self.symbols {
            if matches!(
                parameter.kind,
                SymbolKind::Param { local: false } | SymbolKind::TypeParam { local: false }
            ) {
                match self.scopes[parameter.scope].kind {
                    ScopeKind::Class => class = true,
                    ScopeKind::Module | ScopeKind::Interface | ScopeKind::Program => {
                        instance = true
                    }
                    _ => {}
                }
                if class && instance {
                    return true;
                }
            }
        }
        false
    }

    /// Whether an element declares an array of interface ports, whose
    /// dimensions are compared with those of each array connected to it
    /// (IEEE 1800 §23.3.3.5).
    fn declares_interface_port_arrays(&self) -> bool {
        self.symbols.iter().enumerate().any(|(id, symbol)| {
            matches!(symbol.kind, SymbolKind::InterfacePort { .. }) && self.hierarchy_rank(id) > 0
        })
    }

    /// Whether an element declares an array of instances, an index of which
    /// a hierarchical name selects (IEEE 1800 §23.6).
    fn declares_instance_arrays(&self) -> bool {
        self.symbols.iter().enumerate().any(|(id, symbol)| {
            matches!(symbol.kind, SymbolKind::Instance { gate: false, .. })
                && self.hierarchy_rank(id) > 0
        })
    }

    /// The top-level element the plan elaborates under this name.
    fn root_named(&self, roots: &BTreeSet<ElementId>, name: &str) -> Option<ElementId> {
        roots
            .iter()
            .copied()
            .find(|&id| self.elements[id].name == name)
    }

    /// Plan roots named by a configuration with their own default parameters
    /// when the static tree has those definitions only below other instances.
    pub(super) fn default_bodies(
        &self,
        roots: &BTreeSet<ElementId>,
    ) -> BTreeMap<ElementId, ActiveBody> {
        self.elaborated(roots)
            .map(|plan| self.generated_bodies(&plan, roots))
            .unwrap_or_default()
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

    /// The static tree shares one declaration across the iterations or
    /// array elements that repeat it. Include an implicit child if any
    /// corresponding scope in the plan has one (§23.4, §24.3).
    fn has_implicit_child(&self, parent: InstanceId, name: &str) -> bool {
        self.plan.as_ref().is_some_and(|plan| {
            self.instance_scopes[parent]
                .iter()
                .any(|&scope| plan.scopes[scope].implicit_nested_instances.contains(name))
        })
    }

    pub(super) fn instantiate(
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
                let child = match decl.kind {
                    SymbolKind::Instance {
                        target: Some(child),
                        gate: false,
                    } => child,
                    SymbolKind::Element(child)
                        if self.is_nested(child) && self.has_implicit_child(id, &decl.name) =>
                    {
                        child
                    }
                    _ => continue,
                };
                // An instance a bind declares is placed by its directive
                // under the instances it is bound into, not by the element
                // it is written in (§23.11).
                if self.bound.contains_key(&symbol) {
                    continue;
                }
                let declaration = Declaration {
                    symbol: Some(symbol),
                    scope,
                    name: decl.name.clone(),
                    array: decl.array,
                };
                // A typed declarator, `bus b;`, becomes an instance during
                // type lookup, for which the plan has no child node.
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

    /// Puts the instances back in the order of the tree: `$root` first,
    /// each parent before its children, and the instances a scope declares
    /// in the order of their names. That is the order the tree is built in,
    /// which the instances a `bind` directive places under instances that
    /// were built before them would otherwise leave.
    fn order_instances(&mut self) {
        if self.bound.is_empty() {
            return;
        }
        let mut children: Vec<Vec<InstanceId>> = vec![Vec::new(); self.instances.len()];
        for (id, instance) in self.instances.iter().enumerate().skip(1) {
            if let Some(parent) = instance.parent {
                children[parent].push(id);
            }
        }
        for (parent, siblings) in children.iter_mut().enumerate() {
            if parent == ROOT {
                continue;
            }
            // index_scopes lists each element's scopes in ScopeId order.
            siblings.sort_by_key(|&id| {
                let instance = &self.instances[id];
                (instance.scope, instance.name.as_str())
            });
        }
        let mut order = Vec::with_capacity(self.instances.len());
        let mut stack = vec![ROOT];
        while let Some(id) = stack.pop() {
            order.push(id);
            stack.extend(children[id].iter().rev().copied());
        }
        let mut new = vec![ROOT; self.instances.len()];
        for (new_id, &old) in order.iter().enumerate() {
            new[old] = new_id;
        }
        let instances = std::mem::take(&mut self.instances);
        self.instances = order
            .iter()
            .map(|&old| {
                let mut instance = instances[old].clone();
                instance.parent = instance.parent.map(|parent| new[parent]);
                instance
            })
            .collect();
        let placed = std::mem::take(&mut self.instance_children);
        self.instance_children = placed
            .into_iter()
            .map(|((parent, symbol), id)| ((new[parent], symbol), new[id]))
            .collect();
        for sites in &mut self.sites_of {
            for site in sites.iter_mut() {
                *site = new[*site];
            }
            sites.sort_unstable();
        }
        let mut scopes: Vec<Option<_>> = std::mem::take(&mut self.instance_scopes)
            .into_iter()
            .map(Some)
            .collect();
        self.instance_scopes = order
            .iter()
            .map(|&old| scopes[old].take().expect("every instance has its scopes"))
            .collect();
        for name in self.bound.values_mut() {
            name.at = std::mem::take(&mut name.at)
                .into_iter()
                .map(|(parent, declaration)| (new[parent], declaration))
                .collect();
        }
    }
}
