//! Collect the first use that declares each scalar net before computing
//! parameter values and selecting generate branches (IEEE 1800 §6.10).
//! Only this scope's items are visited. A nested block gets its own pass
//! when it becomes active.

use iapyx_syntax::ast::{self, AstNode, GenerateKind, Item};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;

use super::{const_fn, instantiation_target, loc, Context, DefinitionKind};
use crate::connections::{match_connections, Reached};
use crate::design::{GateKind, Port};
use crate::elab::{expr, items::gate_drives, ImplicitNets};
use crate::typing::scope::identifier_key;

impl Context<'_> {
    pub(super) fn collect_implicit_nets(&mut self, items: &[GenerateKind]) {
        for item in items {
            match item {
                GenerateKind::Item(Item::Assign(assign)) => {
                    let file = &self.design.files[self.builder.file(self.scope)];
                    for pair in assign.syntax().child_nodes(NET_ASSIGN) {
                        if let Some(target) = pair
                            .child_node(LVALUE)
                            .and_then(|lhs| lhs.children().next())
                            .filter(|target| !file.rejects_assignment_target(target))
                        {
                            self.implicit_operands(&target, ImplicitNets::Target, false);
                        }
                    }
                }
                GenerateKind::Item(Item::Instantiation(inst)) => {
                    let target = instantiation_target(inst);
                    let nested = target
                        .as_ref()
                        .and_then(|name| self.builder.nested_target(self.design, self.scope, name));
                    let header = match nested {
                        Some((_, ports)) => Some((ports, false)),
                        None => target
                            .and_then(|name| self.design.definition(&name))
                            .map(|id| {
                                let def = &self.design.definitions[id];
                                (
                                    def.header_ports.0.as_slice(),
                                    def.kind == DefinitionKind::Primitive,
                                )
                            }),
                    };
                    connections(inst, header, &mut |node, context| {
                        self.implicit_operands(node, context, nested.is_some())
                    })
                }
                _ => {}
            }
        }
    }

    fn declare_implicit(&mut self, name: &str, node: &SyntaxNode, nested: bool) {
        let file = self.builder.file(self.scope);
        let key = identifier_key(name);
        let state = &self.builder.scopes[self.scope];
        if state.declared_names.contains(key) || state.scope.implicit_nets.contains_key(key) {
            return;
        }
        let at = loc(file, node.text_range());
        let allowed = self.design.default_nettype_at(file, at.start).is_some();
        if !allowed && !nested {
            return;
        }
        // A previous declaration of any kind stands for the name. One that
        // an enclosing scope makes later does not (IEEE 1800 §6.10).
        let mut around = state.scope.lexical_parent();
        while let Some(scope) = around {
            let (visible, _) = self.builder.declaration(self.design, scope, key, Some(at));
            let Some((owner, declared)) = visible else {
                break;
            };
            if !declared.is_later_name(self.builder.file(owner), at) {
                return;
            }
            around = self.builder.scopes[owner].scope.lexical_parent();
        }
        let scope = &mut self.builder.scopes[self.scope].scope;
        if nested {
            // There is no child whose connections lowering can read.
            // Keep the spelling and position, even under default_nettype
            // none so lowering can diagnose the use at the connection.
            scope.nested_net_uses.push((name.to_owned(), at));
        }
        if allowed {
            scope.implicit_nets.insert(key.to_owned(), at);
        }
    }

    /// Walk value operands, skipping names of callees, selected objects and
    /// constant operands. The order within a connection matters too.
    fn implicit_operands(&mut self, node: &SyntaxNode, context: ImplicitNets, nested: bool) {
        if node.contains_error_node() {
            return;
        }
        // Left-associative expressions can be arbitrarily deep. Visit their
        // children in source order without consuming one frame per operator.
        let mut pending = vec![node.clone()];
        while let Some(node) = pending.pop() {
            if context.operand(node.kind()) == ImplicitNets::None {
                continue;
            }
            let start = pending.len();
            match node.kind() {
                PATH_EXPR => {
                    if let Some(name) = expr::implicit_name(&node) {
                        self.declare_implicit(name, &node, nested);
                    }
                }
                STREAM_CONCAT if context == ImplicitNets::Target => {
                    crate::names::assigned_net_names(&node, &mut pending);
                }
                CALL => {
                    if let Some(args) = ast::Call::from_syntax(node.clone()).args() {
                        pending.extend(args.exprs().filter_map(|arg| arg.node().cloned()));
                    }
                }
                REPLICATION => {
                    let replication = ast::Replication::from_syntax(node.clone());
                    if let Some(inner) = replication.operand() {
                        // Only a string replication can introduce a net in its
                        // count. Lowering diagnoses any invalid operand types.
                        if node.language().is_systemverilog()
                            && const_fn::type_in_building(self, &node, |evaluator| {
                                Ok(evaluator.allows_runtime_count(inner.syntax()))
                            })
                            .found
                                == Some(true)
                        {
                            pending.extend(replication.count());
                        }
                        pending.push(inner.syntax().clone());
                    }
                }
                CAST_EXPR => pending.extend(ast::CastExpr::from_syntax(node.clone()).expression()),
                TYPED_ASSIGN_PATTERN => pending.extend(node.child_node(ASSIGN_PATTERN)),
                ASSIGN_PATTERN => {
                    pending.extend(ast::AssignPattern::from_syntax(node.clone()).values())
                }
                EXPR | PAREN_EXPR | UNARY_EXPR | BINARY_EXPR | CONDITIONAL_EXPR | CONCAT
                | MIN_TYP_MAX => {
                    pending.extend(ast::exprs(&node));
                }
                _ => {}
            }
            if context == ImplicitNets::Input {
                for select in expr::value_selects(&node) {
                    let mut bounds = ast::exprs(&select);
                    let indexed = select
                        .children_with_tokens()
                        .any(|token| matches!(token.kind(), PLUS_COLON | DASH_COLON));
                    if let Some(first) = bounds.next() {
                        if indexed || bounds.next().is_none() {
                            pending.push(first);
                        }
                    }
                }
            }
            pending[start..].reverse();
        }
    }
}

