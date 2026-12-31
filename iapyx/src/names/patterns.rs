//! Lexical scopes introduced by successful patterns (IEEE 1800-2017 §12.6).

use iapyx_syntax::ast::{AstNode, CaseStmt, PatternItem};
use iapyx_syntax::syntax::SyntaxNodeChildren;
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode};

use super::build::Builder;
use super::{path, resolve::source_loc, FileId, ScopeId, ScopeKind, SymbolId, SymbolKind, Target};

type ScopedNode = (ScopeId, SyntaxNode);

/// One step of a match, in the order the walks take them.
pub(super) enum Step {
    Read(ScopedNode),
    /// Give the variables of a pattern the types of the parts of the matched
    /// value. It follows the reading of that value and precedes every use of
    /// the variables. Only reference resolution takes this step.
    Bind(PatternBinding),
}

pub(super) struct PatternBinding {
    value: SyntaxNode,
    pattern: SyntaxNode,
    scope: ScopeId,
}

/// Most children share their parent's scope. A match instead visits its
/// operands, guard terms and branches in the scopes where they are visible.
pub(super) enum ScopedChildren {
    Ordinary(ScopeId, SyntaxNodeChildren),
    Match(std::vec::IntoIter<Step>),
}

impl Iterator for ScopedChildren {
    type Item = Step;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Ordinary(scope, children) => {
                children.next().map(|node| Step::Read((*scope, node)))
            }
            Self::Match(steps) => steps.next(),
        }
    }
}

impl Builder {
    /// Shared by declaration collection and reference resolution so that a
    /// block inside a successful branch has the same lexical parent in both.
    pub(super) fn scoped_children(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
    ) -> ScopedChildren {
        let mut reads = Vec::new();
        match node.kind() {
            CASE_STMT if CaseStmt::from_syntax(node.clone()).is_matches() => {
                let mut selector = None;
                for child in node.children() {
                    if child.kind() == CASE_ITEM {
                        let mut arm = child.children();
                        if let Some(pattern) = arm.next() {
                            let inner = self.match_pattern(
                                scope,
                                file,
                                selector.clone(),
                                pattern,
                                &mut reads,
                            );
                            reads.extend(arm.map(|node| Step::Read((inner, node))));
                        }
                    } else {
                        // The selector and the default have no bindings.
                        if child.kind() != ATTRIBUTE {
                            selector.get_or_insert_with(|| child.clone());
                        }
                        reads.push(Step::Read((scope, child)));
                    }
                }
            }
            IF_STMT | CONDITIONAL_EXPR => {
                let mut parts = node.children_with_tokens();
                let predicate = parts
                    .by_ref()
                    .take_while(|part| part.kind() != QUESTION)
                    .filter_map(SyntaxElement::into_node)
                    .find(|node| node.kind() != ATTRIBUTE)
                    .and_then(matching_predicate);
                let Some(predicate) = predicate else {
                    return ScopedChildren::Ordinary(scope, node.children());
                };
                let inner = self.match_predicate(scope, file, predicate, &mut reads);
                let mut branches = parts
                    .filter_map(SyntaxElement::into_node)
                    .filter(|node| node.kind() != ATTRIBUTE);
                reads.extend(branches.next().map(|yes| Step::Read((inner, yes))));
                reads.extend(branches.map(|no| Step::Read((scope, no))));
            }
            MATCHES_EXPR | COND_PREDICATE => {
                self.match_predicate(scope, file, node.clone(), &mut reads);
            }
            _ => return ScopedChildren::Ordinary(scope, node.children()),
        }
        ScopedChildren::Match(reads.into_iter())
    }

