//! Class member visibility and the implicit object of an instance-member
//! access depend on the selected specialization (§8.10, §8.18, §8.25). The method
//! body is resolved once. Its handles can be declared later or in another file.

use super::{
    lookup, path, Builder, ClassArgument, ClassBindings, ElementId, ScopeId, SymbolId, SymbolKind,
    TextRange, TypeName, TypeRef,
};
use crate::typing::{Binding, DataType, Diagnostics, Evaluator, Resolver};
use iapyx_syntax::ast::{AstNode, ParamAssign, TypedefDecl};
use iapyx_syntax::SyntaxKind::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

// Recursive qualifiers can produce an unbounded sequence of distinct classes.
// Independent uses and acyclic forwarding chains do not consume this budget.
const MAX_RECURSIVE_SPECIALIZATIONS: usize = 256;

pub(super) enum MemberPrefix {
    Class(ElementId, ClassBindings),
    Handles(Vec<SymbolId>, ClassBindings),
}

pub(in crate::names) struct ScopedMember {
    pub(super) range: TextRange,
    pub(super) receiver: ElementId,
    pub(super) qualifier: MemberPrefix,
    pub(super) visibility: Option<&'static str>,
    pub(super) symbol: SymbolId,
    pub(super) path: String,
}

impl Builder {
    pub(super) fn in_generic_class(&self, scope: ScopeId) -> bool {
        self.lexical_classes(scope)
            .any(|class| !self.class_parameters(class).is_empty())
    }

