//! Clocking blocks: what each block of an instance is clocked on and the
//! signals it samples and drives (IEEE 1800 clause 14).
//!
//! A declaration becomes a [`ClockingBlock`] of the instance: its event, the
//! default skews of its `default` item and its signals, each with the skews
//! its declaration writes and its default value. When a signal is sampled
//! and when it is driven is for the kernel to run. The default clocking
//! block of the instance (§14.11) is what a cycle delay waits for: a
//! `default clocking` declares it or `default clocking name;` names it, and
//! both are read once the whole body is, so the order of the items does not
//! matter. A second default in one module, a `default clocking` that names
//! no block and a cycle delay in a module with no default clocking block are
//! errors with the code `clocking`, each where it stands.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode};

use std::collections::HashMap;

use super::subroutine::later_of;
use super::{plan, Ctx, Elaborator, NonValueName};
use crate::design::{
    ClockingBlock, ClockingDirection, ClockingId, ClockingSignal, ClockingSkew, Code, Diagnostic,
    Edge, Expr, ExprId, ExprKind, InstanceId, Loc, ObjectId, ScopeId, Section, SkewDelay,
};
use crate::typing::scope::identifier_key;
use crate::typing::{DataType, Evaluator};

/// A claim to be the default clocking block of an instance (IEEE 1800
/// §14.11), in the order the body writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DefaultClaim {
    /// A block declared `default clocking`.
    Declared(ClockingId),
    /// `default clocking name;`, which names a block of the instance.
    Named(String),
}

/// An explicit clockvar binding, `tap = expression`, with where its type is
/// read.
pub(super) struct Binding {
    pub(super) expr: ExprId,
    pub(super) node: SyntaxNode,
    pub(super) loc: Loc,
    pub(super) scope: ScopeId,
    plan_scope: plan::ScopeId,
}

