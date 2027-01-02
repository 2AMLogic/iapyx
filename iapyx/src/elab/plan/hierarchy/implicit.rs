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

use std::collections::{HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode, GenerateKind, Item};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;

use super::const_fn::Declaration;
use super::{
    const_fn, generate_construct, instantiation_target, loc, visit_generate_names, Builder,
    Context, DefinitionKind, IndexRead, Plan, Scope, ScopeId, ScopeKind, ScopeSegment,
    StringCounts,
};
use crate::body_rules::{loop_variables, Rule};
use crate::connections::{match_connections, Reached};
use crate::design::{GateKind, Loc, Port};
use crate::elab::decl::automatic_lifetime;
use crate::elab::hierarchical::PathStart;
use crate::elab::{expr, items::gate_drives, ImplicitNets};
use crate::typing::data_type::DataType;
use crate::typing::scope::{identifier_key, Binding};
use crate::typing::{Evaluator, MapScope, Resolver, SELF};

impl Builder {
    /// Classify all pending replications against the same built hierarchy.
    /// A query must not itself declare a net or change what a later query
    /// sees. Only the next build visits the counts in source order.
    pub(super) fn settle_string_counts(&mut self, design: &Plan, cyclic: &StringCounts) {
        self.collect_reads(|builder| {
            builder.collect_calls(|builder| {
                for (scope, replication) in std::mem::take(&mut builder.awaited_counts) {
                    let mut cx = Context {
                        builder,
                        design,
                        scope,
                        in_specparam: false,
                    };
                    if cx.repeats_string(&replication) {
                        let at = loc(builder.file(scope), replication.text_range());
                        let key = (builder.scope_key(scope), at);
                        if !cyclic.contains(&key) {
                            builder.scopes[scope].scope.string_counts.insert(at);
                            builder.string_counts.insert(key);
                        }
                    }
                }
            })
        });
    }
}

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
                            self.implicit_operands(&target, ImplicitNets::Target);
                        }
                    }
                }
                GenerateKind::Item(Item::Instantiation(inst)) => {
                    let header = instantiation_target(inst)
                        .and_then(|name| self.builder.target(self.design, self.scope, &name))
                        .map(|(id, _)| {
                            let def = &self.design.definitions[id];
                            (
                                def.header_ports.0.as_slice(),
                                def.kind == DefinitionKind::Primitive,
                            )
                        });
                    connections(inst, header, &mut |node, context| {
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
        let state = &self.builder.scopes[self.scope];
        if state.declared_names.contains(key) || state.scope.implicit_nets.contains_key(key) {
            return;
        }
        let at = loc(file, node.text_range());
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
        let scope = &mut self.builder.scopes[self.scope].scope;
        scope.implicit_nets.insert(key.to_owned(), at);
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
                    if let Some(name) = expr::implicit_name(&node) {
                        self.declare_implicit(name, &node);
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
            .push((self.scope, replication.clone()));
        let at = loc(self.builder.file(self.scope), replication.text_range());
        let key = (self.builder.scope_key(self.scope), at);
        self.builder.string_counts.contains(&key)
    }

    fn repeats_string(&mut self, node: &SyntaxNode) -> bool {
        let replication = ast::Replication::from_syntax(node.clone());
        let Some(inner) = replication.operand() else {
            return false;
        };
        let hierarchical: Vec<_> = dotted_names(inner.syntax())
            .filter_map(|path| Some((path.clone(), self.hierarchical_type(&path)?)))
            .collect();
        !hierarchical.is_empty()
            && const_fn::inspect_in_building(self, &hierarchical, |evaluator| {
                evaluator.allows_runtime_count(inner.syntax())
            })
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
        let automatic = !target.blocks.is_empty()
            && self
                .builder
                .body_definition(target.id)
                .is_some_and(|id| self.design.definitions[id].automatic);
        let mut within = Context {
            builder: &mut *self.builder,
            design: self.design,
            scope: target.id,
            in_specparam: false,
        };
        const_fn::inspect_in_building(&mut within, &[], |evaluator| {
            if !target.blocks.is_empty() {
                return block_value_type(evaluator, &target.blocks, key, automatic);
            }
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
    ) -> Option<ValueScope> {
        let (first, rest) = parents.split_first()?;
        let name = identifier_key(&first.identifier);
        let builder = &*self.builder;
        let scope = |id: ScopeId| &builder.scopes[id].scope;
        if !from_root {
            let (visible, _) = builder.declaration(self.design, self.scope, name, Some(at));
            if visible.is_some_and(|(_, declared)| declared.is_object_name()) {
                return None;
            }
        }
        let starts = builder.path_starts(self.scope, from_root);
        'search: for start in starts {
            let local = start.is_local();
            let mut target = match start {
                PathStart::Local(id) | PathStart::Enclosing(id) => {
                    match ValueScope::planned(id).child(self, first) {
                        Child::Found(child) => child,
                        Child::Missing => continue,
                        Child::Invalid if !local => continue,
                        Child::Invalid | Child::Pending => return None,
                    }
                }
                PathStart::Nested { instance: id, .. } | PathStart::Module(id) => {
                    let ScopeKind::Instance { definition } = scope(id).kind else {
                        continue;
                    };
                    if !first.indices.is_empty()
                        || identifier_key(&self.design.definitions[definition].name) != name
                    {
                        continue;
                    }
                    ValueScope::planned(id)
                }
                PathStart::Root => ValueScope::planned(builder.top_named(first)?),
            };
            for segment in rest {
                // A member select ends the upward search too.
                if target.holds_object(self, identifier_key(&segment.identifier)) {
                    return None;
                }
                target = match target.child(self, segment) {
                    Child::Found(child) => child,
                    Child::Missing | Child::Invalid if !local => continue 'search,
                    _ => return None,
                };
            }
            if target.declares(self, key) {
                return Some(target);
            }
            if local
                || !matches!(
                    target.child(self, &ScopeSegment::new(key, [])),
                    Child::Missing
                )
            {
                return None;
            }
        }
        None
    }
}

/// A task, a function or a procedural block belongs to the hierarchy of
/// values (IEEE 1800 §9.3, §23.6), but does not create an instance or
/// generate scope.
struct ValueScope {
    id: ScopeId,
    /// The scopes entered inside `id`, outermost first: the declaration of
    /// a subroutine, which can only be the first, and blocks.
    blocks: Vec<SyntaxNode>,
}

enum Child {
    Found(ValueScope),
    Missing,
    /// A named array without the requested element, or an unnamed generate.
    Invalid,
    /// A generate control, an instance bound or a program body is not known.
    Pending,
}

impl ValueScope {
    fn planned(id: ScopeId) -> Self {
        Self {
            id,
            blocks: Vec::new(),
        }
    }

    fn child(&self, cx: &Context<'_>, segment: &ScopeSegment) -> Child {
        let builder = &*cx.builder;
        let scope = &builder.scopes[self.id].scope;
        let key = identifier_key(&segment.identifier);
        let bodies = if let Some(block) = self.blocks.last() {
            std::slice::from_ref(block)
        } else {
            if awaits_block(scope, key) {
                return Child::Pending;
            }
            if let Some(child) = builder.children_named(self.id, segment) {
                if builder.scopes[child]
                    .definition
                    .is_some_and(|id| cx.design.definitions[id].is_nested_program())
                {
                    return Child::Pending;
                }
                return if builder.scopes[child].scope.is_unnamed_generate() {
                    Child::Invalid
                } else {
                    Child::Found(Self::planned(child))
                };
            }
            if scope
                .children
                .iter()
                .any(|&child| identifier_key(builder.scopes[child].scope.identifier()) == key)
            {
                return Child::Invalid;
            }
            // A local definition without an implicit child still hides a
            // same-named instance outside this scope (§23.4).
            if builder.scopes[self.id]
                .definition
                .is_some_and(|id| cx.design.definitions[id].nested.contains_key(key))
            {
                return Child::Invalid;
            }
            if scope.declares_instance(key) {
                return Child::Pending;
            }
            if let Some(subroutine) = scope.subroutine(key) {
                return if segment.indices.is_empty() {
                    Child::Found(Self {
                        id: self.id,
                        blocks: vec![subroutine.clone()],
                    })
                } else {
                    Child::Invalid
                };
            }
            scope.processes.as_slice()
        };
        let Some(blocks) = super::super::blocks::named_block(bodies, key) else {
            return Child::Missing;
        };
        if !segment.indices.is_empty() {
            return Child::Invalid;
        }
        let mut child = self.blocks.clone();
        child.extend(blocks);
        Child::Found(Self {
            id: self.id,
            blocks: child,
        })
    }

    /// Whether this scope itself declares a value under `key`. Only such a
    /// declaration can complete a path through the scope.
    fn declares(&self, cx: &Context<'_>, key: &str) -> bool {
        self.declares_as(cx, key, Declaration::is_value_name)
    }

    /// Whether `key` names an object here, whose members a longer path
    /// would select. A function is a scope such a path goes through.
    fn holds_object(&self, cx: &Context<'_>, key: &str) -> bool {
        self.declares_as(cx, key, Declaration::is_object_name)
    }

    fn declares_as(&self, cx: &Context<'_>, key: &str, is: fn(&Declaration) -> bool) -> bool {
        if let Some(block) = self.blocks.last() {
            return block_declares(block, key);
        }
        let (visible, _) = cx.builder.declaration(cx.design, self.id, key, None);
        visible.is_some_and(|(owner, declared)| owner == self.id && is(&declared))
    }
}

/// The header of a scope that is a task or a function. A task declares its
/// ports and its body as a function does.
fn subroutine(block: &SyntaxNode) -> Option<ast::FunctionDecl> {
    matches!(block.kind(), TASK_DECL | FUNCTION_DECL)
        .then(|| ast::FunctionDecl::from_syntax(block.clone()))
}

/// The variable a function returns its result through, which its own scope
/// declares under its name (IEEE 1800 §13.4.1). A task and a void function
/// have none.
fn return_variable(function: &ast::FunctionDecl) -> Option<&str> {
    function.name().filter(|_| {
        function.syntax().kind() == FUNCTION_DECL && function.return_type() != Some("void")
    })
}

fn block_declares(block: &SyntaxNode, key: &str) -> bool {
    subroutine(block)
        .is_some_and(|function| return_variable(&function).map(identifier_key) == Some(key))
        || block_declarations(block)
            .flat_map(|decl| declared_items(&decl))
            .any(|item| item.child_text(NAME).map(identifier_key) == Some(key))
}

/// The declarations of a scope in source order: those of the header of a
/// subroutine or of a `for` loop (IEEE 1800 §12.7.1), then those of the body.
fn block_declarations(block: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> + '_ {
    block
        .child_nodes(ARG_LIST)
        .chain(block.child_nodes(FOR_SPEC))
        .chain(block.child_nodes(BLOCK_ITEM))
        .flat_map(|item| item.children())
}

/// The declarators of one declaration. A single direction declaration can
/// contain several TF_PORTs. Verilog-2005 writes the name directly on the
/// port, SystemVerilog inside its declarator.
fn declared_items(decl: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    let bare = decl.kind() == TF_PORT && decl.child_node(NAME).is_some();
    decl.child_nodes(DECL_ITEM)
        .chain(decl.child_nodes(PARAM_ASSIGN))
        .chain(bare.then(|| decl.clone()))
}

struct BlockNames<'a> {
    outer: &'a dyn Resolver,
    locals: MapScope,
}

impl Resolver for BlockNames<'_> {
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        self.locals.lookup(path).or_else(|| self.outer.lookup(path))
    }

    fn enclosing(&self) -> Option<&dyn Resolver> {
        Some(self.outer)
    }
}

