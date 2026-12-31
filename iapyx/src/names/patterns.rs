//! Lexical scopes introduced by successful patterns (IEEE 1800-2017 §12.6).

use iapyx_syntax::ast::{AstNode, CaseStmt, PatternItem};
use iapyx_syntax::syntax::SyntaxNodeChildren;
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode};

use super::{build::Builder, path, resolve::source_loc, FileId, ScopeId, ScopeKind, SymbolKind};

type ScopedNode = (ScopeId, SyntaxNode);

/// Most children share their parent's scope. A match instead visits its
/// operands, guard terms and branches in the scopes where they are visible.
pub(super) enum ScopedChildren {
    Ordinary(ScopeId, SyntaxNodeChildren),
    Match(std::vec::IntoIter<ScopedNode>),
}

impl Iterator for ScopedChildren {
    type Item = ScopedNode;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Ordinary(scope, children) => children.next().map(|node| (*scope, node)),
            Self::Match(nodes) => nodes.next(),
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
                for child in node.children() {
                    if child.kind() == CASE_ITEM {
                        let mut arm = child.children();
                        if let Some(pattern) = arm.next() {
                            let inner = self.match_pattern(scope, file, pattern, &mut reads);
                            reads.extend(arm.map(|node| (inner, node)));
                        }
                    } else {
                        // The selector and the default have no bindings.
                        reads.push((scope, child));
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
                reads.extend(branches.next().map(|yes| (inner, yes)));
                reads.extend(branches.map(|no| (scope, no)));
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
        reads: &mut Vec<ScopedNode>,
    ) -> ScopeId {
        let mut terms = node.children();
        if node.kind() == MATCHES_EXPR {
            reads.extend(terms.next().map(|operand| (scope, operand)));
            if let Some(pattern) = terms.next() {
                scope = self.match_pattern(scope, file, pattern, reads);
            }
        }
        for term in terms {
            if let Some(predicate) = matching_predicate(term.clone()) {
                scope = self.match_predicate(scope, file, predicate, reads);
            } else {
                reads.push((scope, term));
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
        reads: &mut Vec<ScopedNode>,
    ) -> ScopeId {
        let key = (source_loc(file, &pattern), scope);
        let names = pattern_bindings(pattern, |expr| reads.push((scope, expr)));
        if let Some(&inner) = self.pattern_scopes.get(&key) {
            return inner;
        }
        let inner = self.new_scope(ScopeKind::Block, None, Some(scope), None, file);
        self.pattern_scopes.insert(key, inner);
        for name in names {
            if let Some(key) = path::identifier(&name) {
                self.declare(inner, &key, SymbolKind::Var, name, file);
            }
        }
        inner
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