    /// Each term of a conditional predicate sees the bindings of earlier
    /// successful terms. Return the scope visible when the whole predicate holds.
    fn match_predicate(
        &mut self,
        mut scope: ScopeId,
        file: FileId,
        node: SyntaxNode,
        reads: &mut Vec<Step>,
    ) -> ScopeId {
        let mut terms = node.children();
        if node.kind() == MATCHES_EXPR {
            let operand = terms.next();
            reads.extend(operand.clone().map(|node| Step::Read((scope, node))));
            if let Some(pattern) = terms.next() {
                scope = self.match_pattern(scope, file, operand, pattern, reads);
            }
        }
        for term in terms {
            if let Some(predicate) = matching_predicate(term.clone()) {
                scope = self.match_predicate(scope, file, predicate, reads);
            } else {
                reads.push(Step::Read((scope, term)));
            }
        }
        scope
    }

    /// A pattern's constants are read in the incoming scope. Its variables
    /// belong to a new scope shared by the guard and the successful branch.
    fn match_pattern(
        &mut self,
        scope: ScopeId,
        file: FileId,
        value: Option<SyntaxNode>,
        pattern: SyntaxNode,
        reads: &mut Vec<Step>,
    ) -> ScopeId {
        let key = (source_loc(file, &pattern), scope);
        let names = pattern_bindings(pattern.clone(), |expr| {
            reads.push(Step::Read((scope, expr)));
        });
        let inner = match self.pattern_scopes.get(&key) {
            Some(&inner) => inner,
            None => {
                let inner = self.new_scope(ScopeKind::Block, None, Some(scope), None, file);
                self.pattern_scopes.insert(key, inner);
                for name in names {
                    if let Some(key) = path::identifier(&name) {
                        self.declare(inner, &key, SymbolKind::Var, name, file);
                    }
                }
                inner
            }
        };
        reads.extend(value.map(|value| {
            Step::Bind(PatternBinding {
                value,
                pattern,
                scope: inner,
            })
        }));
        inner
    }

