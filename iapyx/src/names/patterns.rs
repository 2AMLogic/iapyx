//! Lexical scopes introduced by successful patterns (IEEE 1800-2017 §12.6).

use iapyx_syntax::ast::{AstNode, CaseStmt, PatternItem};
use iapyx_syntax::syntax::SyntaxNodeChildren;
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode};

use super::build::Builder;
use super::resolve::{source_loc, PatternField, PatternValues};
use super::{path, FileId, ScopeId, ScopeKind, SymbolKind};

type ScopedNode = (ScopeId, SyntaxNode);

/// One step of a match, in the order the walks take them.
pub(super) enum Step {
    Read(ScopedNode),
    /// A pattern constant is read in the incoming scope (§12.6). Its
    /// names cannot declare implicit nets in a connection (§6.10).
    Constant(ScopedNode),
    /// Read the selector once and keep its receivers for the following patterns.
    Selector(ScopedNode),
    /// Give the variables of a pattern the types of the parts of the matched
    /// value. It follows the reading of that value and precedes every use of
    /// the variables. Only reference resolution takes this step.
    Bind(ScopeId, SyntaxNode),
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
                let mut has_selector = false;
                for child in node.children() {
                    if child.kind() == CASE_ITEM {
                        let mut arm = child.children();
                        if let Some(pattern) = arm.next() {
                            let inner = self.match_pattern(scope, file, pattern, &mut reads);
                            reads.extend(arm.map(|node| Step::Read((inner, node))));
                        }
                    } else {
                        // The selector and the default have no bindings.
                        if !has_selector && child.kind() != ATTRIBUTE {
                            has_selector = true;
                            reads.push(Step::Selector((scope, child)));
                        } else {
                            reads.push(Step::Read((scope, child)));
                        }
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
            reads.extend(operand.map(|node| Step::Selector((scope, node))));
            if let Some(pattern) = terms.next() {
                scope = self.match_pattern(scope, file, pattern, reads);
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
        pattern: SyntaxNode,
        reads: &mut Vec<Step>,
    ) -> ScopeId {
        let key = (source_loc(file, &pattern), scope);
        let names = self.pattern_bindings(pattern.clone(), None, scope, |expr| {
            reads.push(Step::Constant((scope, expr)));
        });
        let inner = match self.pattern_scopes.get(&key) {
            Some(&inner) => inner,
            None => {
                let inner = self.new_scope(ScopeKind::Block, None, Some(scope), None, file);
                self.pattern_scopes.insert(key, inner);
                self.pattern_starts
                    .insert(inner, pattern.text_range().start);
                for (name, _) in names {
                    if let Some(key) = path::identifier(&name) {
                        self.declare(inner, &key, SymbolKind::Var, name, file);
                    }
                }
                inner
            }
        };
        reads.push(Step::Bind(inner, pattern));
        inner
    }

    /// Type the variables of a pattern from the value it matches, which has
    /// been read. A variable whose type is not determined here has an unknown
    /// type, so that no member of it is reported missing.
    pub(super) fn bind_pattern_types(
        &mut self,
        scope: ScopeId,
        pattern: SyntaxNode,
        source: Option<PatternValues>,
    ) {
        for (name, ty) in self.pattern_bindings(pattern, source, scope, |_| {}) {
            if let Some(&variable) =
                path::identifier(&name).and_then(|name| self.scopes[scope].symbols.get(&name))
            {
                self.bind_pattern_variable(variable, ty);
            }
        }
    }

    /// Declaration and type binding use the same distinction between names
    /// introduced by a dot and constant expressions read in the outer scope.
    /// Only the second walk has the type of the matched value.
    fn pattern_bindings(
        &self,
        node: SyntaxNode,
        source: Option<PatternValues>,
        scope: ScopeId,
        mut constant: impl FnMut(SyntaxNode),
    ) -> Vec<(SyntaxNode, Option<PatternValues>)> {
        let mut names = Vec::new();
        let mut pending = vec![(node, source)];
        while let Some((node, source)) = pending.pop() {
            match node.kind() {
                PATTERN | PATTERN_ITEM => {
                    if let Some(name) = node.child_node(PATH_EXPR) {
                        names.push((name, source));
                    }
                }
                TAGGED_EXPR => {
                    let mut parts = node.children();
                    let tag = parts.next().and_then(|tag| path::identifier(&tag));
                    let member = tag.and_then(|tag| {
                        let tag = PatternField::Named(tag);
                        self.pattern_field(source.as_ref()?, tag, scope)
                    });
                    pending.extend(parts.next().map(|value| (value, member)));
                }
                ASSIGN_PATTERN => {
                    let start = pending.len();
                    for (position, item) in node.child_nodes(PATTERN_ITEM).enumerate() {
                        let Some(value) = item.children().last() else {
                            continue;
                        };
                        let key = PatternItem::from_syntax(item.clone()).key();
                        // A positional `.name` is the item's only child. A
                        // keyed item has a separate subpattern after the key.
                        let shorthand = key.as_ref() == Some(&value);
                        let field = match key.filter(|_| !shorthand) {
                            Some(key) => path::identifier(&key).map(PatternField::Named),
                            // Positional items follow declaration order
                            // (§10.9.2).
                            None => Some(PatternField::Position(position)),
                        };
                        let member = field
                            .and_then(|field| self.pattern_field(source.as_ref()?, field, scope));
                        pending.push((if shorthand { item } else { value }, member));
                    }
                    pending[start..].reverse();
                }
                _ => constant(node),
            }
        }
        names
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
