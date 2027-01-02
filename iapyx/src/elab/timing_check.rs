//! System timing checks: what a specify block verifies at the ports of an
//! instance (IEEE 1364-2005 clause 15; IEEE 1800 clause 31).
//!
//! A check becomes a [`TimingCheck`] of the instance: its events as
//! references to the ports of the instance, its limits as the constant
//! expressions it writes and its notifier as the variable it names. When a
//! check is violated, and what a negative limit delays, is the kernel's to
//! run; a check that breaks a rule of clause 31 is reported here and kept
//! out of the design.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;
use iapyx_value::Bit;

use super::decl::ConstantSite;
use super::plan::Value;
use super::specify::{End, SpecifyConstant, Written};
use super::{expr, Ctx, Elaborator};
use crate::design::{
    BinaryOp, Callee, CastForm, Code, Edge, EdgeTransition, Element, ExprId, ExprKind, Loc,
    ObjKind, ObjectId, Section, Select, SubroutineKind, TimingCheck,
    TimingCheckArgument as Argument, TimingCheckCondition, TimingCheckEdge, TimingCheckEvent,
    TimingCheckKind, UnaryOp,
};
use crate::typing::system::takes_value;

/// Where a condition has no value, and what stands there.
enum NoValue {
    /// A call of a system task, which the lowering of the call reports.
    SystemTask,
    /// A named event that stands where a value is taken, and which it is.
    Event(Loc, String),
}

/// What an expression gives.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gives {
    Value,
    /// An event, or an array of events with this many dimensions.
    Events(usize),
}

/// The arguments of a check as they are read, each by what it is.
#[derive(Default)]
struct Arguments {
    reference: Option<TimingCheckEvent>,
    data: Option<TimingCheckEvent>,
    limits: Vec<ExprId>,
    threshold: Option<ExprId>,
    notifier: Option<ObjectId>,
    timestamp_condition: Option<ExprId>,
    timecheck_condition: Option<ExprId>,
    delayed_reference: Option<ExprId>,
    delayed_data: Option<ExprId>,
    event_based: Option<ExprId>,
    remain_active: Option<ExprId>,
}

