//! Collect the first use that declares each scalar net before computing
//! parameter values and selecting generate branches (IEEE 1800 §6.10).
//! Only this scope's items are visited. A nested block gets its own pass
//! when it becomes active.
//!
//! The count of a replication declares a net only where the replication
//! repeats a string (IEEE 1800-2017 §6.16). A hierarchical name in the
//! repeated value has no type until the scope it leads to is built, which
//! is after the scope that writes it was read. Such a replication waits
//! for the end of the pass. Where its count then declares a net, the
//! hierarchy is built again with the net declared where it is written, so
//! the type queries after it read it.

use std::collections::{BTreeSet, HashSet};

use iapyx_syntax::ast::{self, AstNode, GenerateKind, Item};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;

use super::{
    const_fn, instantiation_target, loc, Builder, Context, DefinitionKind, Defparam, IndexRead,
    Plan, ScopeSegment,
};
use crate::connections::{match_connections, Reached};
use crate::design::{GateKind, Loc};
use crate::elab::{expr, items::gate_drives, ImplicitNets};
use crate::typing::data_type::DataType;
use crate::typing::scope::{identifier_key, Binding};
use crate::typing::SELF;

impl Builder {
    /// Reads each replication that waited for the hierarchy of this pass.
    /// Says whether a count declared a net this pass did not declare where
    /// the count is written: the pass is then run again, with that
    /// replication known to repeat a string. The parameters and functions
    /// the reads meet are no part of what the pass read.
    pub(super) fn settle_string_counts(&mut self, design: &Plan) -> bool {
        let awaited = std::mem::take(&mut self.awaited_counts);
        let settle = |builder: &mut Self| {
            let mut again = false;
            for (scope, replication) in awaited {
                let mut cx = Context {
                    builder,
                    design,
                    scope,
                    in_specparam: false,
                };
                again |= cx.settle_string_count(&replication);
            }
            again
        };
        let ((again, _), _) = self.collect_reads(|builder| builder.collect_calls(settle));
        again
    }
}

impl Context<'_> {
    pub(super) fn collect_implicit_nets(&mut self, items: &[GenerateKind]) {
        for item in items {
            match item {
                GenerateKind::Item(Item::Assign(assign)) => {
                    for pair in assign.syntax().child_nodes(NET_ASSIGN) {
                        if let Some(target) = pair
                            .child_node(LVALUE)
                            .and_then(|lhs| lhs.children().next())
                        {
                            self.implicit_operands(&target, ImplicitNets::Target);
                        }
                    }
                }
                GenerateKind::Item(Item::Instantiation(inst)) => {
                    connections(self.design, inst, &mut |node, context| {
                        self.implicit_operands(node, context)
                    })
                }
                _ => {}
            }
        }
    }

    fn declare_implicit(&mut self, name: &str, node: &SyntaxNode) {
        let file = self.builder.file(self.scope);
        let key = identifier_key(name);
        let at = loc(file, node.text_range());
        let state = &self.builder.scopes[self.scope];
        // The first use in the source declares the net. A count that waited
        // for the hierarchy is read after the uses that follow it.
        let earlier = |declared: &Loc| declared.start <= at.start;
        if state.declared_names.contains(key)
            || state.scope.implicit_nets.get(key).is_some_and(earlier)
        {
            return;
        }
        if self.design.default_nettype_at(file, at.start).is_none() {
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
        self.builder.scopes[self.scope]
            .scope
            .implicit_nets
            .insert(key.to_owned(), at);
    }

    /// Walk value operands, skipping names of callees, selected objects and
    /// constant operands. The order within a connection matters too.
    fn implicit_operands(&mut self, node: &SyntaxNode, context: ImplicitNets) {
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
                    if let Some(name) =
                        expr::simple_name(&node).filter(|name| !name.starts_with('$'))
                    {
                        self.declare_implicit(name, &node);
                    }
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
                            && (const_fn::type_in_building(self, &node, |evaluator| {
                                Ok(evaluator.allows_runtime_count(inner.syntax()))
                            })
                            .found
                                == Some(true)
                                || self.awaits_hierarchical_string(&node, inner.syntax()))
                        {
                            pending.extend(replication.count());
                        }
                        pending.push(inner.syntax().clone());
                    }
                }
                CAST_EXPR => pending.extend(ast::CastExpr::from_syntax(node.clone()).expression()),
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

/// The hierarchical names written in `node`, the callee of a call among
/// them: the paths of several names. One whose first name is an object of
/// the scope is a member select, which [`Context::hierarchical_type`]
/// leaves out.
fn dotted_names(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    node.descendants()
        .filter(|path| path.kind() == PATH_EXPR && path.child_nodes(PATH_NAME).nth(1).is_some())
}