    fn lexical_classes(&self, scope: ScopeId) -> impl Iterator<Item = ElementId> + '_ {
        std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
            .filter(|&id| self.scopes[id].kind == super::ScopeKind::Class)
            .filter_map(|id| self.scopes[id].element)
    }

    pub(super) fn check_specialized_receivers(&mut self) {
        let members = std::mem::take(&mut self.scoped_members);
        if members.is_empty() {
            return;
        }
        let mut incomplete = BTreeSet::new();
        let specializations = self.receiver_specializations(&mut incomplete);
        for (at, member) in members {
            let owner = self.scopes[self.symbols[member.symbol].scope]
                .element
                .unwrap();
            let mismatch = |object: &[(SymbolId, ClassArgument)]| {
                self.selected_specialization(&member.qualifier, object)
                    .is_some_and(|requested| {
                        self.different_specializations(owner, object, &requested, 0)
                    })
            };
            let mismatch = if !self.in_generic_class(self.elements[member.receiver].scope) {
                self.instance_parameter_bindings(self.elements[member.receiver].scope)
                    .into_iter()
                    .any(|enclosing| {
                        mismatch(&self.specialization_bindings(member.receiver, &[], &enclosing))
                    })
            } else {
                specializations
                    .get(&member.receiver)
                    .is_some_and(|uses| uses.iter().any(|args| mismatch(args)))
            };
            if mismatch {
                incomplete.remove(&member.receiver);
                let name = &self.symbols[member.symbol].name;
                let class = &self.elements[owner].name;
                let path = member.path;
                let message = match member.visibility {
                    Some(visibility) => format!(
                        "`{name}` is `{visibility}` in the class `{class}`, and this access selects a different specialization ({path})"
                    ),
                    None => format!(
                        "the implicit object belongs to a different specialization of class `{class}` than the one selected for `{name}` ({path})"
                    ),
                };
                self.error(at.file, member.range, message);
            }
        }
        for class in incomplete {
            let declaration = &self.elements[class];
            self.error(declaration.file, declaration.node.text_range(), format!(
                "cannot finish checking member access in class `{}`: recursive class references exceed {MAX_RECURSIVE_SPECIALIZATIONS} distinct specializations",
                declaration.name
            ));
        }
    }

    /// Start with class uses outside generic classes. A use inside a generic
    /// class only becomes a receiver once the caller supplies its arguments.
    fn receiver_specializations(
        &self,
        incomplete: &mut BTreeSet<ElementId>,
    ) -> BTreeMap<ElementId, Vec<ClassBindings>> {
        let declarations = self
            .named_types
            .iter()
            .filter(|(id, _)| !matches!(self.symbols[**id].kind, SymbolKind::TypeParam { .. }))
            .map(|(&id, ty)| (self.symbols[id].scope, ty));
        let qualifiers = self
            .class_qualifiers
            .values()
            .map(|(scope, ty)| (*scope, ty));
        let mut roots: BTreeMap<ScopeId, Vec<&TypeRef>> = BTreeMap::new();
        let mut dependent: BTreeMap<ElementId, Vec<&TypeRef>> = BTreeMap::new();
        for (scope, ty) in declarations.chain(qualifiers) {
            if ty.symbol().is_none() {
                continue;
            }
            if let Some(caller) = self
                .lexical_classes(scope)
                .next()
                .filter(|_| self.in_generic_class(scope))
            {
                dependent.entry(caller).or_default().push(ty);
            } else {
                roots.entry(scope).or_default().push(ty);
            }
        }

        let mut pending = VecDeque::new();
        for (scope, uses) in roots {
            for enclosing in self.instance_parameter_bindings(scope) {
                for ty in &uses {
                    if let Some(receiver) = self.concrete_receiver(ty, &enclosing) {
                        pending.push_back((receiver, pending.len(), Vec::new()));
                    }
                }
            }
        }
        let mut found: BTreeMap<ElementId, Vec<ClassBindings>> = BTreeMap::new();
        let mut recursive_expansions = BTreeMap::new();
        while let Some(((class, bindings), root, callers)) = pending.pop_front() {
            // The inherited body sees the bindings supplied by 'extends'.
            let mut bases = BTreeSet::new();
            let mut current = Some(class);
            while let Some(caller) = current {
                if !bases.insert(caller) {
                    break;
                }
                let contexts = found.entry(caller).or_default();
                current = self.elements[caller].base;
                if contexts.contains(&bindings) {
                    continue;
                }
                contexts.push(bindings.clone());
                let Some(uses) = dependent.get(&caller) else {
                    continue;
                };
                // A recursive qualifier such as C#(P+1) can introduce an
                // unbounded set of receivers. Bound only recursive expansion,
                // so even a long chain of distinct forwarding classes is read.
                if callers.contains(&caller) {
                    let count = recursive_expansions.entry((root, caller)).or_insert(0);
                    if *count >= MAX_RECURSIVE_SPECIALIZATIONS {
                        incomplete.insert(caller);
                        continue;
                    }
                    *count += 1;
                }
                let mut path = callers.clone();
                path.push(caller);
                for ty in uses {
                    if let Some(receiver) = self.concrete_receiver(ty, &bindings) {
                        pending.push_back((receiver, root, path.clone()));
                    }
                }
            }
        }
        found
    }

    fn concrete_receiver(
        &self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> Option<(ElementId, ClassBindings)> {
        let (scope, args) = self.denoted(reference, enclosing)?;
        let class = self.scopes[scope].element?;
        Some((class, self.specialization_bindings(class, &args, enclosing)))
    }

    /// Module parameter overrides have already been evaluated by elaboration,
    /// including when an instance forwards a parameter of its own parent.
    fn instance_parameter_bindings(&self, scope: ScopeId) -> Vec<ClassBindings> {
        // A nonparameterized class declared in a module reads the enclosing
        // instance's parameters too. Its class body has no instance site.
        let scope = self
            .lexical_classes(scope)
            .last()
            .and_then(|class| self.scopes[self.elements[class].scope].parent)
            .unwrap_or(scope);
        let Some(plan) = &self.plan else {
            return vec![Vec::new()];
        };
        let Some(element) = self
            .element_of(scope)
            .filter(|&id| self.elements[id].kind.is_instantiated())
        else {
            return vec![Vec::new()];
        };
        let module = self.elements[element].scope;
        let generates: HashMap<_, _> =
            std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
                .take_while(|&id| id != module)
                .filter_map(|id| Some((*self.generate_sources.get(&id)?, id)))
                .collect();
        let mut contexts = Vec::new();
        for &site in self.sites(scope) {
            for id in self.plan_scopes_in(plan, site, scope) {
                let mut bindings = Vec::new();
                for (construct, name, value) in plan.enclosing_parameters(id) {
                    let lexical = match construct {
                        Some(range) => match generates.get(&range) {
                            Some(&scope) => scope,
                            None => continue,
                        },
                        None => module,
                    };
                    let Ok((symbol, _)) = lookup(&self.tables(), lexical, name, None) else {
                        continue;
                    };
                    let arg = match value {
                        Binding::Type(ty) => ClassArgument::Type(TypeRef {
                            name: TypeName::Resolved(Box::new(ty)),
                            arguments: Vec::new(),
                        }),
                        value => ClassArgument::Constant(value),
                    };
                    bindings.push((symbol, arg));
                }
                if !contexts.contains(&bindings) {
                    contexts.push(bindings);
                }
            }
        }
        contexts
    }

    /// Evaluate the qualifier in the accessing specialization. Each handle
    /// in `a.b.member` supplies the context for the next declared type.
    fn selected_specialization(
        &self,
        prefix: &MemberPrefix,
        object: &[(SymbolId, ClassArgument)],
    ) -> Option<ClassBindings> {
        match prefix {
            MemberPrefix::Class(class, arguments) => {
                Some(self.specialization_bindings(*class, arguments, object))
            }
            MemberPrefix::Handles(handles, arguments) => {
                let mut enclosing = self.substituted_bindings(arguments, object, 0);
                enclosing.extend_from_slice(object);
                for handle in handles {
                    let Some(reference) = self.named_types.get(handle) else {
                        // An inline aggregate's fields use its declaring context.
                        continue;
                    };
                    let (scope, args) = self.denoted(reference, &enclosing)?;
                    enclosing = match self.scopes[scope].element {
                        Some(class) => self.specialization_bindings(class, &args, &enclosing),
                        None => args,
                    };
                }
                Some(enclosing)
            }
        }
    }

    fn specialization_bindings(
        &self,
        class: ElementId,
        given: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> ClassBindings {
        let classes: Vec<_> = self.lexical_classes(self.elements[class].scope).collect();
        // Retain parameters captured by a class declared inside a module.
        let outer = classes
            .last()
            .and_then(|&outer| self.scopes[self.elements[outer].scope].parent);
        let mut bindings: ClassBindings = enclosing
            .iter()
            .filter(|(id, _)| {
                std::iter::successors(outer, |&scope| self.scopes[scope].parent)
                    .any(|scope| scope == self.symbols[*id].scope)
            })
            .cloned()
            .collect();
        for &declared in classes.iter().rev() {
            self.bind_parameters(declared, given, enclosing, &mut bindings);
        }
        self.bind_class_bases(class, &mut bindings, 0, true);
        bindings
    }

    /// An override is read at its use. An omitted parameter takes the
    /// declaration default, which can name an earlier parameter (§8.25).
    pub(super) fn bind_parameters(
        &self,
        class: ElementId,
        given: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
        bindings: &mut ClassBindings,
    ) {
        for parameter in self.class_parameters(class) {
            let declaration = &self.symbols[parameter];
            let actual = if let Some((_, arg)) = given.iter().find(|(id, _)| *id == parameter) {
                self.substituted_argument(parameter, arg, enclosing, 0)
            } else {
                let default = match &declaration.kind {
                    SymbolKind::TypeParam { .. } => self
                        .named_types
                        .get(&parameter)
                        .cloned()
                        .map(ClassArgument::Type),
                    _ => declaration
                        .node
                        .child_node(EXPR)
                        .map(|expr| ClassArgument::Value {
                            scope: declaration.scope,
                            expr,
                        }),
                };
                let Some(default) = default else { continue };
                self.substituted_argument(parameter, &default, bindings, 0)
            };
            bindings.push((parameter, actual));
        }
    }

    fn different_specializations(
        &self,
        class: ElementId,
        left: &[(SymbolId, ClassArgument)],
        right: &[(SymbolId, ClassArgument)],
        depth: usize,
    ) -> bool {
        self.lexical_classes(self.elements[class].scope)
            .flat_map(|class| self.class_parameters(class))
            .any(|formal| {
                let left = left.iter().find(|(id, _)| *id == formal);
                let right = right.iter().find(|(id, _)| *id == formal);
                matches!((left, right), (Some((_, a)), Some((_, b)))
                    if self.different_arguments(a, b, depth + 1))
            })
    }

    // Only a pair of known, unequal actuals proves a mismatch. An
    // unresolved expression or type is left to its own diagnostic.
    fn different_arguments(
        &self,
        left: &ClassArgument,
        right: &ClassArgument,
        depth: usize,
    ) -> bool {
        if depth > 32 {
            return false;
        }
        match (left, right) {
            (ClassArgument::Constant(a), ClassArgument::Constant(b)) => a.value() != b.value(),
            (ClassArgument::Type(a), ClassArgument::Type(b)) => match (&a.name, &b.name) {
                (TypeName::Symbol(x), TypeName::Symbol(y)) => {
                    let (SymbolKind::Element(class), SymbolKind::Element(_)) =
                        (&self.symbols[*x].kind, &self.symbols[*y].kind)
                    else {
                        return false;
                    };
                    if x != y {
                        return true;
                    }
                    let left = self.specialization_bindings(*class, &a.arguments, &[]);
                    let right = self.specialization_bindings(*class, &b.arguments, &[]);
                    self.different_specializations(*class, &left, &right, depth)
                }
                (
                    TypeName::Inline { .. } | TypeName::Resolved(_),
                    TypeName::Inline { .. } | TypeName::Resolved(_),
                ) => {
                    let (Some(left), Some(right)) = (self.concrete_type(a), self.concrete_type(b))
                    else {
                        return false;
                    };
                    // The evaluator creates a fresh enum or struct for every
                    // read. An alias of the same declaration keeps its identity.
                    if matches!(left, DataType::Enum(_) | DataType::Struct(_)) && a.name == b.name {
                        return left != right;
                    }
                    !left.matches_type(&right)
                }
                (TypeName::Symbol(id), TypeName::Inline { .. } | TypeName::Resolved(_)) => {
                    matches!(self.symbols[*id].kind, SymbolKind::Element(_))
                        && self.concrete_type(b).is_some()
                }
                (TypeName::Inline { .. } | TypeName::Resolved(_), TypeName::Symbol(id)) => {
                    matches!(self.symbols[*id].kind, SymbolKind::Element(_))
                        && self.concrete_type(a).is_some()
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn concrete_type(&self, reference: &TypeRef) -> Option<DataType> {
        let (scope, node) = match &reference.name {
            TypeName::Inline { scope, node, .. } => (scope, node),
            TypeName::Resolved(ty) => return Some((**ty).clone()),
            _ => return None,
        };
        let reader = ArgumentScope {
            builder: self,
            scope: *scope,
            enclosing: &reference.arguments,
            depth: 0,
            constants: &RefCell::new(BTreeMap::new()),
        };
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&reader, &mut diagnostics);
        let ty = if let Some(typedef) = TypedefDecl::cast(node.clone()) {
            evaluator.typedef(&typedef)?.1
        } else {
            evaluator.type_in(node)?
        };
        (diagnostics.is_empty() && !matches!(ty, DataType::Error | DataType::Named(_)))
            .then_some(ty)
    }

    /// Read each actual in the specialization that contains the assignment.
    pub(super) fn substituted_bindings(
        &self,
        bindings: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
    ) -> ClassBindings {
        bindings
            .iter()
            .map(|(id, arg)| (*id, self.substituted_argument(*id, arg, enclosing, depth)))
            .collect()
    }

    fn substituted_argument(
        &self,
        parameter: SymbolId,
        arg: &ClassArgument,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
    ) -> ClassArgument {
        match arg {
            ClassArgument::Type(ty) => ClassArgument::Type(self.substituted(ty, enclosing, depth)),
            ClassArgument::Value { scope, expr } => {
                let reader = ArgumentScope {
                    builder: self,
                    scope: *scope,
                    enclosing,
                    depth: 0,
                    constants: &RefCell::new(BTreeMap::new()),
                };
                let mut diagnostics = Diagnostics::new();
                let mut evaluator = Evaluator::new(&reader, &mut diagnostics);
                let ty = self
                    .parameter_type(parameter, &mut evaluator)
                    .unwrap_or_else(|| evaluator.type_of(expr));
                let value = evaluator.evaluate(expr, Some(&ty));
                match value {
                    Some(value) if diagnostics.is_empty() => {
                        ClassArgument::Constant(Binding::constant(ty, value))
                    }
                    _ => arg.clone(),
                }
            }
            ClassArgument::Constant(_) => arg.clone(),
        }
    }

    /// Header entries can share the preceding entry's written type.
    fn parameter_type(
        &self,
        parameter: SymbolId,
        evaluator: &mut Evaluator<'_>,
    ) -> Option<crate::typing::DataType> {
        let declared = &self.symbols[parameter];
        let class = self.scopes[declared.scope].element?;
        let header = self.elements[class].node.child_node(PARAM_DECL)?;
        let mut ty = None;
        for entry in header.child_nodes(PARAM_DECL) {
            if entry
                .first_token()
                .is_some_and(|t| matches!(t.kind(), KW_parameter | KW_localparam))
            {
                ty = None;
            }
            ty = evaluator.type_in(&entry).or(ty);
            if entry
                .text_range()
                .contains(declared.node.text_range().start)
            {
                return ty;
            }
        }
        None
    }
}

/// Resolve names in a value argument by symbol identity. In particular a
/// method formal that shadows a class parameter cannot borrow its value.
struct ArgumentScope<'a> {
    builder: &'a Builder,
    scope: ScopeId,
    enclosing: &'a [(SymbolId, ClassArgument)],
    depth: usize,
    constants: &'a RefCell<BTreeMap<SymbolId, Option<Binding>>>,
}

impl Resolver for ArgumentScope<'_> {
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        if self.depth > 32 {
            return None;
        }
        let tables = self.builder.tables();
        let symbol = match path {
            [name] => {
                lookup(&tables, self.scope, path::identifier_text(name), None)
                    .ok()?
                    .0
            }
            [package, name] => {
                let (prefix, _) =
                    lookup(&tables, self.scope, path::identifier_text(package), None).ok()?;
                let SymbolKind::Element(package) = self.builder.symbols[prefix].kind else {
                    return None;
                };
                if self.builder.elements[package].kind != super::ElementKind::Package {
                    return None;
                }
                super::exported(&tables, package, path::identifier_text(name))?
            }
            _ => return None,
        };
        if let Some((_, arg)) = self.enclosing.iter().find(|(id, _)| *id == symbol) {
            return match arg {
                ClassArgument::Constant(value) => Some(value.clone()),
                _ => None,
            };
        }
        let declared = &self.builder.symbols[symbol];
        let SymbolKind::Param { local } = declared.kind else {
            return None;
        };
        if !local
            && !matches!(
                self.builder.scopes[declared.scope].kind,
                super::ScopeKind::Unit | super::ScopeKind::Package
            )
        {
            return None;
        }
        if let Some(value) = self.constants.borrow().get(&symbol) {
            return value.clone();
        }
        // Mark a parameter before reading its initializer, including when
        // the initializer refers back to it through another declaration.
        self.constants.borrow_mut().insert(symbol, None);
        let reader = Self {
            depth: self.depth + 1,
            scope: declared.scope,
            ..*self
        };
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&reader, &mut diagnostics);
        let param = ParamAssign::cast(declared.node.clone())?;
        let holder = self.builder.files[declared.file]
            .parse
            .syntax()
            .descendants()
            .filter(|node| {
                node.kind() == PARAM_DECL
                    && node.text_range().contains(declared.node.text_range().start)
            })
            .find(|node| {
                node.child_nodes(PARAM_ASSIGN)
                    .any(|assign| assign == declared.node)
            })?;
        let ty = evaluator.type_in(&holder);
        let (_, value) = evaluator.parameter(&param, ty.as_ref(), None)?;
        if !diagnostics.is_empty() {
            return None;
        }
        self.constants
            .borrow_mut()
            .insert(symbol, Some(value.clone()));
        Some(value)
    }
}