impl Elaborator<'_> {
    /// A system timing check of a specify block (IEEE 1364-2005 clause 15;
    /// IEEE 1800 clause 31): the check the instance holds. Its arguments are
    /// those A.7.5.1 gives the check, its events are transitions of ports of
    /// the module (A.7.5.3), its limits are constants (§31.2) that are
    /// negative only where the check takes that, and its notifier is a
    /// variable (§31.6). A check that breaks one of these is reported and
    /// gives the instance none, and so does one that holds an expression
    /// elaboration does not read.
    pub(super) fn timing_check(&mut self, ctx: Ctx, check: &ast::TimingCheck) {
        let Some(name) = check.name() else { return };
        let name_loc = self.word_loc(check.syntax());
        let Some(kind) = TimingCheckKind::from_name(name) else {
            self.error(
                Code::TimingCheck,
                name_loc,
                format!(
                    "`{name}` is no system timing check: a specify block holds the checks of \
                     IEEE 1800 §31.2 and no system task"
                ),
            );
            return;
        };
        // A check without its own parentheses or its `;`, or with an error
        // inside it, is the parser's to report, and what is left of it is not
        // read as a check.
        let Some(written) = check.args() else { return };
        if !check.is_terminated() || self.has_syntax_error(check.syntax()) {
            return;
        }
        // Every error from here on is one of this check.
        let errors = self.error_attempts;
        if !self.check_arguments(kind, &written, name_loc) {
            return;
        }
        let mut read = Arguments::default();
        let mut whole = true;
        for (argument, written) in kind.arguments().iter().zip(&written) {
            if let Some(written) = written {
                whole &= self
                    .timing_check_argument(ctx, kind, *argument, written, &mut read)
                    .is_some();
            }
        }
        let Some(reference) = read.reference else {
            return;
        };
        if !whole || errors != self.error_attempts {
            return;
        }
        let loc = self.loc(check.syntax());
        self.builder.add_timing_check(TimingCheck {
            instance: ctx.instance,
            scope: ctx.scope,
            kind,
            reference,
            data: read.data,
            limits: read.limits.into_boxed_slice(),
            threshold: read.threshold,
            notifier: read.notifier,
            timestamp_condition: read.timestamp_condition,
            timecheck_condition: read.timecheck_condition,
            delayed_reference: read.delayed_reference,
            delayed_data: read.delayed_data,
            event_based: read.event_based,
            remain_active: read.remain_active,
            loc,
        });
    }

    /// Whether the check is given the arguments its syntax has (IEEE 1800
    /// A.7.5.1): not one too many, each it needs, and a threshold of `$width`
    /// wherever a comma follows the limit (§31.4.4). The first that is wrong
    /// is reported.
    fn check_arguments(
        &mut self,
        kind: TimingCheckKind,
        written: &[Option<ast::TimingCheckArg>],
        name_loc: Loc,
    ) -> bool {
        let name = kind.name();
        let takes = kind.arguments();
        let missing = takes.iter().enumerate().find(|(index, argument)| {
            argument.is_required() && !matches!(written.get(*index), Some(Some(_)))
        });
        if let Some((index, argument)) = missing {
            self.error(
                Code::TimingCheck,
                name_loc,
                format!(
                    "`{name}` is given no {} as its argument {} (IEEE 1800 A.7.5.1)",
                    argument.name(),
                    index + 1
                ),
            );
            return false;
        }
        if written.len() > takes.len() {
            let at = written[takes.len()]
                .as_ref()
                .map_or(name_loc, |argument| self.loc(argument.syntax()));
            self.error(
                Code::TimingCheck,
                at,
                format!(
                    "`{name}` takes at most {} arguments (IEEE 1800 A.7.5.1), and this one gives \
                     {}",
                    takes.len(),
                    written.len()
                ),
            );
            return false;
        }
        let threshold = takes
            .iter()
            .position(|argument| *argument == Argument::Threshold);
        if threshold.is_some_and(|index| matches!(written.get(index), Some(None))) {
            self.error(
                Code::TimingCheck,
                name_loc,
                format!(
                    "the threshold of `{name}` can be left out only with the notifier after it: \
                     write `0` for none (IEEE 1800 §31.4.4)"
                ),
            );
            return false;
        }
        true
    }

    /// Reads one argument that is given into its place. `None` when it is
    /// reported.
    fn timing_check_argument(
        &mut self,
        ctx: Ctx,
        kind: TimingCheckKind,
        argument: Argument,
        written: &ast::TimingCheckArg,
        read: &mut Arguments,
    ) -> Option<()> {
        match argument {
            Argument::Reference => {
                read.reference = Some(self.timing_check_event(ctx, kind, argument, written)?);
                return Some(());
            }
            Argument::Data => {
                read.data = Some(self.timing_check_event(ctx, kind, argument, written)?);
                return Some(());
            }
            _ => {}
        }
        if let Some(edge) = written.edge() {
            self.error(
                Code::TimingCheck,
                self.loc(written.syntax()),
                format!(
                    "`{edge}` qualifies an event of a timing check alone (IEEE 1800 A.7.5.3), and \
                     this argument is the {} of `{}`",
                    argument.name(),
                    kind.name()
                ),
            );
            return None;
        }
        let value = self.argument_value(written)?;
        match argument {
            Argument::Reference | Argument::Data => {}
            Argument::Limit | Argument::SignedLimit | Argument::Offset => {
                let limit = self.timing_check_constant(ctx, kind, argument, &value)?;
                read.limits.push(limit);
            }
            Argument::Threshold => {
                read.threshold = Some(self.timing_check_constant(ctx, kind, argument, &value)?);
            }
            Argument::EventBasedFlag => {
                read.event_based = Some(self.timing_check_constant(ctx, kind, argument, &value)?);
            }
            Argument::RemainActiveFlag => {
                read.remain_active = Some(self.timing_check_constant(ctx, kind, argument, &value)?);
            }
            Argument::Notifier => read.notifier = Some(self.notifier(ctx, &value)?),
            Argument::TimestampCondition => {
                read.timestamp_condition = Some(self.check_condition(ctx, kind, argument, &value)?);
            }
            Argument::TimecheckCondition => {
                read.timecheck_condition = Some(self.check_condition(ctx, kind, argument, &value)?);
            }
            Argument::DelayedReference => {
                read.delayed_reference = Some(self.delayed_signal(ctx, &value)?);
            }
            Argument::DelayedData => {
                read.delayed_data = Some(self.delayed_signal(ctx, &value)?);
            }
        }
        Some(())
    }

    /// The value of an argument or the signal of an event. `None` for one the
    /// parser found no expression for, which it reported.
    fn argument_value(&mut self, written: &ast::TimingCheckArg) -> Option<SyntaxNode> {
        let Some(value) = written.value() else {
            self.unsupported(
                Section::Specify,
                self.loc(written.syntax()),
                "an argument of a timing check",
            );
            return None;
        };
        (!value.text().is_empty()).then_some(value)
    }

    /// An event of a check (IEEE 1800 A.7.5.3): its edge, the port it is a
    /// transition of and its condition. `$period` and `$width` derive their
    /// data event from the edge of the reference event, so it names one
    /// (§31.4.4, §31.4.5), and the reference event of `$nochange` opens a
    /// window for the level after a `posedge` or a `negedge` (§31.4.6).
    fn timing_check_event(
        &mut self,
        ctx: Ctx,
        kind: TimingCheckKind,
        argument: Argument,
        written: &ast::TimingCheckArg,
    ) -> Option<TimingCheckEvent> {
        let edge = match written.edge_specifier() {
            Some(list) => Some(TimingCheckEdge::Transitions(
                list.descriptors()
                    .filter_map(|descriptor| transition(descriptor.text()))
                    .collect(),
            )),
            None => written.edge().and_then(|keyword| match keyword {
                "posedge" => Some(TimingCheckEdge::Edge(Edge::Posedge)),
                "negedge" => Some(TimingCheckEdge::Edge(Edge::Negedge)),
                "edge" => Some(TimingCheckEdge::Edge(Edge::Both)),
                _ => None,
            }),
        };
        let needs = match (kind, argument, &edge) {
            (TimingCheckKind::Period | TimingCheckKind::Width, Argument::Reference, None) => {
                Some("must name an edge")
            }
            (
                TimingCheckKind::NoChange,
                Argument::Reference,
                None | Some(TimingCheckEdge::Transitions(_) | TimingCheckEdge::Edge(Edge::Both)),
            ) => Some("must be a `posedge` or a `negedge`"),
            _ => None,
        };
        if let Some(needs) = needs {
            self.error(
                Code::TimingCheck,
                self.loc(written.syntax()),
                format!(
                    "the reference event of `{}` {needs} (IEEE 1800 {})",
                    kind.name(),
                    kind.clause()
                ),
            );
            return None;
        }
        let value = self.argument_value(written)?;
        let signal = self.check_signal(ctx, &value, End::Event)?;
        let condition = match written.condition() {
            Some(written) => {
                let expr = self.check_condition(ctx, kind, argument, &written)?;
                if let Some(test) = self.scalar_condition(expr, &written) {
                    self.builder
                        .specify_facts()
                        .timing_conditions
                        .insert(expr, test);
                }
                Some(expr)
            }
            None => None,
        };
        Some(TimingCheckEvent {
            edge,
            signal,
            condition,
        })
    }

    /// Recognize the scalar forms of §31.7 while the spelling of the
    /// constant is available. Any other expression is itself the signal.
    fn scalar_condition(&self, expr: ExprId, written: &SyntaxNode) -> Option<TimingCheckCondition> {
        use BinaryOp::{CaseEq, CaseNe, Eq, Ne};
        match self.design().expr(expr).kind {
            ExprKind::Unary {
                op: UnaryOp::BitNot,
                operand,
            } => Some(TimingCheckCondition {
                signal: operand,
                active: Bit::Zero,
                unknown_enables: false,
            }),
            ExprKind::Binary {
                op: op @ (Eq | Ne | CaseEq | CaseNe),
                lhs,
                ..
            } => {
                let mut outer = written.clone();
                while matches!(outer.kind(), EXPR | PAREN_EXPR) {
                    outer = outer.child_after_attributes()?;
                }
                let ast::Expr::Node(ast::ExprKind::Number(number)) =
                    ast::all_exprs(outer).nth(1)?
                else {
                    return None;
                };
                let digit = match (number.size(), number.base(), number.digits()) {
                    (None, None, None) => number.text().trim(),
                    (None | Some("1"), Some("'b" | "'B"), Some(digit)) => digit,
                    _ => return None,
                };
                let one = match digit {
                    "0" => false,
                    "1" => true,
                    _ => return None,
                };
                let high = one == matches!(op, Eq | CaseEq);
                Some(TimingCheckCondition {
                    signal: lhs,
                    active: if high { Bit::One } else { Bit::Zero },
                    unknown_enables: matches!(op, Eq | Ne),
                })
            }
            _ => None,
        }
    }

    /// A signal a check names, `clk`, `d[1]` or `d[3:0]` (IEEE 1800 A.7.3).
    fn check_signal(&mut self, ctx: Ctx, value: &SyntaxNode, end: End) -> Option<ExprId> {
        let loc = self.loc(value);
        let operand = operand(value);
        let Some(path) =
            ast::PathExpr::cast(operand).filter(|path| !path.is_system() && path.name().is_some())
        else {
            let what = match end {
                End::Delayed => "a delayed signal",
                _ => "an event",
            };
            self.error(
                Code::TimingCheck,
                loc,
                format!(
                    "{what} of a timing check names a signal, and this is an expression (IEEE \
                     1800 A.7.5.2, A.7.5.3)"
                ),
            );
            return None;
        };
        if path.segments().count() > 1 {
            self.unsupported(
                Section::Specify,
                loc,
                "a hierarchical name as a signal of a timing check",
            );
            return None;
        }
        let mut selects = path.selects();
        let select = selects.next();
        // A.7.3 gives the signal of an event one constant range, and A.7.5.2
        // a delayed signal one index.
        let second = selects.next();
        let refused = second.as_ref().or(select
            .as_ref()
            .filter(|select| end == End::Delayed && ast::exprs(select).count() > 1));
        if let Some(refused) = refused {
            let takes = match end {
                End::Delayed => "a delayed signal of a timing check takes one bit select",
                _ => "a signal of a timing check takes one select",
            };
            self.error(
                Code::TimingCheck,
                self.loc(refused),
                format!("{takes} (IEEE 1800 A.7.5.2, A.7.3)"),
            );
            return None;
        }
        let name_loc = path
            .syntax()
            .child_node(PATH_NAME)
            .map_or(loc, |name| self.loc(&name));
        let written = Written {
            name: path.name()?,
            name_loc,
            select,
            loc,
        };
        let (signal, _) = self.specify_signal(ctx, &written, end)?;
        Some(signal)
    }

    fn delayed_signal(&mut self, ctx: Ctx, value: &SyntaxNode) -> Option<ExprId> {
        self.check_signal(ctx, value, End::Delayed)
    }

    /// A limit, an offset, a threshold or a flag: a constant expression that
    /// may read specparams (IEEE 1800 §31.2). A limit and a threshold are not
    /// negative, but for the limits of `$setuphold` and `$recrem` (§31.9).
    fn timing_check_constant(
        &mut self,
        ctx: Ctx,
        kind: TimingCheckKind,
        argument: Argument,
        value: &SyntaxNode,
    ) -> Option<ExprId> {
        let what = format!("the {} of `{}`", argument.name(), kind.name());
        let clause = format!("IEEE 1800 {}", kind.clause());
        let (constant, values) = self.specify_constant(
            ctx,
            value,
            SpecifyConstant {
                what: &what,
                clause: &clause,
                site: ConstantSite::CheckConstant,
            },
        )?;
        let zero = Value::integer(0);
        if values.iter().any(|value| value.is_below(&zero))
            && matches!(argument, Argument::Limit | Argument::Threshold)
        {
            self.error(
                Code::TimingCheck,
                self.loc(value),
                format!("{what} must not be negative ({clause})"),
            );
            return None;
        }
        Some(constant)
    }

    /// The notifier of a check: a variable of the module, named alone (IEEE
    /// 1800 §31.6, A.7.5.2 `variable_identifier`), whose bits a violation
    /// toggles.
    fn notifier(&mut self, ctx: Ctx, value: &SyntaxNode) -> Option<ObjectId> {
        const RULE: &str = "the notifier of a timing check is a variable (IEEE 1800 §31.6)";
        let loc = self.loc(value);
        let operand = operand(value);
        let Some(name) = expr::simple_name(&operand).filter(|name| !name.starts_with('$')) else {
            self.error(
                Code::TimingCheck,
                loc,
                format!("{RULE}, named without a select or an operator"),
            );
            return None;
        };
        // The notifier can be declared after the specify block (§31.6).
        let object = self
            .lookup(ctx, name)
            .or_else(|| self.resolve(ctx, name, loc))?;
        let found = self.design().object(object);
        let ty = self.design().r#type(found.ty);
        let wrong = match &found.kind {
            ObjKind::Var if ty.is_error() => return None,
            ObjKind::Var if !ty.unpacked.is_empty() => "an unpacked array",
            ObjKind::Var if ty.width().is_none() => "a variable that has no bits to toggle",
            ObjKind::Var => return Some(object),
            ObjKind::Net(_) => "a net",
            ObjKind::Param { local: false, .. } => "a parameter",
            ObjKind::Param { local: true, .. } => "a localparam",
            ObjKind::Specparam { .. } => "a specparam",
            ObjKind::Event => "a named event",
        };
        self.error(
            Code::TimingCheck,
            loc,
            format!("{RULE}: `{name}` is {wrong}"),
        );
        None
    }

    /// A condition of a check, the one after the `&&&` of an event or an
    /// argument of its own: an expression of the instance, whose value the
    /// check tests. `None` when a part of it is reported, one that is used as
    /// a value and has none among them.
    fn check_condition(
        &mut self,
        ctx: Ctx,
        kind: TimingCheckKind,
        argument: Argument,
        value: &SyntaxNode,
    ) -> Option<ExprId> {
        let lowered = self.lower_expr(ctx.in_specify_block(), value);
        if !self.is_read(lowered) {
            return None;
        }
        self.record_condition(lowered, value);
        let systemverilog = value.language().is_systemverilog();
        let Some(found) = self.without_value(lowered, systemverilog) else {
            return Some(lowered);
        };
        let (loc, found) = match found {
            NoValue::SystemTask => return None,
            NoValue::Event(loc, found) => (loc, found),
        };
        let of = match argument {
            Argument::Reference | Argument::Data => "the condition of the ",
            _ => "the ",
        };
        self.error(
            Code::TimingCheck,
            loc,
            format!(
                "{of}{} of `{}` tests a value, and {found}",
                argument.name(),
                kind.name()
            ),
        );
        None
    }

    /// Why an expression cannot be tested, and where: the first part of it
    /// that is used as a value and has none. That is a call of a system task
    /// (IEEE 1800 clauses 20 and 21), or a named event where the operator or
    /// the function around it takes a value. A call of a system task and a
    /// task of the design are reported where the call is lowered.
    fn without_value(&self, expr: ExprId, systemverilog: bool) -> Option<NoValue> {
        self.tested(expr, systemverilog).err()
    }

    /// An operand that is tested for true or false: a value, or in
    /// SystemVerilog an event, which is true unless it is `null` (IEEE
    /// 1800-2017 §15.5.5.3). An event of IEEE 1364-2005 has no value.
    fn tested(&self, expr: ExprId, systemverilog: bool) -> Result<(), NoValue> {
        match self.gives(expr, systemverilog)? {
            Gives::Events(0) if systemverilog => Ok(()),
            Gives::Events(_) => Err(self.no_value(expr)),
            Gives::Value => Ok(()),
        }
    }

    /// An operand whose value is computed with, which an event does not have.
    fn computed(&self, expr: ExprId, systemverilog: bool) -> Result<(), NoValue> {
        match self.gives(expr, systemverilog)? {
            Gives::Events(_) => Err(self.no_value(expr)),
            Gives::Value => Ok(()),
        }
    }

    /// What two operands or two branches that go together give: both values,
    /// or events of the same dimensions. Beside anything else an event is
    /// taken for a value.
    fn alike(&self, one: ExprId, other: ExprId, systemverilog: bool) -> Result<Gives, NoValue> {
        let (first, second) = (
            self.gives(one, systemverilog)?,
            self.gives(other, systemverilog)?,
        );
        match (first, second) {
            _ if first == second => Ok(first),
            (Gives::Value, Gives::Events(_)) => Err(self.no_value(other)),
            _ => Err(self.no_value(one)),
        }
    }

    /// What an expression gives the operator or the function around it, with
    /// each of its own operands used as that operand can be.
    fn gives(&self, expr: ExprId, systemverilog: bool) -> Result<Gives, NoValue> {
        let design = self.design();
        let of_type = |ty| {
            let ty = design.r#type(ty);
            match ty.element {
                Element::Event => Gives::Events(ty.unpacked.len()),
                _ => Gives::Value,
            }
        };
        let found = design.expr(expr);
        match &found.kind {
            ExprKind::Const(_)
            | ExprKind::Scope(_)
            | ExprKind::Clockvar(_)
            | ExprKind::ClockingEvent(_)
            | ExprKind::PatternTarget { .. }
            | ExprKind::Omitted
            | ExprKind::Unsupported => {}
            ExprKind::Ref(object) => return Ok(of_type(design.object(*object).ty)),
            ExprKind::Unary { op, operand } => match op {
                UnaryOp::LogicalNot => self.tested(*operand, systemverilog)?,
                _ => self.computed(*operand, systemverilog)?,
            },
            ExprKind::Binary { .. } => self.check_binary_operands(expr, systemverilog)?,
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
            } => {
                self.tested(*cond, systemverilog)?;
                return self.alike(*then, *otherwise, systemverilog);
            }
            ExprKind::MinTypMax { min, typ, max } => {
                self.alike(*min, *typ, systemverilog)?;
                return self.alike(*typ, *max, systemverilog);
            }
            ExprKind::Cast { operand, .. } => self.computed(*operand, systemverilog)?,
            ExprKind::Concat(_) | ExprKind::Replicate { .. } => {
                for operand in found.operands() {
                    self.computed(operand, systemverilog)?;
                }
            }
            ExprKind::Select { .. } => {
                // A chain of selects is read from its base outwards: the
                // base comes first, then each index and width, without a
                // frame per select.
                let mut selects = Vec::new();
                let mut base = expr;
                while let ExprKind::Select {
                    base: inner,
                    select,
                } = &design.expr(base).kind
                {
                    selects.push((base, *inner, select));
                    base = *inner;
                }
                let mut given = self.gives(base, systemverilog)?;
                for (select_expr, inner, select) in selects.into_iter().rev() {
                    for index in design.expr(select_expr).operands().into_iter().skip(1) {
                        self.computed(index, systemverilog)?;
                    }
                    given = match (given, select) {
                        (Gives::Value, _) => Ok(given),
                        (Gives::Events(0), _) => Err(self.no_value(inner)),
                        (Gives::Events(dimensions), Select::Bit(_)) => {
                            Ok(Gives::Events(dimensions - 1))
                        }
                        (Gives::Events(_), _) => Ok(given),
                    }?;
                }
                return Ok(given);
            }
            ExprKind::Call { callee, args } => return self.call_gives(callee, args, systemverilog),
        }
        Ok(Gives::Value)
    }

    /// Each binary operation gives a value. Follow the left operands of the
    /// chain, then check the pending operands in written order so the first
    /// error keeps its location.
    fn check_binary_operands(&self, mut expr: ExprId, systemverilog: bool) -> Result<(), NoValue> {
        let design = self.design();
        let mut pending = Vec::new();
        while let ExprKind::Binary { op, lhs, rhs } = design.expr(expr).kind {
            let binary_lhs = matches!(design.expr(lhs).kind, ExprKind::Binary { .. });
            // SystemVerilog also compares two events (§15.5.5.3). Only the
            // innermost pair can have an event on the left of the comparison.
            if !binary_lhs
                && systemverilog
                && matches!(
                    op,
                    BinaryOp::Eq | BinaryOp::Ne | BinaryOp::CaseEq | BinaryOp::CaseNe
                )
            {
                self.alike(lhs, rhs, systemverilog)?;
                break;
            }
            let logical = matches!(
                op,
                BinaryOp::LogicalAnd | BinaryOp::LogicalOr | BinaryOp::Implies | BinaryOp::Equiv
            );
            pending.push((rhs, logical));
            if !binary_lhs {
                pending.push((lhs, logical));
                break;
            }
            expr = lhs;
        }
        for (operand, logical) in pending.into_iter().rev() {
            if logical {
                self.tested(operand, systemverilog)?;
            } else {
                self.computed(operand, systemverilog)?;
            }
        }
        Ok(())
    }

    /// What a call gives, with an event as an argument only where the
    /// function takes one: a formal argument that is an event, or an argument
    /// a system function reads no value of. A system task gives no value,
    /// which the lowering of the call reports. A system name the standard
    /// does not have may be a function of the user's, and what it takes is
    /// not known here.
    fn call_gives(
        &self,
        callee: &Callee,
        args: &[ExprId],
        systemverilog: bool,
    ) -> Result<Gives, NoValue> {
        let design = self.design();
        let is_event = |ty| design.r#type(ty).element == Element::Event;
        match callee {
            Callee::System(name) => {
                if expr::returns_no_value(name) {
                    return Err(NoValue::SystemTask);
                }
                for (index, arg) in args.iter().enumerate() {
                    if takes_value(name, index) {
                        self.computed(*arg, systemverilog)?;
                    } else {
                        self.gives(*arg, systemverilog)?;
                    }
                }
                Ok(Gives::Value)
            }
            Callee::Cast(CastForm::Task) => Err(NoValue::SystemTask),
            Callee::Cast(CastForm::Function) => {
                for arg in args {
                    self.gives(*arg, systemverilog)?;
                }
                Ok(Gives::Value)
            }
            Callee::Function(id) => {
                let function = design.subroutine(*id);
                for (arg, formal) in args.iter().zip(&function.arguments) {
                    if is_event(design.object(formal.object).ty) {
                        self.gives(*arg, systemverilog)?;
                    } else {
                        self.computed(*arg, systemverilog)?;
                    }
                }
                Ok(match function.kind {
                    SubroutineKind::Function {
                        returns: Some(result),
                    } if is_event(design.object(result).ty) => Gives::Events(0),
                    _ => Gives::Value,
                })
            }
        }
    }

    /// The event that stands where a value is taken, and which it is.
    fn no_value(&self, expr: ExprId) -> NoValue {
        let design = self.design();
        let found = design.expr(expr);
        let what = match &found.kind {
            ExprKind::Ref(object) => {
                let object = design.object(*object);
                match design.r#type(object.ty).unpacked.len() {
                    0 => format!("`{}` is a named event, which has none", object.name),
                    _ => format!("`{}` is an array of events, which has none", object.name),
                }
            }
            _ => "this is an event, which has none".to_owned(),
        };
        NoValue::Event(found.loc, what)
    }

    /// Whether the parser reported an error inside a node. One at its first
    /// token is about what stands before it, `$setup(d, posedge clk, 1)`
    /// without its `;` before a `$hold`.
    pub(super) fn has_syntax_error(&self, node: &SyntaxNode) -> bool {
        let range = node.text_range();
        self.hierarchy.files[self.unit as usize]
            .parse
            .diagnostics()
            .iter()
            .any(|found| {
                found.severity == iapyx_syntax::Severity::Error
                    && range.start < found.range.start
                    && found.range.start < range.end
            })
    }
}

/// What an `EXPR` holds, or the node itself where it is an operator or holds
/// a literal that is no node.
fn operand(value: &SyntaxNode) -> SyntaxNode {
    value
        .children()
        .find(|child| value.kind() == EXPR && child.kind() != ATTRIBUTE)
        .unwrap_or_else(|| value.clone())
}

/// The transition an edge descriptor names, `01`, `x1` or `1Z` (IEEE 1800
/// §31.5).
fn transition(text: &str) -> Option<EdgeTransition> {
    let bit = |symbol: char| match symbol {
        '0' => Some(Bit::Zero),
        '1' => Some(Bit::One),
        'x' | 'X' => Some(Bit::X),
        'z' | 'Z' => Some(Bit::Z),
        _ => None,
    };
    let mut symbols = text.chars();
    Some(EdgeTransition {
        from: bit(symbols.next()?)?,
        to: bit(symbols.next()?)?,
    })
}
