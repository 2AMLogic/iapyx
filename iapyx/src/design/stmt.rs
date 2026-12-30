//! The statements of an elaborated design: trees of controls and
//! assignments over expressions, by index into the design.

use super::source::Loc;
use super::types::Dim;
use crate::design::{ExprId, ObjectId, StmtId};

/// How a parallel block waits for its statements (IEEE 1364-2005 §9.8.2;
/// IEEE 1800 §9.3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    All,
    Any,
    None,
}

/// How a case statement compares (IEEE 1364-2005 §9.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseKind {
    Case,
    CaseZ,
    CaseX,
}

/// The `unique`, `unique0` or `priority` before an `if` or a `case`
/// (IEEE 1800 §12.4.2, §12.5.3): a claim of the run, which the kernel
/// checks as the design runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Qualifier {
    Unique,
    Unique0,
    Priority,
}

impl Qualifier {
    /// The keyword as it is written before the `if` or the `case`.
    pub fn keyword(self) -> &'static str {
        match self {
            Qualifier::Unique => "unique",
            Qualifier::Unique0 => "unique0",
            Qualifier::Priority => "priority",
        }
    }
}

/// What an immediate assertion asks (IEEE 1800 §16.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssertionKind {
    Assert,
    Assume,
    Cover,
}

impl AssertionKind {
    /// The keyword of the kind.
    pub fn keyword(self) -> &'static str {
        match self {
            AssertionKind::Assert => "assert",
            AssertionKind::Assume => "assume",
            AssertionKind::Cover => "cover",
        }
    }
}

/// How a deferred immediate assertion is written (IEEE 1800 §16.4.3): the
/// test is deferred to the end of the time step the statement runs in.
/// When in that time step the expression is read is the kernel's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deferred {
    /// `assert #0` and `assume #0`.
    Zero,
    /// `assert final` and `assume final`.
    Final,
}

impl Deferred {
    /// The keyword as it is written after `assert` or `assume`.
    pub fn keyword(self) -> &'static str {
        match self {
            Deferred::Zero => "#0",
            Deferred::Final => "final",
        }
    }
}

/// The edge an event control waits for (IEEE 1364-2005 §9.7; IEEE 1800
/// §9.4.2); `None` is any change in the value of the expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Posedge,
    Negedge,
    /// `edge`: a posedge or a negedge, detected on the least significant
    /// bit of the expression.
    Both,
}

impl Edge {
    /// The keyword as it is written before the expression.
    pub fn keyword(self) -> &'static str {
        match self {
            Edge::Posedge => "posedge",
            Edge::Negedge => "negedge",
            Edge::Both => "edge",
        }
    }
}

/// One expression an event control is sensitive to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sensitivity {
    pub edge: Option<Edge>,
    pub expr: ExprId,
    /// The condition after `iff`, when the item has one (IEEE 1800
    /// §9.4.2.3): the expression triggers only while it is true. It is
    /// evaluated when `expr` changes, and is not waited on itself.
    pub cond: Option<ExprId>,
}

/// An event control, `@(...)`: the expressions it waits on, or, for `@*`
/// and `@(*)`, every expression the statement it controls reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventControl {
    /// The number of occurrences to wait for in `repeat (count) @event`.
    pub repeat: Option<ExprId>,
    pub items: Box<[Sensitivity]>,
    pub implicit: bool,
}

impl EventControl {
    fn exprs(&self) -> impl Iterator<Item = ExprId> + '_ {
        self.repeat.into_iter().chain(
            self.items
                .iter()
                .flat_map(|item| [Some(item.expr), item.cond])
                .flatten(),
        )
    }
}

/// A delay: one value, or the rise, fall and turn-off values (Annex A
/// A.2.2.4 `delay3`). Each value may be a `min:typ:max`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delay {
    pub values: Box<[ExprId]>,
}

/// The timing control of an assignment or of a statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimingControl {
    Delay(Delay),
    Event(EventControl),
    /// A cycle delay (`## count`, IEEE 1800 §14.13) in a nonblocking
    /// assignment to a clockvar, as in `cb.q <= ##2 y;`. The drive counts
    /// cycles of the clockvar's own clocking block. This interpretation of
    /// §14.16 follows the behavior and clause citation of Verilator 5.054,
    /// the pinned reference.
    ///
    /// The statement form `## count;` uses the module's default clocking
    /// block (§14.11). Both forms lower the count as an expression.
    Cycle(ExprId),
}

/// One arm of a case statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaseArm {
    pub patterns: Box<[ExprId]>,
    pub body: Option<StmtId>,
}

