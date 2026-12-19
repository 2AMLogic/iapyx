//! Class member visibility and the implicit object of an instance-member
//! access depend on the selected specialization (§8.10, §8.18, §8.25). The method
//! body is resolved once. Its handles can be declared later or in another file.

use super::{
    lookup, path, Builder, ClassArgument, ClassBindings, ElementId, ScopeId, SymbolId, SymbolKind,
    TextRange, TypeName,
};
use crate::typing::{Binding, DataType, Diagnostics, Evaluator, Resolver};
use iapyx_syntax::ast::{AstNode, ParamAssign, TypedefDecl};
use iapyx_syntax::SyntaxKind::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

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
        let receivers: BTreeSet<_> = members.values().map(|member| member.receiver).collect();
        let mut specializations: BTreeMap<ElementId, Vec<ClassBindings>> = BTreeMap::new();
        // A member declaration inside a generic class is a template. Its
        // unbound parameters do not establish a concrete receiver.
        let declarations = self
            .named_types
            .iter()
            .filter(|(id, _)| !self.in_generic_class(self.symbols[**id].scope))
            .map(|(_, ty)| ty);
        for reference in declarations.chain(self.class_qualifiers.values()) {
            let Some((scope, args)) = self.denoted(reference, &[]) else {
                continue;
            };
            let Some(class) = self.scopes[scope].element else {
                continue;
            };
            for &receiver in &receivers {
                if self.derives_from(class, receiver) {
                    specializations
                        .entry(receiver)
                        .or_default()
                        .push(self.specialization_bindings(class, &args, &[]));
                }
            }
        }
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
                mismatch(&self.specialization_bindings(member.receiver, &[], &[]))
            } else {
                specializations
                    .get(&member.receiver)
                    .is_some_and(|uses| uses.iter().any(|args| mismatch(args)))
            };
            if mismatch {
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
                    if let Some(class) = self.scopes[scope].element {
                        enclosing = self.specialization_bindings(class, &args, &[]);
                    }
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
        let mut bindings = Vec::new();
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
                (TypeName::Inline { .. }, TypeName::Inline { .. }) => {
                    let (Some(left), Some(right)) = (self.inline_type(a), self.inline_type(b))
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
                (TypeName::Symbol(id), TypeName::Inline { .. }) => {
                    matches!(self.symbols[*id].kind, SymbolKind::Element(_))
                        && self.inline_type(b).is_some()
                }
                (TypeName::Inline { .. }, TypeName::Symbol(id)) => {
                    matches!(self.symbols[*id].kind, SymbolKind::Element(_))
                        && self.inline_type(a).is_some()
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn inline_type(&self, reference: &super::TypeRef) -> Option<DataType> {
        let TypeName::Inline { scope, node } = &reference.name else {
            return None;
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