impl Context<'_> {
    /// Whether an earlier pass found that `replication` repeats a string a
    /// hierarchical name of `inner` holds. One with such a name waits for
    /// the end of this pass either way, where the hierarchy of this pass
    /// says what the name holds.
    fn awaits_hierarchical_string(&mut self, replication: &SyntaxNode, inner: &SyntaxNode) -> bool {
        if dotted_names(inner).next().is_none() {
            return false;
        }
        self.builder
            .awaited_counts
            .push((self.scope, replication.clone()));
        let at = loc(self.builder.file(self.scope), replication.text_range());
        let key = (self.builder.scope_key(self.scope), at);
        self.builder.string_counts.contains(&key)
    }

    /// Reads a replication that waited for the hierarchy, now that the pass
    /// has built it. One that repeats a string is recorded in its scope for
    /// lowering, and its count is read as where it is written. Says whether
    /// that declared a net, or moved one that a later use had declared to
    /// the count: the type queries of this pass did not see it there.
    fn settle_string_count(&mut self, node: &SyntaxNode) -> bool {
        let replication = ast::Replication::from_syntax(node.clone());
        let (Some(count), Some(inner)) = (replication.count(), replication.operand()) else {
            return false;
        };
        let hierarchical: Vec<(SyntaxNode, DataType)> = dotted_names(inner.syntax())
            .filter_map(|path| Some((path.clone(), self.hierarchical_type(&path)?)))
            .collect();
        if hierarchical.is_empty()
            || !const_fn::inspect_in_building(self, &hierarchical, |evaluator| {
                evaluator.allows_runtime_count(inner.syntax())
            })
        {
            return false;
        }
        let at = loc(self.builder.file(self.scope), node.text_range());
        let scope = &mut self.builder.scopes[self.scope].scope;
        scope.string_counts.insert(at);
        let declared = scope.implicit_nets.clone();
        self.implicit_operands(&count, ImplicitNets::Input);
        let key = (self.builder.scope_key(self.scope), at);
        self.builder.scopes[self.scope].scope.implicit_nets != declared
            && self.builder.string_counts.insert(key)
    }

    /// The type of the object a hierarchical name leads to in the hierarchy
    /// as the pass built it, or the type a function it leads to returns.
    /// The names before the last are found as those of a defparam target
    /// are (IEEE 1800 §23.6, §23.8), and the last is a declaration of the
    /// scope they lead to. `None` for a member select, for a name that
    /// leads to no such declaration, and for one whose instance index is no
    /// constant: lowering reports each.
    fn hierarchical_type(&mut self, path: &SyntaxNode) -> Option<DataType> {
        let file = self.builder.file(self.scope);
        let from_root =
            ast::PathExpr::cast(path.clone()).is_some_and(|path| path.name() == Some("$root"));
        let object = path.child_nodes(PATH_NAME).last()?;
        let mut segments = Vec::new();
        let mut names = Vec::new();
        for child in path.children() {
            match child.kind() {
                PATH_NAME => {
                    segments.push(ScopeSegment::new(child.first_token_text()?, []));
                    names.push(child.text_range());
                }
                // A select after the last name reads the object.
                SELECT if child.text_range().start < object.text_range().start => {
                    let mut indices = ast::exprs(&child);
                    let (Some(index), None) = (indices.next(), indices.next()) else {
                        return None;
                    };
                    let value = const_fn::expression(self, &index, None, SELF).value;
                    let IndexRead::Index(index) = super::super::element_index(&index, &value)
                    else {
                        return None;
                    };
                    segments.last_mut()?.indices.push(i128::from(index));
                }
                _ => {}
            }
        }
        let first = segments.first()?;
        if !from_root {
            let (visible, later) = self.builder.declaration(
                self.design,
                self.scope,
                identifier_key(&first.identifier),
                None,
            );
            if visible
                .or(later)
                .is_some_and(|(_, declared)| declared.is_value_name())
            {
                return None;
            }
        }
        let (object, parents) = segments.split_last()?;
        if parents.len() <= usize::from(from_root) {
            return None;
        }
        let name = object.identifier.clone();
        let parents = parents.to_vec();
        let reference = Defparam {
            ran: HashSet::new(),
            scope: self.scope,
            gone: false,
            reads: BTreeSet::new(),
            from_root,
            segments,
            names,
            expr: path.clone(),
            node: path.clone(),
            file,
        };
        let target = self
            .builder
            .defparam_target_scope(self.design, &reference, &parents)
            .ok()?;
        // A generate block reads the names around it, which are no part of
        // the hierarchical name.
        let key = identifier_key(&name);
        let (visible, later) = self.builder.declaration(self.design, target, key, None);
        if visible.or(later)?.0 != target {
            return None;
        }
        let mut within = Context {
            builder: &mut *self.builder,
            design: self.design,
            scope: target,
            in_specparam: false,
        };
        const_fn::inspect_in_building(&mut within, &[], |evaluator| {
            match evaluator.scope.lookup(&[key])? {
                Binding::Function(function) => Some(evaluator.function_return_type(&function)),
                binding => binding.ty().cloned(),
            }
        })
        .filter(|ty| *ty != DataType::Error)
    }
}

fn connections(
    design: &Plan,
    inst: &ast::Instantiation,
    operands: &mut impl FnMut(&SyntaxNode, ImplicitNets),
) {
    let gate = inst
        .target()
        .filter(|_| inst.is_gate())
        .and_then(GateKind::from_name);
    let definition = instantiation_target(inst)
        .and_then(|name| design.definition(&name))
        .map(|id| &design.definitions[id]);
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
        } else if let Some(def) = definition {
            // The ports of a primitive are connected by order or by name,
            // and its output is the first of them.
            if def.kind == DefinitionKind::Primitive
                && !list.connections().any(|connection| connection.is_named())
            {
                for (index, connection) in list.connections().enumerate() {
                    visit(&connection, index == 0);
                }
                continue;
            }
            let ports = &def.header_ports.0;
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