/// One item of a `randcase` (IEEE 1800 §18.16): its weight, an integral
/// value, and the statement taken with it, which the grammar may leave
/// empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RandCaseArm {
    pub weight: ExprId,
    pub body: Option<StmtId>,
}

/// The dimension a loop variable of a `foreach` iterates (IEEE 1800
/// §12.7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopDimension {
    /// A dimension of the declaration: the variable takes its indices from
    /// the left bound to the right bound.
    Bounds(Dim),
    /// The characters of a string, the one dimension the string data type
    /// has (§20.7), which no declaration bounds: the variable takes the
    /// index of each character the string holds, from 0, as the design
    /// runs.
    Characters,
}

impl std::fmt::Display for LoopDimension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoopDimension::Bounds(dim) => write!(f, "{dim}"),
            LoopDimension::Characters => write!(f, "[characters]"),
        }
    }
}

/// One loop variable of a `foreach` (IEEE 1800 §12.7.3): the variable, an
/// `int` of the scope the loop opens, and the dimension of the array it
/// iterates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopVariable {
    pub var: ObjectId,
    pub dim: LoopDimension,
}

/// Which procedural continuous assignment a statement is (IEEE 1364-2005
/// §6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcdAssignKind {
    Assign,
    Deassign,
    Force,
    Release,
}

impl ProcdAssignKind {
    pub(crate) fn keyword(self) -> &'static str {
        match self {
            Self::Assign => "assign",
            Self::Deassign => "deassign",
            Self::Force => "force",
            Self::Release => "release",
        }
    }
}

