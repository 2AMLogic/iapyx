//! Assignment destinations shared by name resolution, constant functions
//! and elaboration (IEEE 1800-2017 A.8.5, §10.9).

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;

/// The storage paths in a destination in source order. Indices, streaming
/// slice sizes, pattern types and keys are reads, even in nested targets.
pub(crate) fn destination_paths(node: SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    let mut pending = vec![node];
    std::iter::from_fn(move || {
        while let Some(node) = pending.pop() {
            let start = pending.len();
            match node.kind() {
                PATH_EXPR => return Some(node),
                ARG | LVALUE | EXPR | PAREN_EXPR | CONCAT | STREAM_CONCAT => {
                    pending.extend(node.children());
                }
                TYPED_ASSIGN_PATTERN => pending.extend(node.child_node(ASSIGN_PATTERN)),
                ASSIGN_PATTERN => pending.extend(ast::AssignPattern::from_syntax(node).values()),
                SELECT_EXPR => pending.extend(node.children().next()),
                MEMBER_EXPR if node.child_node(ARG_LIST).is_none() => {
                    pending.extend(node.children().next());
                }
                _ => {}
            }
            pending[start..].reverse();
        }
        None
    })
}