impl Elaborator<'_> {
    /// Keep the result type of a binding, as the typing layer reads it with
    /// the types of the hierarchical names resolved so far.
    pub(super) fn type_binding(
        &mut self,
        binding: &Binding,
        hierarchical: &[(SyntaxNode, DataType)],
    ) {
        let site = plan::Site {
            reference: Some(binding.loc),
            in_specparam: false,
            declaration: &|_, _| None,
        };
        let (ty, found) =
            self.clockvar_query(binding.plan_scope, site, hierarchical, |evaluator| {
                evaluator.type_of(&binding.node)
            });
        if ty == DataType::Error {
            self.clocking_types.remove(&binding.expr);
        } else {
            self.clocking_types.insert(binding.expr, ty);
        }
        self.report_clockvar_operands(binding.loc, found);
    }

    /// A clockvar and its uses need both the type left by a select and any
    /// error in its operands, including a select nested inside a binding.
    pub(super) fn clockvar_query<T>(
        &self,
        scope: plan::ScopeId,
        site: plan::Site<'_>,
        hierarchical: &[(SyntaxNode, DataType)],
        read: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> (T, Vec<Diagnostic>) {
        let lowered = plan::Lowered {
            hierarchical,
            ..self.lowered()
        };
        plan::inspect_expression_resolved(self.hierarchy, scope, site, lowered, |evaluator| {
            evaluator.recover_index_types = true;
            read(evaluator)
        })
    }

    /// Report the invalid operands the typing layer found in a binding or in
    /// the selects of a clockvar, at `within`, which lowering does not check.
    /// What lowering reported there stands alone, and so does a name that
    /// waits to resolve.
    pub(super) fn report_clockvar_operands(&mut self, within: Loc, found: Vec<Diagnostic>) {
        for diagnostic in found {
            if diagnostic.code == Code::Unsupported || self.reads_reference_at(diagnostic.loc) {
                continue;
            }
            if let Some(at) = diagnostic.loc.filter(|at| within.contains(*at)) {
                if !self.reversed_part_selects.contains(&at)
                    && !self.reported_in_apart_from_selects(at)
                {
                    self.error(Code::Clocking, at, diagnostic.message);
                }
            }
        }
    }

    /// A clocking block declaration (IEEE 1800 §14.11, §14.12, §14.13): the
    /// block the instance holds. Its event is an event control, as the one
    /// of a process; its `default` item gives the default skews; each other
    /// item gives its signals a direction and the skews written after it,
    /// `input #1step output #0 a;` being a signal of both directions, with
    /// a skew for each. A signal is bound to the expression of the instance
    /// written after `=`, and otherwise names a net or a variable of the
    /// scope (IEEE 1800 §14.5). A name the block
    /// declares twice, and a block whose name another declaration of the
    /// scope has, are errors at the later one. A concurrent assertion, a
    /// `property`, a `sequence` or a `let` written among the items is
    /// reported where it stands, as each is elsewhere.
    pub(super) fn clocking_declaration(&mut self, ctx: Ctx, decl: &ast::ClockingDecl) {
        let node = decl.syntax();
        let name = decl.name().map(str::to_owned);
        // `default clocking name ;` names a block; anything else declares one.
        if decl.is_default_reference() {
            let loc = self.name_loc(node);
            self.clocking_defaults.push((
                ctx.instance,
                loc,
                DefaultClaim::Named(name.unwrap_or_default()),
            ));
            return;
        }
        // Without its event the declaration is one the parser reported.
        let Some(written) = decl.event() else {
            return;
        };
        if self.has_syntax_error(node) {
            return;
        }
        let event = self.event_control(ctx, written.syntax());
        let mut default_input = None;
        let mut default_output = None;
        let mut signals = Vec::new();
        for item in decl.items() {
            let item_node = item.syntax();
            let direction = match (item.direction(), item.is_input_output()) {
                (_, true) => ClockingDirection::Inout,
                (Some("output"), _) => ClockingDirection::Output,
                (Some("inout"), _) => ClockingDirection::Inout,
                (Some(_), _) => ClockingDirection::Input,
                (None, _) => {
                    self.clocking_item_unread(item_node);
                    continue;
                }
            };
            let written_input = item.input_skew();
            let written_output = item.output_skew();
            let has_signals = item.signals().next().is_some();
            if let Some(broken) = Self::clocking_item_rule(&item, has_signals) {
                let loc = self.word_loc(item_node);
                self.error(
                    Code::Clocking,
                    loc,
                    format!("{broken} (IEEE 1800 clause 14)"),
                );
                continue;
            }
            // Each skew is the one of the keyword it follows.
            let input_skew = written_input.and_then(|skew| self.clocking_skew(ctx, &skew));
            let output_skew = written_output.and_then(|skew| self.clocking_skew(ctx, &skew));
            if item.is_default() {
                // `default input #1step output #0 ;` sets the skews alone.
                default_input = input_skew.or(default_input);
                default_output = output_skew.or(default_output);
                continue;
            }
            for written in item.signals() {
                let signal_node = written.syntax();
                let name_loc = self.name_loc(signal_node);
                let Some(name) = written.name() else { continue };
                // `\a ` is the identifier `a`.
                if signals.iter().any(|signal: &ClockingSignal| {
                    identifier_key(&signal.name) == identifier_key(name)
                }) {
                    self.error(
                        Code::Clocking,
                        name_loc,
                        format!(
                            "`{name}` is declared twice in one clocking block (IEEE 1800 clause 14)"
                        ),
                    );
                    continue;
                }
                // With `= expression` the expression is what the block
                // samples or drives, and the name needs no object of the
                // scope (IEEE 1800 §14.5).
                let value = written.value();
                let signal = match value {
                    Some(_) => None,
                    None => self
                        .resolve(ctx, name, name_loc)
                        .map(|object| self.signal_reference(object, name_loc)),
                };
                let default = value.map(|value| {
                    let expr = self.lower_expr(ctx, &value);
                    let binding = Binding {
                        expr,
                        loc: self.loc(&value),
                        node: value,
                        scope: ctx.scope,
                        plan_scope: ctx.plan_scope,
                    };
                    self.type_binding(&binding, &[]);
                    self.clocking_bindings.push(binding);
                    expr
                });
                signals.push(ClockingSignal {
                    name: name.to_owned(),
                    signal,
                    direction,
                    input_skew,
                    output_skew,
                    default,
                    loc: name_loc,
                });
            }
        }
        let id = self.builder.add_clocking_block(ClockingBlock {
            instance: ctx.instance,
            scope: ctx.scope,
            name: name.clone(),
            event,
            default_input,
            default_output,
            signals: signals.into_boxed_slice(),
            global: decl.is_global(),
            loc: self.word_loc(node),
        });
        if let Some(name) = &name {
            self.recheck_clocking_name(ctx, name, self.name_loc(node));
        }
        if decl.is_default() {
            self.clocking_defaults.push((
                ctx.instance,
                self.word_loc(node),
                DefaultClaim::Declared(id),
            ));
        }
    }

    /// The rule of the grammar (IEEE 1800 A.1.4) an item breaks that the
    /// parser reads all the same, as Verilator 5.054 refuses it with a
    /// syntax error.
    fn clocking_item_rule(item: &ast::ClockingItem, has_signals: bool) -> Option<&'static str> {
        let direction = item.direction();
        if item.is_default() {
            let input = direction == Some("input");
            let output = direction == Some("output") || item.is_input_output();
            let skewed = (!input || item.input_skew().is_some())
                && (!output || item.output_skew().is_some());
            return (has_signals || direction == Some("inout") || !skewed).then_some(
                "a `default` clocking item gives `input`, `output` or both, each with its \
                 skew, and names no signal",
            );
        }
        if !has_signals {
            return Some("a clocking item without `default` names its signals");
        }
        (direction == Some("inout") && item.input_skew().is_some())
            .then_some("an `inout` clocking signal takes no skew")
    }

    /// The net or the variable a clockvar names, as a reference to it.
    fn signal_reference(&mut self, object: ObjectId, loc: Loc) -> ExprId {
        self.builder.add_expr(Expr {
            kind: ExprKind::Ref(object),
            loc,
        })
    }

    /// Declares the name of a clocking block as the first pass reads it,
    /// so that every expression of the scope knows it, whatever the order
    /// of the items: the name is no value, and it is read through,
    /// `cb.a`, which is the name resolution's.
    pub(super) fn declare_clocking_name(&mut self, ctx: Ctx, decl: &ast::ClockingDecl) {
        let Some(name) = decl.name() else {
            return;
        };
        if decl.is_default_reference() {
            return;
        }
        let loc = self.name_loc(decl.syntax());
        let key = identifier_key(name);
        if let Some(previous) = self
            .design()
            .lookup(ctx.scope, name)
            .map(|id| self.design().object(id).loc)
        {
            let (later, first) = later_of(loc, previous);
            self.duplicate_object(name, later, first);
            return;
        }
        match self
            .non_value_names
            .get(&ctx.scope)
            .and_then(|names| names.get(key))
        {
            Some(NonValueName::Subroutine(previous)) => {
                let previous = self.design().subroutine(*previous).loc;
                let (later, first) = later_of(loc, previous);
                self.duplicate_object(name, later, first);
            }
            Some(NonValueName::Clocking(previous))
            | Some(NonValueName::Typedef {
                read: Some((previous, _)),
            }) => {
                let (later, first) = later_of(loc, *previous);
                self.duplicate_object(name, later, first);
            }
            // A block label reports the shared name itself.
            Some(NonValueName::Block(_)) => {}
            Some(_) => {
                self.duplicate_object(name, loc, loc);
            }
            None => {
                self.non_value_names
                    .entry(ctx.scope)
                    .or_default()
                    .insert(key.to_owned(), NonValueName::Clocking(loc));
            }
        }
    }

    /// The name of a block shares the namespace of the scope with every
    /// object, block label, instance and task of it (IEEE 1800 §14.2.1),
    /// so a second declaration of it is reported at the later one. The
    /// first pass declared the name; an object the body declares after it
    /// is known once the whole body is.
    fn recheck_clocking_name(&mut self, ctx: Ctx, name: &str, loc: Loc) {
        if let Some(previous) = self
            .design()
            .lookup(ctx.scope, name)
            .map(|id| self.design().object(id).loc)
        {
            let (later, first) = later_of(loc, previous);
            self.duplicate_object(name, later, first);
        }
    }

    /// A clocking skew (IEEE 1800 §14.4): an edge, a delay or both. `#1step`
    /// is the time check unit, and is the one `step` delay the language
    /// gives: `#2step` is an error at the delay, as Verilator 5.054 refuses
    /// it with a syntax error.
    fn clocking_skew(&mut self, ctx: Ctx, written: &ast::ClockingSkew) -> Option<ClockingSkew> {
        let edge = written.edge().map(|edge| match edge {
            "posedge" => Edge::Posedge,
            "negedge" => Edge::Negedge,
            _ => Edge::Both,
        });
        let node = written.syntax();
        let step = node
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .any(|token| token.kind() == IDENT && token.text() == "step");
        let Some(delay_node) = written.delay().map(|delay| delay.syntax().clone()) else {
            return edge.map(|edge| ClockingSkew {
                edge: Some(edge),
                delay: None,
            });
        };
        if step {
            let one = delay_node
                .descendant_tokens()
                .find(|token| token.kind() == INT_NUMBER)
                .is_none_or(|token| token.text() == "1");
            if !one {
                self.error(
                    Code::Clocking,
                    self.loc(&delay_node),
                    "the time unit of a clocking skew is `1step` alone (IEEE 1800 §14.4)"
                        .to_owned(),
                );
            }
            return Some(ClockingSkew {
                edge,
                delay: Some(SkewDelay::Step),
            });
        }
        let value = match ast::exprs(&delay_node).next() {
            Some(value) => self.lower_expr(ctx, &value),
            None => self.unread_expr(self.loc(&delay_node)),
        };
        Some(ClockingSkew {
            edge,
            delay: Some(SkewDelay::Delay(value)),
        })
    }

    /// An item a clocking block holds that is neither its `default` skews
    /// nor a signal: a concurrent assertion, a `property`, a `sequence` or
    /// a `let`, reported where it stands as each is elsewhere.
    fn clocking_item_unread(&mut self, node: &SyntaxNode) {
        let (section, what) = match node
            .children()
            .find(|child| {
                matches!(
                    child.kind(),
                    CONCURRENT_ASSERTION | PROPERTY_DECL | SEQUENCE_DECL | LET_DECL
                )
            })
            .map(|child| child.kind())
        {
            Some(CONCURRENT_ASSERTION) => (Section::Assertions, "a concurrent assertion"),
            Some(PROPERTY_DECL) => (Section::Assertions, "a property declaration"),
            Some(SEQUENCE_DECL) => (Section::Assertions, "a sequence declaration"),
            Some(LET_DECL) => (Section::SvExpressions, "a let declaration"),
            _ => (Section::Clocking, "an item of a clocking block"),
        };
        self.unsupported(section, self.loc(node), what);
    }

    /// Resolves the default clocking block of each instance and checks its
    /// cycle delays (IEEE 1800 §14.11): at most one default clocking block
    /// a module declares, and a cycle delay waits for the default clocking
    /// block of the module it stands in.
    pub(super) fn finish_clocking(&mut self) {
        let mut first: HashMap<InstanceId, ClockingId> = HashMap::new();
        for (instance, loc, claim) in std::mem::take(&mut self.clocking_defaults) {
            let id = match claim {
                DefaultClaim::Declared(id) => Some(id),
                DefaultClaim::Named(name) => {
                    let key = identifier_key(&name);
                    let found = self.design().clocking_blocks_of(instance).find(|&id| {
                        let block = self.design().clocking_block(id);
                        block.name.as_deref().map(identifier_key) == Some(key)
                    });
                    if found.is_none() {
                        self.error(
                            Code::Clocking,
                            loc,
                            format!(
                                "`{name}` names no clocking block of the module (IEEE 1800 §14.11)"
                            ),
                        );
                    }
                    found
                }
            };
            let Some(id) = id else { continue };
            match first.get(&instance) {
                Some(&previous) if previous != id => self.error(
                    Code::Clocking,
                    loc,
                    "only one default clocking block may be declared in a module (IEEE 1800 \
                     §14.11)"
                        .to_owned(),
                ),
                Some(_) => {}
                None => {
                    first.insert(instance, id);
                    self.builder.set_default_clocking(instance, id);
                }
            }
        }
        for (instance, loc) in std::mem::take(&mut self.cycle_delays) {
            if self.design().default_clocking_of(instance).is_none() {
                self.error(
                    Code::Clocking,
                    loc,
                    "a cycle delay waits for the default clocking block of its module, which \
                     declares none (IEEE 1800 §14.11)"
                        .to_owned(),
                );
            }
        }
    }
}