/// What a statement does.
#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    /// A lone `;`.
    Null,
    /// `begin ... end`, named or not.
    Block {
        name: Option<String>,
        stmts: Box<[StmtId]>,
    },
    /// `fork ... join`.
    Parallel {
        name: Option<String>,
        join: Join,
        /// The declaration assignments of the automatic variables of the
        /// block, made in the order written when the block is entered and
        /// before its branches fork (IEEE 1800 §6.21, A.6.3). They belong
        /// to the block and to no branch.
        entry: Box<[StmtId]>,
        stmts: Box<[StmtId]>,
    },
    If {
        qualifier: Option<Qualifier>,
        cond: ExprId,
        then: StmtId,
        otherwise: Option<StmtId>,
    },
    Case {
        kind: CaseKind,
        qualifier: Option<Qualifier>,
        selector: ExprId,
        arms: Box<[CaseArm]>,
        default: Option<StmtId>,
    },
    For {
        init: Option<StmtId>,
        cond: Option<ExprId>,
        step: Option<StmtId>,
        body: StmtId,
    },
    While {
        cond: ExprId,
        body: StmtId,
    },
    /// `do statement while (condition);` (IEEE 1800 §12.7.5): the
    /// statement runs once before the condition is first tested, and again
    /// while it holds.
    DoWhile {
        cond: ExprId,
        body: StmtId,
    },
    Repeat {
        count: ExprId,
        body: StmtId,
    },
    /// `foreach (array[i, , k]) statement` (IEEE 1800 §12.7.3): the
    /// statement runs once for each combination of the indices the loop
    /// variables take, in nested loops, the first variable the outermost.
    /// `vars` holds one entry for each slot written between the brackets,
    /// in order: the loop variable of the dimension at that position, or
    /// `None` for an empty slot, whose dimension is not iterated. A
    /// dimension after the last slot is not iterated either, and a header
    /// that names no loop variable runs the statement not at all. A loop
    /// variable is read-only in the statement.
    Foreach {
        array: ExprId,
        vars: Box<[Option<LoopVariable>]>,
        body: StmtId,
    },
    Forever {
        body: StmtId,
    },
    /// `#delay statement`.
    Delay {
        delay: Delay,
        body: Option<StmtId>,
    },
    /// `@(events) statement`.
    Event {
        control: EventControl,
        body: Option<StmtId>,
    },
    Wait {
        cond: ExprId,
        body: Option<StmtId>,
    },
    /// `disable name;`: the named block, or the body of the named task. The
    /// name is a block that encloses the statement, or a block or a task
    /// its name leads to wherever the design declares it, in a process
    /// lowered later, in an instance around or through a hierarchy,
    /// `disable u.b;` (IEEE 1364-2005 §12.5; IEEE 1800 §9.6, §9.6.2, §23.6),
    /// and the target is that block or that body, in that instance alone.
    /// A task no call reaches has no body in the design and no activation
    /// to end: the target is `None`, and the statement ends nothing.
    Disable {
        name: String,
        target: Option<StmtId>,
    },
    /// `disable fork;` (IEEE 1800 clause 9): ends every descendant
    /// process of the process that runs it, and no other process.
    DisableFork,
    /// `wait fork;` (IEEE 1800 clause 9): blocks the process that runs it
    /// until every descendant process of it has ended.
    WaitFork,
    /// `break;` (IEEE 1800 §12.8): jumps out of the enclosing loop. It
    /// stands in a loop, and not inside a fork-join block to control a
    /// loop outside the block.
    Break,
    /// `continue;` (IEEE 1800 §12.8): jumps to the end of the statement of
    /// the enclosing loop and runs the control of the loop, the step of a
    /// `for`, when it has one.
    Continue,
    /// `-> event;`, or `->> event;` with the delay or event control it
    /// may carry before the event (IEEE 1800 §15.5.1). A nonblocking
    /// trigger makes the event in the nonblocking assign region of the
    /// time step, and the process goes on without waiting for it.
    Trigger {
        event: ExprId,
        nonblocking: bool,
        control: Option<TimingControl>,
    },
    /// `assign`, `deassign`, `force` or `release` in a process.
    ProceduralAssign {
        kind: ProcdAssignKind,
        lhs: ExprId,
        rhs: Option<ExprId>,
    },
    /// A blocking or a nonblocking assignment, with the intra-assignment
    /// timing control after its operator when it has one.
    Assign {
        blocking: bool,
        lhs: ExprId,
        rhs: ExprId,
        control: Option<TimingControl>,
    },
    /// A subroutine called as a statement, with its return value
    /// discarded: a task, or a function (IEEE 1800 A.6.9).
    Call {
        call: ExprId,
    },
    /// `return;` or `return expression;` (IEEE 1800 §13.4.1, §13.5.1):
    /// ends the call of the task or the function it stands in. A function
    /// returns the value of `value`; a task and a function declared `void`
    /// return none.
    Return(Option<ExprId>),
    /// An immediate assertion (IEEE 1800 §16.4): `assert`, `assume` or
    /// `cover` of `cond`, simple or deferred by `#0` or by `final`. The
    /// expression and the statements of its action block are lowered in
    /// the scope the statement stands in, as the statements around it are.
    /// `pass` is the statement before `else`, the statement of a `cover`
    /// and the null statement of an empty action block alike; `fail` is
    /// the statement after `else`, which a `cover` does not take. Which
    /// statement runs, and when a deferred assertion is tested, is for the
    /// kernel to decide as the design runs.
    ImmediateAssertion {
        kind: AssertionKind,
        deferred: Option<Deferred>,
        cond: ExprId,
        pass: Option<StmtId>,
        fail: Option<StmtId>,
    },
    /// `randcase weight : statement ... endcase` (IEEE 1800 §18.16): one
    /// of the items is taken, with the probability its weight gives it
    /// among the sum of the weights. Each weight and each statement is
    /// lowered in the scope the statement stands in, as the statements
    /// around them are; `body` is `None` where an item holds no statement.
    /// Which item is taken, each weight being read at most once, what a
    /// weight that is zero, negative or unknown does, and what happens
    /// when no item can be taken, is for the kernel to decide as the
    /// design runs.
    RandCase {
        arms: Box<[RandCaseArm]>,
    },
    /// `wait_order ( event, ... ) statement [else statement]` (IEEE 1800
    /// §15.5): the process that runs it waits for the named events in
    /// `events` to trigger in the order they are written. `pass` is the
    /// statement that runs when each does; `fail` is the statement after
    /// `else`, which runs when an event triggers before its turn. Each
    /// event and each statement is lowered in the scope the statement
    /// stands in, as the statements around them are. Whether the order
    /// holds is for the kernel to decide as the design runs.
    WaitOrder {
        events: Box<[ExprId]>,
        pass: Option<StmtId>,
        fail: Option<StmtId>,
    },
    /// `## count statement` (IEEE 1800 §14.13): the process that runs it
    /// waits for `count` occurrences of the clocking event of the default
    /// clocking block in scope, and runs `body`, when it has one. The
    /// count and the statement are lowered in the scope the statement
    /// stands in. What the count's value is as the design runs, and which
    /// clocking event is waited for, are the kernel's.
    CycleDelay {
        count: ExprId,
        body: Option<StmtId>,
    },
    /// A statement elaboration could not read. It is reported where it
    /// stands, and a design that holds one is not run.
    Unsupported,
}

/// One statement: what it does and where it was written.
#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub loc: Loc,
}