fn connections(
    inst: &ast::Instantiation,
    header: Option<(&[Port], bool)>,
    operands: &mut impl FnMut(&SyntaxNode, ImplicitNets),
) {
    let gate = inst
        .target()
        .filter(|_| inst.is_gate())
        .and_then(GateKind::from_name);
    let mut visit = |connection: &ast::PortConnection, driven| {
        if let Some(written) = connection.expr() {
            if let Some(node) = written.node() {
                operands(node, ImplicitNets::connection(driven));
            }
        }
    };
    for instance in inst.instances() {
        let Some(list) = instance.connections() else {
            continue;
        };
        if let Some(kind) = gate {
            let count = list.connections().count();
            for (index, connection) in list.connections().enumerate() {
                visit(&connection, gate_drives(kind, index, count));
            }
        } else if let Some((ports, primitive)) = header {
            // The ports of a primitive are connected by order or by name,
            // and its output is the first of them.
            if primitive && !list.connections().any(|connection| connection.is_named()) {
                for (index, connection) in list.connections().enumerate() {
                    visit(&connection, index == 0);
                }
                continue;
            }
            let names: Vec<_> = ports
                .iter()
                .map(|port| (!port.name.is_empty()).then(|| identifier_key(&port.name)))
                .collect();
            for matched in match_connections(&list, &names, identifier_key).connections {
                if let Reached::Port(index) = matched.target {
                    if matched.refusal().is_none() {
                        visit(
                            &matched.connection,
                            ports[index]
                                .direction
                                .is_some_and(|direction| direction.is_driven()),
                        );
                    }
                }
            }
        }
    }
}