/// Read a local in the hierarchy evaluator so that a reference to an
/// enclosing name uses the position of the reference (IEEE 1800 §23.9).
/// `base` is the type a variable declaration writes for all its names.
fn local_binding(
    evaluator: &mut Evaluator<'_>,
    decl: &SyntaxNode,
    base: Option<&DataType>,
    item: &SyntaxNode,
) -> Binding {
    match (decl.kind(), base) {
        (VAR_DECL, Some(base)) => Binding::variable(
            evaluator.with_dimensions(base, &ast::DeclItem::from_syntax(item.clone())),
        ),
        (PARAM_DECL, _) => {
            let ty = evaluator.type_in(decl);
            let assign = ast::ParamAssign::from_syntax(item.clone());
            evaluator
                .parameter(
                    &assign,
                    ty.as_ref(),
                    None,
                    ast::ParamDecl::from_syntax(decl.clone()).is_type(),
                )
                .map(|(_, binding)| binding)
                .unwrap_or_else(|| Binding::variable(DataType::Error))
        }
        _ => Binding::variable(DataType::Error),
    }
}

/// Bind the loop variables of a `foreach`, each an `int` of the scope of the
/// loop (IEEE 1800 §12.7.3). As in lowering, one with a name of the path of
/// the array declares nothing.
fn bind_foreach_variables(block: &SyntaxNode, locals: &mut MapScope) {
    let Some(written) = ast::ForeachStmt::cast(block.clone()) else {
        return;
    };
    let slots = written.loop_variable_slots();
    let refused = loop_variables(written.array().as_ref(), &slots);
    for name in slots.iter().flatten() {
        let of_array = refused
            .iter()
            .any(|(at, rule)| at == name && matches!(rule, Rule::LoopVariableOfArray));
        if !of_array {
            locals.insert(name.text(), Binding::variable(DataType::int()));
        }
    }
}

