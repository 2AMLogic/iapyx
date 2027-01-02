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

use iapyx_syntax::ast::{self, AstNode, GenerateKind, Item};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;

use super::{
    const_fn, generate_construct, instantiation_target, loc, visit_generate_names, Builder,
    Context, DefinitionKind, IndexRead, Plan, Scope, ScopeId, ScopeKind, ScopeSegment,
};
use crate::connections::{match_connections, Reached};
use crate::design::{GateKind, Loc};
use crate::elab::hierarchical::{path_starts, PathStart};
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
        let settle = |builder: &mut Self| {
            let mut again = false;
            // A count can contain another replication that needs this
            // hierarchy, even when the count itself declares no net.
            while let Some((scope, replication)) = builder.awaited_counts.pop_front() {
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
                        self.implicit_operands(node, context);
                    })
                }
                _ => {}
            }
        }
    }

    fn declare_implicit(&mut self, name: &str, node: &SyntaxNode) -> bool {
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
            return false;
        }
        if self.design.default_nettype_at(file, at.start).is_none() {
            return false;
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
                return false;
            }
            around = self.builder.scopes[owner].scope.lexical_parent();
        }
        self.builder.scopes[self.scope]
            .scope
            .implicit_nets
            .insert(key.to_owned(), at);
        true
    }

    /// Walk value operands, skipping names of callees, selected objects and
    /// constant operands. Return whether a net was declared or moved to
    /// an earlier use. The order within a connection matters too.
    fn implicit_operands(&mut self, node: &SyntaxNode, context: ImplicitNets) -> bool {
        if node.contains_error_node() {
            return false;
        }
        let mut changed = false;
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
                        changed |= self.declare_implicit(name, &node);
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
        changed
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

/// A control that still needs a count can leave a block absent or select
/// its else branch provisionally. Neither should decide a path through
/// that name. Other paths can still supply the net the control needs.
fn awaits_block(scope: &Scope, name: &str) -> bool {
    if scope.incomplete_generates.is_empty() {
        return false;
    }
    scope
        .items
        .iter()
        .filter_map(generate_construct)
        .any(|node| {
            if !scope
                .incomplete_generates
                .iter()
                .any(|&range| node.text_range().contains_range(range))
            {
                return false;
            }
            let mut found = false;
            visit_generate_names(node, &mut |label, _| found |= identifier_key(label) == name);
            found
        })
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
            .push_back((self.scope, replication.clone()));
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
        self.builder.scopes[self.scope]
            .scope
            .string_counts
            .insert(at);
        // Remember the outer replication even if only a nested count
        // declares a net. On a retry the walk at the connection then
        // reaches both counts, and neither needs a second walk here.
        let key = (self.builder.scope_key(self.scope), at);
        self.builder.string_counts.insert(key)
            && self.implicit_operands(&count, ImplicitNets::Input)
    }

    /// The type of the object a hierarchical name leads to in the hierarchy
    /// as the pass built it, or the type a function it leads to returns.
    /// Lowering reports a member select, a missing declaration or an
    /// instance index that is no constant.
    fn hierarchical_type(&mut self, path: &SyntaxNode) -> Option<DataType> {
        let from_root = path.child_text(PATH_NAME) == Some("$root");
        let object = path.child_nodes(PATH_NAME).last()?;
        let mut segments = Vec::new();
        for child in path.children().skip(usize::from(from_root)) {
            // A select after the last name reads the object.
            if child.text_range().start >= object.text_range().start {
                break;
            }
            match child.kind() {
                PATH_NAME => segments.push(ScopeSegment::new(child.first_token_text()?, [])),
                SELECT => {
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
        let key = identifier_key(object.first_token_text()?);
        let at = loc(self.builder.file(self.scope), path.text_range());
        let target = self.value_scope(from_root, &segments, key, at)?;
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

    /// Find the scope declaring the last name by the same search as
    /// lowering (IEEE 1800 §23.6, §23.8). Only a defparam can prefer an
    /// enclosing instance to a local generate block of the same name.
    fn value_scope(
        &self,
        from_root: bool,
        parents: &[ScopeSegment],
        key: &str,
        at: Loc,
    ) -> Option<ScopeId> {
        let (first, rest) = parents.split_first()?;
        let name = identifier_key(&first.identifier);
        let builder = &*self.builder;
        let scope = |id: ScopeId| &builder.scopes[id].scope;
        let has_child = |id, name: &str| {
            scope(id)
                .children
                .iter()
                .any(|&child| identifier_key(scope(child).identifier()) == name)
        };
        // A generate block can see outer declarations, but only its own
        // objects and functions can complete a value path through it.
        let declares = |id, name: &str| {
            let (visible, _) = builder.declaration(self.design, id, name, None);
            visible.is_some_and(|(owner, decl)| owner == id && decl.is_value_name())
        };
        if !from_root {
            let (visible, _) = builder.declaration(self.design, self.scope, name, Some(at));
            if visible.is_some_and(|(_, declared)| declared.is_value_name()) {
                return None;
            }
        }
        let starts = path_starts(
            self.scope,
            from_root,
            |id| scope(id).lexical_parent(),
            |id| scope(id).parent,
        );
        for start in starts {
            let head = match start {
                PathStart::Local(id) | PathStart::Enclosing(id) => {
                    if awaits_block(scope(id), name) {
                        return None;
                    }
                    let Some(child) = builder.children_named(id, first) else {
                        // A local array of this name with no such element
                        // still decides the path.
                        if matches!(start, PathStart::Local(_)) && has_child(id, name) {
                            return None;
                        }
                        continue;
                    };
                    child
                }
                PathStart::Module(id) => {
                    let ScopeKind::Instance { definition } = scope(id).kind else {
                        continue;
                    };
                    if !first.indices.is_empty()
                        || identifier_key(&self.design.definitions[definition].name) != name
                    {
                        continue;
                    }
                    id
                }
                PathStart::Root => builder.top_named(first)?,
            };
            let named = |&id: &ScopeId| !scope(id).is_unnamed_generate();
            let mut target = Some(head).filter(named);
            for segment in rest {
                let Some(id) = target else { break };
                let name = identifier_key(&segment.identifier);
                if awaits_block(scope(id), name) {
                    return None;
                }
                target = builder.children_named(id, segment).filter(named);
                // A member select ends the upward search too.
                if target.is_none() && declares(id, name) {
                    return None;
                }
            }
            if let Some(id) = target {
                if declares(id, key) {
                    return Some(id);
                }
                if has_child(id, key) || awaits_block(scope(id), key) {
                    return None;
                }
            }
            if matches!(start, PathStart::Local(_)) {
                return None;
            }
        }
        None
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