    /// Type the variables of a pattern from the value it matches, which has
    /// been read. A variable whose type is not determined here has an unknown
    /// type, so that no member of it is reported missing.
    pub(super) fn bind_pattern_types(&mut self, file: FileId, binding: PatternBinding) {
        let source = self.value_declaration(file, binding.value);
        let mut pending = vec![(binding.pattern, source)];
        while let Some((node, source)) = pending.pop() {
            match node.kind() {
                PATTERN => {
                    if let Some(name) = node.child_node(PATH_EXPR) {
                        self.type_pattern_variable(binding.scope, &name, source);
                    }
                }
                TAGGED_EXPR => {
                    let mut parts = node.children();
                    let member = parts
                        .next()
                        .and_then(|tag| path::identifier(&tag))
                        .and_then(|tag| self.field(source, &tag));
                    pending.extend(parts.next().map(|value| (value, member)));
                }
                ASSIGN_PATTERN => {
                    for (position, item) in node.child_nodes(PATTERN_ITEM).enumerate() {
                        let Some(value) = item.children().last() else {
                            continue;
                        };
                        let key = PatternItem::from_syntax(item).key();
                        let positional = key.as_ref().is_none_or(|key| *key == value);
                        let member = if positional {
                            self.field_at(source, position)
                        } else {
                            key.and_then(|key| path::identifier(&key))
                                .and_then(|key| self.field(source, &key))
                        };
                        if value.kind() == PATH_EXPR && positional {
                            self.type_pattern_variable(binding.scope, &value, member);
                        } else {
                            pending.push((value, member));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The declaration whose type a matched value has: that of the variable
    /// or field it names, with every dimension of an array selected. The type
    /// of any other expression is not computed.
    fn value_declaration(&self, file: FileId, mut node: SyntaxNode) -> Option<SymbolId> {
        while matches!(node.kind(), EXPR | PAREN_EXPR) {
            node = node.children().find(|child| child.kind() != ATTRIBUTE)?;
        }
        if node.kind() != PATH_EXPR {
            return None;
        }
        let target = self
            .references
            .iter()
            .rev()
            .find(|reference| reference.file == file && reference.node == node)?
            .target?;
        let (Target::Symbol(symbol) | Target::Member(symbol)) = target else {
            return None;
        };
        let selects = path::parse(&node).segments.last()?.selects.len();
        (selects == self.hierarchy_rank(symbol)).then_some(symbol)
    }

    fn fields(&self, source: Option<SymbolId>) -> Option<ScopeId> {
        let symbol = source?;
        let named = self.named_types.get(&symbol);
        named
            .and_then(|ty| self.denoted(ty, &[]))
            .map(|(scope, _)| scope)
            .or(self.symbols[symbol].members)
            .filter(|&scope| self.scopes[scope].kind == ScopeKind::Struct)
    }

    fn field(&self, source: Option<SymbolId>, name: &str) -> Option<SymbolId> {
        let field = self.scopes[self.fields(source)?]
            .symbols
            .get(name)
            .copied()?;
        self.whole_value(field)
    }

    /// The field at `position` in declaration order (§10.9.2).
    fn field_at(&self, source: Option<SymbolId>, position: usize) -> Option<SymbolId> {
        let mut fields: Vec<_> = self.scopes[self.fields(source)?]
            .symbols
            .values()
            .copied()
            .collect();
        fields.sort_by_key(|&field| self.symbols[field].node.text_range().start);
        self.whole_value(*fields.get(position)?)
    }

    /// An array keeps its dimensions on its declarator, which a variable
    /// bound to the whole array does not share.
    fn whole_value(&self, field: SymbolId) -> Option<SymbolId> {
        (self.hierarchy_rank(field) == 0).then_some(field)
    }

    fn type_pattern_variable(
        &mut self,
        scope: ScopeId,
        name: &SyntaxNode,
        source: Option<SymbolId>,
    ) {
        let Some(&variable) =
            path::identifier(name).and_then(|name| self.scopes[scope].symbols.get(&name))
        else {
            return;
        };
        let Some(source) = source else {
            self.untyped_pattern_variables.insert(variable);
            return;
        };
        self.symbols[variable].members = self.symbols[source].members;
        if let Some(ty) = self.named_types.get(&source).cloned() {
            self.named_types.insert(variable, ty);
        }
        if let Some(virtual_interface) = self.virtual_interfaces.get(&source).cloned() {
            self.virtual_interfaces.insert(variable, virtual_interface);
        }
    }
}

/// Only a match used as a predicate term exports bindings. Parentheses
/// preserve that term, while an operator such as `!` makes a new expression.
fn matching_predicate(mut node: SyntaxNode) -> Option<SyntaxNode> {
    loop {
        match node.kind() {
            MATCHES_EXPR | COND_PREDICATE => return Some(node),
            EXPR | PAREN_EXPR | PATTERN_GUARD => {
                let mut children = node.children().filter(|child| child.kind() != ATTRIBUTE);
                node = children.next()?;
                if children.next().is_some() {
                    return None;
                }
            }
            _ => return None,
        }
    }
}

/// Collect binders and visit constant expressions. A structure key and the
/// first name of a tagged pattern identify members of the matched value.
fn pattern_bindings(node: SyntaxNode, mut constant: impl FnMut(SyntaxNode)) -> Vec<SyntaxNode> {
    let mut names = Vec::new();
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        match node.kind() {
            PATTERN => {
                if let Some(name) = node.child_node(PATH_EXPR) {
                    names.push(name);
                }
            }
            TAGGED_EXPR => pending.extend(node.children().nth(1)),
            ASSIGN_PATTERN => {
                let start = pending.len();
                pending.extend(node.child_nodes(PATTERN_ITEM));
                pending[start..].reverse();
            }
            PATTERN_ITEM => {
                let Some(value) = node.children().last() else {
                    continue;
                };
                // The parser keeps a positional `.name` directly on the
                // item. In a keyed item the last child is its subpattern.
                if PatternItem::from_syntax(node).key().as_ref() == Some(&value) {
                    names.push(value);
                } else {
                    pending.push(value);
                }
            }
            _ => constant(node),
        }
    }
    names
}