/// Type the declarations of nested scopes in source order. An earlier local
/// can supply a type or bound and hide an instance declaration of its name.
/// An argument has its completed type from the first of its declarations,
/// whichever of the direction and the variable stands first (§13.3, §23.9).
fn block_value_type(
    outer: &mut Evaluator<'_>,
    blocks: &[SyntaxNode],
    key: &str,
    mut automatic: bool,
) -> Option<DataType> {
    let mut scope = BlockNames {
        outer: outer.scope,
        locals: MapScope::new(),
    };
    for block in blocks {
        // The name of a block stands for the whole scope (§3.13), so it
        // hides an enclosing object even from what is written above it,
        // the header of a subroutine included.
        for (_, label) in ast::block_names(block) {
            if let Some(name) = label.first_token_text() {
                let unread = Binding::variable(DataType::Error);
                scope.locals.insert(name, unread);
            }
        }
        let mut arguments = HashMap::new();
        // The objects of a subroutine, which a label does not replace.
        let mut declared = HashSet::new();
        let routine = subroutine(block);
        if let Some(function) = &routine {
            // As in lowering's refuse_automatic, no hierarchical name can
            // reach an object of an automatic task or function (§6.21).
            automatic = automatic_lifetime(block).unwrap_or(automatic);
            if automatic {
                return None;
            }
            for (port, argument) in function.ports().zip(outer.argument_types(block)) {
                if let Some(name) = port.name() {
                    arguments
                        .entry(identifier_key(name).to_owned())
                        .or_insert(argument.ty.unwrap_or(DataType::Error));
                }
            }
            if let Some(name) = return_variable(function) {
                let ty = outer.in_scope(&scope).function_return_type(function);
                if identifier_key(name) == key && Some(block) == blocks.last() {
                    return Some(ty);
                }
                scope.locals.insert(name, Binding::variable(ty));
                declared.insert(identifier_key(name).to_owned());
            }
        }
        bind_foreach_variables(block, &mut scope.locals);
        for decl in block_declarations(block) {
            // The declarators share one type, read before any of them is
            // declared: `var type(a) a[2], s;` gives `s` the type of the
            // enclosing `a`.
            let base = (decl.kind() == VAR_DECL).then(|| {
                outer
                    .in_scope(&scope)
                    .type_in(&decl)
                    .unwrap_or_else(DataType::logic)
            });
            for item in declared_items(&decl) {
                let Some(name) = item.child_text(NAME) else {
                    continue;
                };
                // A second declaration completes an argument or the result.
                // An inner block can shadow either of them.
                if routine.is_some() && !declared.insert(identifier_key(name).to_owned()) {
                    continue;
                }
                let target = identifier_key(name) == key && Some(block) == blocks.last();
                let binding = if let Some(ty) = arguments.remove(identifier_key(name)) {
                    Binding::variable(ty)
                } else {
                    if target
                        && decl.kind() == VAR_DECL
                        && automatic_lifetime(&decl).unwrap_or(automatic)
                    {
                        return None;
                    }
                    if decl.kind() == PARAM_DECL {
                        // Lowering refuses a parameter its own type names.
                        let unread = Binding::variable(DataType::Error);
                        scope.locals.insert(name, unread);
                    }
                    local_binding(&mut outer.in_scope(&scope), &decl, base.as_ref(), &item)
                };
                if target {
                    return binding.ty().cloned();
                }
                scope.locals.insert(name, binding);
            }
        }
    }
    None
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
