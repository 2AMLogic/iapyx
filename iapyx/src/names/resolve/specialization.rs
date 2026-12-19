//! The implicit object of a qualified instance-member access belongs to a
//! particular specialization (§8.10, §8.25). The method body is resolved
//! once, and its class handles can be declared later or in another file.

use super::{
    lookup, path, Builder, ClassArgument, ClassBindings, ElementId, Path, ScopeId, SymbolId,
    SymbolKind, TextRange, TypeName,
};
use crate::typing::{Binding, Diagnostics, Evaluator, Resolver};
use iapyx_syntax::ast::{AstNode, ParamAssign};
use iapyx_syntax::SyntaxKind::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::names) struct ScopedMember {
    pub(super) range: TextRange,
    pub(super) receiver: ElementId,
    pub(super) symbol: SymbolId,
    pub(super) path: Path,
    pub(super) arguments: ClassBindings,
}

impl Builder {
    pub(super) fn in_generic_class(&self, scope: ScopeId) -> bool {
        std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
            .filter_map(|id| self.scopes[id].element)
            .any(|id| {
                self.elements[id].kind == super::ElementKind::Class
                    && !self.class_parameters(id).is_empty()
            })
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
                        .push(args.clone());
                }
            }
        }
        for (at, member) in members {
            let owner = self.scopes[self.symbols[member.symbol].scope]
                .element
                .unwrap();
            let mismatch = |args: &[(SymbolId, ClassArgument)]| {
                // Resolve the receiver's own parameters first: its base may
                // specialize a parameter in terms of one of those parameters.
                let mut object = self.parameter_bindings(member.receiver, args, &[]);
                self.bind_base_parameters(member.receiver, &mut object, 0);
                let actual = self.parameter_bindings(owner, &object, &object);
                let requested = self.parameter_bindings(owner, &member.arguments, &object);
                actual.iter().any(|(formal, value)| {
                    requested
                        .iter()
                        .find(|(id, _)| id == formal)
                        .is_some_and(|(_, other)| self.different_arguments(value, other, 0))
                })
            };
            let mismatch = if self.class_parameters(member.receiver).is_empty() {
                mismatch(&[])
            } else {
                specializations
                    .get(&member.receiver)
                    .is_some_and(|uses| uses.iter().any(|args| mismatch(args)))
            };
            if mismatch {
                self.error(at.file, member.range, format!(
                    "the implicit object belongs to a different specialization of class `{}` than the one selected for `{}` ({})",
                    self.elements[owner].name, self.symbols[member.symbol].name, member.path
                ));
            }
        }
    }

    /// An override is read at its use. An omitted parameter takes the
    /// declaration default, which can name an earlier parameter (§8.25).
    fn parameter_bindings(
        &self,
        class: ElementId,
        given: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> ClassBindings {
        let mut bindings = Vec::new();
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
                self.substituted_argument(parameter, &default, &bindings, 0)
            };
            bindings.push((parameter, actual));
        }
        bindings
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
                    let left = self.parameter_bindings(*class, &a.arguments, &[]);
                    let right = self.parameter_bindings(*class, &b.arguments, &[]);
                    left.iter().any(|(formal, value)| {
                        right
                            .iter()
                            .find(|(id, _)| id == formal)
                            .is_some_and(|(_, other)| {
                                self.different_arguments(value, other, depth + 1)
                            })
                    })
                }
                (TypeName::Inline(a), TypeName::Inline(b)) => {
                    if a == b {
                        return false;
                    }
                    let scope = crate::typing::MapScope::new();
                    let mut diagnostics = Diagnostics::new();
                    let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
                    let (a, b) = (evaluator.data_type(a), evaluator.data_type(b));
                    diagnostics.is_empty() && !a.matches_type(&b)
                }
                (TypeName::Symbol(a), TypeName::Inline(_))
                | (TypeName::Inline(_), TypeName::Symbol(a)) => {
                    matches!(self.symbols[*a].kind, SymbolKind::Element(_))
                }
                _ => false,
            },
            _ => false,
        }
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
