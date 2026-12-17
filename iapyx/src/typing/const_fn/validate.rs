//! Declaration checks that apply even when a constant call skips a statement.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxKind::*, SyntaxNode};

use crate::typing::scope::{ConstantName, Resolver};

type Error = (TextRange, String);

enum Visit {
    Node(SyntaxNode),
    Declare { name: String, writable: bool },
    LeaveScope(usize),
}

pub(super) fn body(function: &ast::FunctionDecl, scope: &dyn Resolver) -> Result<(), Error> {
    let mut locals: Vec<_> = function
        .ports()
        .filter_map(|port| port.name().map(|s| (s.to_owned(), true)))
        .collect();
    if let Some(name) = function.name() {
        locals.push((name.to_owned(), true));
    }
    // Walk in declaration order, including both arms of a branch. Keep the
    // traversal off the call stack for long expressions.
    let mut pending: Vec<_> = function
        .syntax()
        .children()
        .filter(|n| matches!(n.kind(), BLOCK_ITEM | STMT))
        .map(Visit::Node)
        .collect();
    pending.reverse();
    while let Some(visit) = pending.pop() {
        let node = match visit {
            Visit::Node(node) => node,
            Visit::Declare { name, writable } => {
                locals.push((name, writable));
                continue;
            }
            Visit::LeaveScope(count) => {
                locals.truncate(count);
                continue;
            }
        };
        let message = match node.kind() {
            DELAY_CONTROL | EVENT_CONTROL | CYCLE_DELAY => {
                Some("a timing control in a constant function")
            }
            WAIT_STMT | WAIT_ORDER_STMT => Some("a wait in a constant function"),
            NONBLOCKING_ASSIGN => Some("a nonblocking assignment in a constant function"),
            PAR_BLOCK => Some("a parallel block in a constant function"),
            DISABLE_STMT => Some("`disable` in a constant function"),
            EVENT_TRIGGER => Some("an event trigger in a constant function"),
            PROCD_ASSIGN => Some("a procedural continuous assignment in a constant function"),
            _ => None,
        };
        if let Some(message) = message {
            return Err((node.text_range(), message.into()));
        }
        match node.kind() {
            SEQ_BLOCK | FOR_STMT | FOREACH_STMT => pending.push(Visit::LeaveScope(locals.len())),
            TF_PORT | ATTRIBUTE => continue,
            PATH_EXPR => check_path(&node, false, &locals, scope)?,
            LVALUE => {
                if let Some(path) = node.child_node(PATH_EXPR) {
                    check_path(&path, true, &locals, scope)?;
                }
            }
            _ => {}
        }
        let start = pending.len();
        match node.kind() {
            CALL => call_children(ast::Call::from_syntax(node), &locals, scope, &mut pending)?,
            PATTERN_ITEM => {
                // The target type decides whether a bare key reads an index
                // or names a struct member. Leave that key to pattern typing.
                let item = ast::PatternItem::from_syntax(node);
                let member = item
                    .key()
                    .filter(|key| crate::typing::constructs::member_key(key).is_some());
                pending.extend(
                    item.syntax()
                        .children()
                        .filter(|child| Some(child) != member.as_ref())
                        .map(Visit::Node),
                );
            }
            _ => {
                for child in node.children() {
                    if matches!(
                        (node.kind(), child.kind()),
                        (VAR_DECL, DECL_ITEM) | (PARAM_DECL, PARAM_ASSIGN)
                    ) {
                        if let Some(name) = child.child_text(NAME) {
                            pending.push(Visit::Declare {
                                name: name.to_owned(),
                                writable: node.kind() == VAR_DECL,
                            });
                        }
                    }
                    pending.push(Visit::Node(child));
                }
            }
        }
        pending[start..].reverse();
    }
    Ok(())
}

fn call_children(
    call: ast::Call,
    locals: &[(String, bool)],
    scope: &dyn Resolver,
    pending: &mut Vec<Visit>,
) -> Result<(), Error> {
    if let Some(callee) = call.callee() {
        if callee.segments().nth(1).is_some() {
            check_path(callee.syntax(), false, locals, scope)?;
        }
        let type_query = callee
            .name()
            .and_then(|name| name.strip_prefix('$'))
            .is_some_and(|name| {
                let name = name.to_ascii_lowercase();
                name == "bits" || crate::typing::system::is_array_query(&name)
            });
        if let Some(args) = call.args() {
            pending.extend(
                args.args()
                    .skip(usize::from(type_query))
                    .map(|arg| Visit::Node(arg.syntax().clone())),
            );
        }
    }
    Ok(())
}

fn check_path(
    node: &SyntaxNode,
    write: bool,
    locals: &[(String, bool)],
    scope: &dyn Resolver,
) -> Result<(), Error> {
    let Some(name) = node.child_text(PATH_NAME) else {
        return Ok(());
    };
    let local = locals.iter().rev().find(|(local, _)| local == name);
    let hierarchical = node.child_nodes(PATH_NAME).nth(1).is_some();
    let message = if write {
        if hierarchical && local.is_none() {
            "a constant function shall not assign a hierarchical name".into()
        } else if !local.is_some_and(|(_, writable)| *writable) {
            super::invalid_target(name)
        } else {
            return Ok(());
        }
    } else if local.is_some() {
        return Ok(());
    } else {
        match scope.constant_name(name) {
            ConstantName::Variable => crate::typing::expr::variable_read(name),
            ConstantName::Other if hierarchical => {
                "a constant function shall not read a hierarchical name".into()
            }
            _ => return Ok(()),
        }
    };
    Err((node.text_range(), message))
}