impl Stmt {
    /// The statements this one holds directly, in order.
    pub fn children(&self) -> Vec<StmtId> {
        match &self.kind {
            StmtKind::Null
            | StmtKind::Trigger { .. }
            | StmtKind::DisableFork
            | StmtKind::WaitFork
            | StmtKind::Break
            | StmtKind::Continue
            | StmtKind::ProceduralAssign { .. }
            | StmtKind::Assign { .. }
            | StmtKind::Call { .. }
            | StmtKind::Return(_)
            | StmtKind::Unsupported => Vec::new(),
            StmtKind::Block { stmts, .. } => stmts.to_vec(),
            StmtKind::Parallel { entry, stmts, .. } => [&entry[..], &stmts[..]].concat(),
            StmtKind::If {
                then, otherwise, ..
            } => {
                let mut children = vec![*then];
                children.extend(*otherwise);
                children
            }
            StmtKind::Case { arms, default, .. } => arms
                .iter()
                .filter_map(|arm| arm.body)
                .chain(*default)
                .collect(),
            StmtKind::For {
                init, step, body, ..
            } => {
                let mut children = Vec::new();
                children.extend(*init);
                children.push(*body);
                children.extend(*step);
                children
            }
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::Repeat { body, .. }
            | StmtKind::Foreach { body, .. }
            | StmtKind::Forever { body } => vec![*body],
            StmtKind::Delay { body, .. } | StmtKind::Event { body, .. } => {
                body.iter().copied().collect()
            }
            StmtKind::Wait { body, .. } => body.iter().copied().collect(),
            StmtKind::Disable { .. } => Vec::new(),
            StmtKind::ImmediateAssertion { pass, fail, .. }
            | StmtKind::WaitOrder { pass, fail, .. } => pass.iter().chain(fail).copied().collect(),
            StmtKind::RandCase { arms } => arms.iter().filter_map(|arm| arm.body).collect(),
            StmtKind::CycleDelay { body, .. } => body.iter().copied().collect(),
        }
    }

    /// The expressions this statement uses directly, other than those of
    /// the statements it holds (the `init` and `step` of a `for`), in
    /// source order.
    pub fn exprs(&self) -> Vec<ExprId> {
        match &self.kind {
            StmtKind::Null
            | StmtKind::Block { .. }
            | StmtKind::Parallel { .. }
            | StmtKind::Forever { .. }
            | StmtKind::Disable { .. }
            | StmtKind::DisableFork
            | StmtKind::WaitFork
            | StmtKind::Break
            | StmtKind::Continue
            | StmtKind::Unsupported => Vec::new(),
            StmtKind::If { cond, .. } => vec![*cond],
            StmtKind::Case { selector, arms, .. } => {
                let mut exprs = vec![*selector];
                for arm in arms.iter() {
                    exprs.extend_from_slice(&arm.patterns);
                }
                exprs
            }
            StmtKind::For { cond, .. } => cond.iter().copied().collect(),
            StmtKind::While { cond, .. } | StmtKind::DoWhile { cond, .. } => vec![*cond],
            StmtKind::Repeat { count, .. } => vec![*count],
            StmtKind::Foreach { array, .. } => vec![*array],
            StmtKind::Delay { delay, .. } => delay.values.to_vec(),
            StmtKind::Event { control, .. } => control.exprs().collect(),
            StmtKind::Wait { cond, .. } => vec![*cond],
            StmtKind::Trigger {
                event,
                control: Some(control),
                ..
            } => {
                let mut exprs = vec![*event];
                match control {
                    TimingControl::Delay(delay) => exprs.extend_from_slice(&delay.values),
                    TimingControl::Event(event) => exprs.extend(event.exprs()),
                    TimingControl::Cycle(count) => exprs.push(*count),
                }
                exprs
            }
            StmtKind::Trigger { event, .. } => vec![*event],
            StmtKind::ProceduralAssign { lhs, rhs, .. } => {
                let mut exprs = vec![*lhs];
                exprs.extend(*rhs);
                exprs
            }
            StmtKind::Assign {
                lhs, rhs, control, ..
            } => {
                let mut exprs = vec![*lhs, *rhs];
                if let Some(control) = control {
                    match control {
                        TimingControl::Delay(delay) => exprs.extend_from_slice(&delay.values),
                        TimingControl::Event(event) => exprs.extend(event.exprs()),
                        TimingControl::Cycle(count) => exprs.push(*count),
                    }
                }
                exprs
            }
            StmtKind::Call { call } => vec![*call],
            StmtKind::Return(value) => value.iter().copied().collect(),
            StmtKind::ImmediateAssertion { cond, .. } => vec![*cond],
            StmtKind::RandCase { arms } => arms.iter().map(|arm| arm.weight).collect(),
            StmtKind::WaitOrder { events, .. } => events.to_vec(),
            StmtKind::CycleDelay { count, .. } => vec![*count],
        }
    }
}
