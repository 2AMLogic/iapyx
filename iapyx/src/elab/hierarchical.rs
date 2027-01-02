//! Hierarchical names in the expressions of a design (IEEE 1364-2005 §12.5
//! to §12.7; IEEE 1800 §23.6 to §23.9).
//!
//! A hierarchical name can name what is lowered after it: an object of a
//! later instance, the implicit net of another module, a variable of a
//! block in a later process. Lowering holds the name as it is written, and
//! [`Elaborator::resolve_references`] resolves every one when each scope of
//! the hierarchy has declared what it holds. The checks that need the
//! object, whether it can be written and what type it has, wait with it.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::Range;

use iapyx_syntax::ast::{self, AstNode, Item};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxNode, TextRange};

use super::clocking::Binding;
use super::decl::ConstantSite;
use super::expr::{Read, SelectOperand};
use super::pattern_target::PatternAssignment;
use super::stmt::{
    foreach_dimensions, foreach_no_dimension, foreach_past_dimensions, EventOperand,
};
use super::subroutine::{CallSite, HeldCall};
use super::{plan, Ctx, Elaborator, ImplicitNets, LexicalDeclaration, NonValueName};
use crate::design::{
    path_segments, Callee, CastTarget, ClockingDirection, ClockingId, ClockingVar, Code, DefKind,
    Design, Diagnostic, Direction, Edge, Element, ExprId, ExprKind, Found, InstanceId, Loc,
    LoopDimension, LoopVariable, ObjKind, ObjectId, ScopeId, Section, StmtId, StmtKind,
    SubroutineId, SubroutineKind,
};
use crate::typing::data_type::DataType;
use crate::typing::scope::{hierarchical_name_error, identifier_key};
use crate::typing::{Evaluator, EMPTY_BRACES};

/// What lowering makes of a hierarchical name where an expression stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HierarchicalNames {
    /// It names an object, a scope or a subroutine of the design.
    Read,
    /// The expression shall be constant, and a constant expression reads
    /// none (IEEE 1800 §11.2.1): an error under this code.
    Refused(Code),
    /// Elaboration does not read one there yet.
    Unread(Section, &'static str),
}

impl Ctx {
    /// Begin lowering an instance or generate block in its own scope.
    pub(super) fn new(instance: InstanceId, scope: ScopeId, plan_scope: plan::ScopeId) -> Self {
        Self {
            instance,
            scope,
            plan_scope,
            in_process: false,
            array_actual: false,
            fold_selects: false,
            implicit_nets: ImplicitNets::None,
            destination: false,
            initializer: None,
            function: None,
            names: HierarchicalNames::Read,
            body: crate::body_rules::Body::Process,
        }
    }

    /// The same place, where a hierarchical name is read as `names` says.
    pub(super) fn with_names(self, names: HierarchicalNames) -> Ctx {
        Ctx { names, ..self }
    }

    /// The operand of a part-select or of a replication that shall be a
    /// constant expression, which an implicit net is not.
    pub(super) fn constant_operand(self) -> Ctx {
        self.with_implicit_nets(ImplicitNets::None)
            .with_names(HierarchicalNames::Refused(Code::Range))
    }

    /// The implicit net rule for this operand (IEEE 1800 §6.10).
    pub(super) fn with_implicit_nets(self, implicit_nets: ImplicitNets) -> Ctx {
        Ctx {
            implicit_nets,
            ..self
        }
    }

    /// An expression of a specify block that is no constant: the condition
    /// or the data source of a path, or the condition of a timing check.
    pub(super) fn in_specify_block(self) -> Ctx {
        self.with_names(HierarchicalNames::Unread(
            Section::Specify,
            "a hierarchical name in a specify block",
        ))
    }

    /// Whether this is the scope of an expression of a specify block.
    pub(super) fn specify_block(&self) -> bool {
        matches!(self.names, HierarchicalNames::Unread(Section::Specify, _))
    }

    /// A connection of an instance, split between the elements of an array
    /// when `array` says it is of one.
    pub(super) fn connection(self, array: bool) -> Ctx {
        let names = if array {
            HierarchicalNames::Unread(
                Section::InstanceArrays,
                "a hierarchical name in the connection of an instance array",
            )
        } else {
            self.names
        };
        Ctx {
            array_actual: array,
            fold_selects: true,
            names,
            ..self
        }
    }
}

/// One name of a path, with the indices that select an element of an array
/// of instances or a block of a loop generate construct.
#[derive(Clone, Debug)]
struct Segment {
    name: String,
    indices: Vec<i64>,
    loc: Loc,
}

/// Where to look for the first name of a value path (IEEE 1800 §23.8).
/// A local child decides the path. For an upward match, try the whole
/// path before accepting it, including the final object or subroutine.
#[derive(Clone, Copy)]
pub(super) enum PathStart<S> {
    Local(S),
    /// The nested module's own name at the boundary of its body.
    Nested {
        instance: S,
        owner: S,
    },
    Module(S),
    Enclosing(S),
    Root,
}

impl<S> PathStart<S> {
    pub(super) fn is_local(&self) -> bool {
        matches!(self, Self::Local(_) | Self::Nested { .. })
    }
}

/// Planning and lowering have different scope tables, but search them in
/// the same order. First search lexical scopes, including the declaring
/// instances of nested bodies (§23.4). At a module boundary its own
/// name refers to this instance before the search can reach its local
/// definition in the declaring scope. Otherwise, if no declaration
/// matches, restart at the original module and follow instantiation
/// sites upward (§23.8).
pub(super) fn path_starts<S: Copy>(
    scope: S,
    from_root: bool,
    lexical_parent: impl Fn(S) -> Option<S>,
    block_parent: impl Fn(S) -> Option<S>,
    instance_parent: impl Fn(S) -> Option<S>,
) -> impl Iterator<Item = PathStart<S>> {
    use PathStart::*;
    let first = if from_root { Root } else { Local(scope) };
    std::iter::successors(Some(first), move |&start| match start {
        Local(id) => Some(match lexical_parent(id) {
            Some(owner) if block_parent(id).is_none() => Nested {
                instance: id,
                owner,
            },
            Some(parent) => Local(parent),
            None => {
                let mut module = scope;
                while let Some(parent) = block_parent(module) {
                    module = parent;
                }
                Module(module)
            }
        }),
        Nested { owner, .. } => Some(Local(owner)),
        Module(id) => Some(instance_parent(id).map_or(Root, Enclosing)),
        Enclosing(id) => Some(block_parent(id).map_or(Module(id), Enclosing)),
        Root => None,
    })
}

/// What a hierarchical name is lowered as.
#[derive(Clone)]
enum StandsFor {
    /// A name of an expression; an argument of a system task can name a
    /// scope besides an object.
    Name { argument: bool },
    /// A call of the task or the function its path leads to (IEEE 1800-2017
    /// §13.5, §23.6; A.9.3), with the list of its arguments where it writes
    /// one.
    Call {
        call: Option<ast::Call>,
        site: CallSite,
    },
    /// A `disable` of the block or the task its path leads to (IEEE
    /// 1800-2017 §9.6.2; A.6.5): the statement, which waits for its target.
    Disable(StmtId),
}

/// What a hierarchical name stands for, and what waits for its path.
#[derive(Clone, Debug)]
enum Referred {
    /// A name of an expression: the object, or the scope, its path leads to.
    Name,
    /// A call of the task or the function its path leads to, held with its
    /// actuals until the path names it.
    Call(HeldCall),
    /// A `disable` of the block or the task its path leads to: the
    /// statement, whose target is the block or the body of the task.
    Disable(StmtId),
}

/// The timing control written inside a nonblocking assignment that drives
/// a hierarchical name, and where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DriveControl {
    /// A delay or an event control, `#5` or `@(posedge clk)`, which the
    /// drive of a clocking block signal does not take (IEEE 1800 §14.16).
    Other(Loc),
    /// A cycle delay, `##2`, which the drive of a clocking block signal
    /// takes alone and which is of such a drive alone (IEEE 1800 §14.16).
    Cycle(Loc),
}

/// A hierarchical name lowering met, and what waits for its object.
#[derive(Clone, Debug)]
struct Reference {
    /// The expression that refers to the object once it is known.
    expr: ExprId,
    /// The path as it is written, the callee of a call.
    node: SyntaxNode,
    node_loc: Loc,
    /// The elaboration context of the name and its selectors.
    ctx: Ctx,
    /// Whether the name starts at `$root`.
    root: bool,
    segments: Vec<Segment>,
    /// The selects written after the name.
    selects: Vec<SyntaxNode>,
    /// The references lowered inside these selectors, by their indices in `met`.
    select_references: Range<usize>,
    /// Whether an assignment or a driver writes the object.
    written: bool,
    /// Whether a nonblocking assignment writes it, `u.q <= 1;`, which is
    /// the one way a signal of a clocking block is written (IEEE 1800
    /// §14.16).
    drive: bool,
    /// The control written inside the nonblocking assignment that drives
    /// it, `u.q <= #5 1;` and `cb.q <= ##2 1;`: a clocking drive takes a
    /// cycle delay alone, and a cycle delay is of a clocking drive alone
    /// (IEEE 1800 §14.16).
    drive_control: Option<DriveControl>,
    /// Whether the name is the actual of a `ref` argument that is not
    /// `const`, which lets the subroutine write it by any assignment.
    by_ref: bool,
    /// The item of an event control the name stands in, `@(cb)`: where the
    /// path leads to a clocking block, the item waits for the clocking
    /// event of the block.
    event: Option<EventUse>,
    /// Whether the name is a whole argument of a system task or function,
    /// which can take a scope, `$dumpvars(0, top.u)`.
    argument: bool,
    /// The one select after the name, where the name is such an argument.
    index: Option<IndexSelect>,
    /// Whether the diagnostics of the declaration the name stands in are
    /// held back until a call reaches the subroutine.
    held: bool,
    /// The error for the first name of a `disable` that is the whole name
    /// of the statement and that nothing declares: a simple name is
    /// declared or it is not, as any name of a statement is, and the
    /// search of a path (IEEE 1800 §23.8) is not what misses it.
    undeclared: Option<String>,
    kind: Referred,
}

impl Reference {
    /// Select syntax carries offsets in the same source unit as the path.
    fn select_loc(&self, select: &SyntaxNode) -> Loc {
        let range = select.text_range();
        Loc::new(
            self.node_loc.unit,
            range.start.as_usize(),
            range.end.as_usize(),
        )
    }
}

/// The one select after the last name of an argument of a system task,
/// `top.u[1]`: an instance select where the name leads to a scope (IEEE
/// 1800 §23.6), and a select of the object where it leads to one. Which it
/// is, is known when the path is resolved.
#[derive(Clone, Debug)]
struct IndexSelect {
    /// The argument's own expression, the select included.
    whole: ExprId,
    /// The indices of the leading selects that are constant expressions.
    values: Vec<i64>,
    /// What reading the index reported, for a name that leads to a scope.
    diagnostics: Vec<Diagnostic>,
}

/// How the item of an event control a name stands in is written (IEEE 1800
/// §9.4.2): the edge before the name, when there is one. A clocking block
/// is the event of an item without an edge alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EventUse {
    pub edge: Option<Edge>,
}

/// A type an assignment compares: one that was known where the assignment
/// was lowered, or the type of an expression that waits for its reference.
#[derive(Clone, Debug)]
pub(super) enum Typed {
    Known(DataType),
    Awaited(ExprId),
    /// A target with no stored type that is known to be packed.
    Packed,
    /// A target of braces around both packed and `string` parts.
    Mixed,
    /// A value an operator gives, of a type that is not known.
    Operator,
    /// Braces around a part of no known type: nothing is compared with it.
    Unknown,
}

/// The context needed to finish typing an assignment value after
/// resolving its hierarchical names.
#[derive(Clone, Debug)]
pub(super) struct Retype {
    ctx: Ctx,
    /// A local initializer has already checked its slices and the
    /// declarations that complete the arguments of local functions.
    fixed_slices: Vec<(SyntaxNode, DataType)>,
    formals: Vec<plan::Formals>,
    /// The branch the value stood in when the first query ran.
    untaken: Option<TextRange>,
    value: SyntaxNode,
    /// The lowered form of the value.
    expr: ExprId,
    /// The references inside the value, by their indices in `met`.
    references: Vec<usize>,
    /// At the evaluator's depth limit, the operands of the value are typed
    /// one by one, so that the limit alone rejects nothing.
    by_operand: bool,
}

/// What a value written in braces leaves to report until its target is
/// known.
#[derive(Clone, Debug, Default)]
pub(super) struct Braces {
    /// The value is written as a concatenation, which gives an unpacked
    /// array its elements (IEEE 1800 §10.10).
    pub concatenation: bool,
    /// Its empty braces `{}` the target takes, which are in error unless
    /// the target is an unpacked array.
    pub empty: Vec<Loc>,
}

#[derive(Clone, Debug)]
pub(super) enum Check {
    /// The value is assignment-compatible with the target.
    Assignment {
        target: Typed,
        source: Option<Typed>,
        braces: Braces,
        loc: Loc,
        value: SyntaxNode,
        /// Reads the value again where its type or its operands are unknown.
        retype: Option<Box<Retype>>,
    },
    /// An assignment pattern that is the target of an assignment follows
    /// the rules of IEEE 1800-2017 §10.9, and its targets take their
    /// elements.
    PatternAssignment {
        write: PatternAssignment,
        retype: Box<Retype>,
    },
    /// An operand of a concatenation target is no `real`.
    TargetOperand(ExprId),
    /// An expression a rule of the language reads as a value, typed again
    /// once the hierarchical names inside it resolve: what it takes to type
    /// it, the type it is the source of an assignment to, if any, whether it
    /// is read as the constant bound of a select (§11.5.1), and the code its
    /// errors are reported under.
    Value {
        retype: Retype,
        target: Option<DataType>,
        constant: bool,
        code: Code,
    },
    /// What a constant read finds in the bodies of the functions it calls,
    /// reported where lowering said nothing of the same place.
    Callees {
        value: Loc,
        found: Vec<Diagnostic>,
        code: Code,
    },
    /// Check a select's type and any constant requirement after its
    /// hierarchical names resolve (IEEE 1800-2017 §11.5.1, §10.2).
    SelectOperand {
        operand: Retype,
        kind: SelectOperand,
    },
    /// A runtime count requires a string operand (IEEE 1800 §6.16).
    ReplicationCount {
        replication: Retype,
        needs_runtime: bool,
    },
    /// The operand of a cast is a value the cast converts.
    Cast {
        target: CastTarget,
        operand: ExprId,
        loc: Loc,
    },
    /// An edge is detected on an integral expression.
    Edge { edge: Edge, expr: ExprId, loc: Loc },
    /// A gate or primitive terminal cannot take an unpacked array.
    Terminal { instance: InstanceId, index: usize },
    /// An inout port can only connect to a net.
    Inout { ctx: Ctx, index: usize },
    /// A weight of a `randcase` is an integral expression.
    Weight { expr: ExprId, loc: Loc },
    /// An event trigger, or an event of a `wait_order`, names a named event.
    Event {
        operand_of: EventOperand,
        expr: ExprId,
        loc: Loc,
    },
    /// The operand of a bit-vector query is no string.
    BitQuery { name: String, operand: ExprId },
    /// The destination of a system call is a writable variable.
    SystemDestination {
        destination: ExprId,
        message: &'static str,
    },
    /// The actual of a `ref` argument is a variable of an equivalent type.
    RefActual {
        actual: ExprId,
        formal: ObjectId,
        of: String,
    },
    /// A `foreach` over an array named through a hierarchy: its loop
    /// variables take the dimensions of the array its path names.
    Foreach {
        stmt: StmtId,
        array: ExprId,
        array_loc: Loc,
        path: String,
        waiting: Vec<AwaitedVariable>,
    },
}

/// A loop variable of a `foreach` over an array named through a hierarchy,
/// whose dimension waits for the object the path names: the position of its
/// slot in the header, the variable, where it declares nothing for a
/// reason already reported, and where its name is written.
#[derive(Clone, Debug)]
pub(super) struct AwaitedVariable {
    pub index: usize,
    pub var: Option<ObjectId>,
    pub name: String,
    pub loc: Loc,
}

/// The hierarchical names met so far, in the order they were lowered.
#[derive(Default)]
pub(super) struct References {
    met: Vec<Reference>,
    by_expr: HashMap<ExprId, usize>,
    locs: HashSet<Loc>,
    /// Each check with the scope it stands in and whether its diagnostics
    /// are held back for a call, as a reference has them.
    checks: Vec<(ScopeId, bool, Check)>,
}

/// What a segment of a path leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Node {
    Instance(InstanceId),
    /// A generate block, a named block, a task or a function.
    Scope(ScopeId),
    /// A clocking block of an instance, or of a generate block of one.
    Clocking(ClockingId),
}

/// Why a path leads nowhere.
enum Miss {
    /// Something elaboration did not read may declare the name.
    Unread,
    /// The path goes on after an object: a select of a member of it.
    Member { object: ObjectId, member: Segment },
    /// A name nothing declares, or that no path reaches.
    Fault(Diagnostic),
}

enum Target {
    Object(ObjectId),
    Node(Node),
    /// A signal of a clocking block the last name of the path names,
    /// `cb.q`.
    Clockvar(ClockingVar),
}

/// What a scope holds under one name: the elements of an array share the
/// name and differ by their index.
type Elements = Vec<(Vec<i128>, Node)>;

/// The scopes of a design by the name a path gives each inside the scope
/// around it.
struct Tree {
    children: HashMap<(ScopeId, String), Elements>,
    roots: HashMap<String, InstanceId>,
    /// The subroutine whose arguments and variables a scope declares.
    subroutines: HashMap<ScopeId, SubroutineId>,
}

impl Tree {
    fn of(design: &Design) -> Self {
        let mut tree = Tree {
            children: HashMap::new(),
            roots: HashMap::new(),
            subroutines: design
                .subroutines()
                .iter()
                .enumerate()
                .map(|(index, subroutine)| (subroutine.own, SubroutineId::from(index as u32)))
                .collect(),
        };
        for (index, instance) in design.instances().iter().enumerate() {
            if let Some(parent) = instance.parent_scope {
                tree.add(
                    parent,
                    &instance.name,
                    Node::Instance(InstanceId::from(index as u32)),
                );
            }
        }
        for (index, scope) in design.scopes().iter().enumerate() {
            let (Some(parent), false) = (scope.parent, scope.name.is_empty()) else {
                continue;
            };
            let id = ScopeId::from(index as u32);
            tree.add(parent, &scope.name, Node::Scope(id));
            // A block without a name is no segment of a path, so what it
            // holds is reached from the scope around it too, unless another
            // block has the same path there.
            if design.scope(parent).name.is_empty() && !design.has_block_segment(id) {
                if let Some(named) = design.named_parent(Some(parent)) {
                    tree.add(named, &scope.name, Node::Scope(id));
                }
            }
        }
        for (index, block) in design.clocking_blocks().iter().enumerate() {
            // A block without a name is no segment of a path.
            if let Some(name) = &block.name {
                tree.add(
                    block.scope,
                    name,
                    Node::Clocking(ClockingId::from(index as u32)),
                );
            }
        }
        for &root in design.roots() {
            let key = identifier_key(&design.instance(root).name).to_owned();
            tree.roots.entry(key).or_insert(root);
        }
        tree
    }

    fn add(&mut self, parent: ScopeId, name: &str, node: Node) {
        // `u[2]` is the element 2 of `u`; a gate can have no name.
        let Some(segment) = path_segments(name).and_then(|mut segments| segments.pop()) else {
            return;
        };
        self.children
            .entry((parent, identifier_key(segment.identifier).to_owned()))
            .or_default()
            .push((segment.indices, node));
    }
}

impl Elaborator<'_> {
    /// Whether an expression is a hierarchical name or call that still
    /// needs to be resolved.
    pub(super) fn is_reference(&self, expr: ExprId) -> bool {
        self.references.by_expr.contains_key(&expr)
    }

    /// Whether an expression is a hierarchical name of an object or a
    /// scope, and no call of one, whose object is not known yet.
    pub(super) fn is_name_reference(&self, expr: ExprId) -> bool {
        self.references
            .by_expr
            .get(&expr)
            .is_some_and(|&index| matches!(self.references.met[index].kind, Referred::Name))
    }

    /// Whether the expression, or the base of a select, is a hierarchical
    /// name or call that still needs to be resolved.
    pub(super) fn awaits_type(&self, expr: ExprId) -> bool {
        self.is_reference(self.select_base(expr))
    }

    /// Whether a hierarchical name of a process stands at `loc`. The typing
    /// layer reads an expression as a constant one and refuses the name
    /// (IEEE 1800 §11.2.1), which a process can read.
    pub(super) fn reads_reference_at(&self, loc: Option<Loc>) -> bool {
        loc.is_some_and(|loc| self.references.locs.contains(&loc))
    }

    /// Notes that an assignment or a driver writes the object of a
    /// reference.
    pub(super) fn write_reference(&mut self, expr: ExprId) {
        if let Some(&index) = self.references.by_expr.get(&expr) {
            self.references.met[index].written = true;
        }
    }

    /// Notes that a nonblocking assignment writes the object of a
    /// reference, `u.q <= 1;`, or of a reference among the parts of the
    /// concatenation it writes: a clockvar is written so alone (IEEE 1800
    /// §14.16). `control` is the delay, the event control or the cycle
    /// delay written inside the assignment, and where it stands.
    pub(super) fn drive_reference(&mut self, expr: ExprId, control: Option<DriveControl>) {
        let mut pending = vec![expr];
        while let Some(expr) = pending.pop() {
            match &self.design().expr(expr).kind {
                ExprKind::Select { base, .. } => pending.push(*base),
                ExprKind::Concat(parts) => pending.extend(parts.iter().rev().copied()),
                ExprKind::PatternTarget { elements, .. } => {
                    pending.extend(elements.iter().rev().map(|element| element.target));
                }
                _ => {
                    if let Some(&index) = self.references.by_expr.get(&expr) {
                        let reference = &mut self.references.met[index];
                        reference.drive = true;
                        reference.drive_control = control;
                    }
                }
            }
        }
    }

    /// Notes that a reference, or a select of one, is the actual of a `ref`
    /// argument that is not `const` (IEEE 1800 §13.5.2). Only the rules of a
    /// clockvar read this: it is no write of any other object.
    pub(super) fn pass_by_ref(&mut self, expr: ExprId) {
        let base = self.select_base(expr);
        if let Some(&index) = self.references.by_expr.get(&base) {
            self.references.met[index].by_ref = true;
        }
    }

    /// Notes that a name stands as an item of an event control, `@(cb)` and
    /// `@(u.cb)`: where its path leads to a clocking block, the item waits
    /// for the clocking event of the block and reads no value.
    pub(super) fn event_item(&mut self, expr: ExprId, edge: Option<Edge>) {
        let base = self.select_base(expr);
        if let Some(&index) = self.references.by_expr.get(&base) {
            self.references.met[index].event = Some(EventUse { edge });
        }
    }

    /// Notes that a reference is a whole argument of a system task or
    /// function, the selects after the name included.
    pub(super) fn pass_reference(&mut self, expr: ExprId) {
        let base = self.select_base(expr);
        if let Some(&index) = self.references.by_expr.get(&base) {
            let reference = &mut self.references.met[index];
            reference.argument = true;
            if let Some(select) = &mut reference.index {
                select.whole = expr;
            }
        }
    }

    /// A bare assignment source needs only its declared type. Calls and
    /// compound values can also need their operands checked. Other uses
    /// such as select indices need even a bare name retyped.
    pub(super) fn retype_assignment(
        &self,
        ctx: Ctx,
        expr: ExprId,
        value: &SyntaxNode,
        by_operand: bool,
    ) -> Option<Retype> {
        if self.is_name_reference(expr) {
            return None;
        }
        let retype = self.retype_later(ctx, expr, value)?;
        Some(Retype {
            by_operand,
            ..retype
        })
    }

    /// What it takes to type `value`, lowered as `expr`, once the names
    /// inside it are resolved; `None` where it holds no such name.
    pub(super) fn retype_later(
        &self,
        ctx: Ctx,
        expr: ExprId,
        value: &SyntaxNode,
    ) -> Option<Retype> {
        let root = expr;
        let mut references = Vec::new();
        let mut formals = Vec::new();
        let mut pending = vec![expr];
        while let Some(expr) = pending.pop() {
            if let Some(&index) = self.references.by_expr.get(&expr) {
                references.push(index);
                // The call has no lowered operands until it is bound.
                if let Referred::Call(held) = &self.references.met[index].kind {
                    pending.extend(held.supplied().map(|(expr, _)| expr));
                }
            }
            if ctx.initializer.is_some() {
                self.record_formals(self.design().expr(expr), &mut formals);
            }
            pending.extend(self.design().expr(expr).operands());
        }
        (!references.is_empty()).then(|| Retype {
            ctx,
            fixed_slices: self.fixed_slices.clone(),
            formals,
            untaken: self.untaken_branch(),
            expr: root,
            value: value.clone(),
            references,
            by_operand: false,
        })
    }

    /// What it takes to check a write to an assignment pattern once the
    /// hierarchical names of both its sides are resolved; `None` where
    /// neither holds one.
    pub(super) fn retype_pattern(&self, write: &PatternAssignment) -> Option<Retype> {
        let target = self.retype_later(write.ctx, write.lhs, &write.target);
        let value = self.retype_later(write.ctx, write.rhs, &write.value);
        match (target, value) {
            (Some(mut target), Some(value)) => {
                target.references.extend(value.references);
                target.formals.extend(value.formals);
                Some(target)
            }
            (target, value) => target.or(value),
        }
    }

    pub(super) fn check_pattern_later(&mut self, write: PatternAssignment, retype: Retype) {
        self.check_later(
            write.ctx,
            Check::PatternAssignment {
                write,
                retype: Box::new(retype),
            },
        );
    }

    /// Assignments and declaration initializers can wait for either
    /// side's type or for the type of an operand inside the value.
    pub(super) fn finish_assignment(
        &mut self,
        ctx: Ctx,
        target: Typed,
        source: Option<Typed>,
        braces: Braces,
        value: &SyntaxNode,
        retype: Option<Retype>,
    ) {
        let loc = self.loc(value);
        if !matches!(target, Typed::Awaited(_))
            && !matches!(source, Some(Typed::Awaited(_)))
            && retype.is_none()
        {
            if let Some(source) = source {
                self.compare_assigned(&target, &source, loc, value.text());
            }
            return;
        }
        self.check_later(
            ctx,
            Check::Assignment {
                target,
                source,
                braces,
                loc,
                value: value.clone(),
                retype: retype.map(Box::new),
            },
        );
    }

    pub(super) fn check_cast_later(
        &mut self,
        ctx: Ctx,
        target: CastTarget,
        operand: ExprId,
        loc: Loc,
    ) {
        self.check_later(
            ctx,
            Check::Cast {
                target,
                operand,
                loc,
            },
        );
    }

    pub(super) fn check_edge_later(
        &mut self,
        ctx: Ctx,
        edge: Edge,
        expr: ExprId,
        operand: &SyntaxNode,
    ) {
        let loc = self.loc(operand);
        self.check_later(ctx, Check::Edge { edge, expr, loc });
    }

    pub(super) fn check_weight_later(&mut self, ctx: Ctx, expr: ExprId, operand: &SyntaxNode) {
        let loc = self.loc(operand);
        self.check_later(ctx, Check::Weight { expr, loc });
    }

    pub(super) fn check_event_later(
        &mut self,
        ctx: Ctx,
        operand_of: EventOperand,
        expr: ExprId,
        operand: &SyntaxNode,
    ) {
        let loc = self.loc(operand);
        self.check_later(
            ctx,
            Check::Event {
                operand_of,
                expr,
                loc,
            },
        );
    }

    pub(super) fn check_bit_query_later(&mut self, ctx: Ctx, name: &str, operand: ExprId) {
        self.check_later(
            ctx,
            Check::BitQuery {
                name: name.to_owned(),
                operand,
            },
        );
    }

    pub(super) fn check_system_destination_later(
        &mut self,
        ctx: Ctx,
        destination: ExprId,
        message: &'static str,
    ) {
        self.check_later(
            ctx,
            Check::SystemDestination {
                destination,
                message,
            },
        );
    }

    pub(super) fn check_ref_object_later(
        &mut self,
        ctx: Ctx,
        actual: ExprId,
        formal: ObjectId,
        of: String,
    ) {
        self.check_later(ctx, Check::RefActual { actual, formal, of });
    }

    pub(super) fn check_foreach_later(
        &mut self,
        ctx: Ctx,
        stmt: StmtId,
        array: ExprId,
        array_loc: Loc,
        path: String,
        waiting: Vec<AwaitedVariable>,
    ) {
        self.check_later(
            ctx,
            Check::Foreach {
                stmt,
                array,
                array_loc,
                path,
                waiting,
            },
        );
    }

    pub(super) fn check_later(&mut self, ctx: Ctx, check: Check) {
        let held = self.deferring.is_some();
        self.references.checks.push((ctx.scope, held, check));
    }

    // ---- lowering -------------------------------------------------------

    /// A name of several parts with its selects. A first name that is an
    /// object of the scopes around it makes the rest a select of a member
    /// of the object (IEEE 1800 §23.7); any other makes the name a
    /// hierarchical one, which is resolved when the hierarchy is whole. The
    /// index of each part is a constant expression, read in the instance
    /// the name is written in.
    pub(super) fn dotted_name(&mut self, ctx: Ctx, node: &SyntaxNode, loc: Loc) -> ExprId {
        self.path_reference(ctx, node, loc, StandsFor::Name { argument: false })
    }

    /// The name an argument of a system task is, where it can name a scope
    /// of the design, `$dumpvars(0, top.u)` (IEEE 1364-2005 §17.1.1.2, §12.5;
    /// IEEE 1800 §21.7.1.2, §23.6): held for the resolution as a
    /// hierarchical name is, and an error there when neither an object nor a
    /// scope answers to it.
    pub(super) fn scope_name(&mut self, ctx: Ctx, node: &SyntaxNode, loc: Loc) -> ExprId {
        self.path_reference(ctx, node, loc, StandsFor::Name { argument: true })
    }

    /// A call whose callee is a name of several parts, `u.t(1, r)`, or
    /// starts at `$root` (IEEE 1364-2005 §10.2.2; IEEE 1800-2017 §13.5,
    /// §23.6): the path is held for the resolution as a hierarchical name
    /// is, and names the task or the function the call reaches. The
    /// actuals are lowered here, in the scope of the call.
    pub(super) fn call_through_hierarchy(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        call: Option<ast::Call>,
        loc: Loc,
        site: CallSite,
    ) -> ExprId {
        self.path_reference(ctx, node, loc, StandsFor::Call { call, site })
    }

    /// A `disable` whose target is a name of several parts, `disable u.b;`,
    /// or the name of a task or a function, `disable tk;`, or of a named
    /// block that does not enclose the statement, `disable b;` (IEEE
    /// 1364-2005 clause 11, §12.5; IEEE 1800-2017 §9.6, §9.6.2, §23.6,
    /// §23.7.1): the path is held for the resolution, and names the block
    /// or the task the statement `stmt` disables. The statement is held
    /// with no target until then.
    pub(super) fn disable_through_hierarchy(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        loc: Loc,
        stmt: StmtId,
    ) {
        self.path_reference(ctx, node, loc, StandsFor::Disable(stmt));
    }

    fn path_reference(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        loc: Loc,
        stands: StandsFor,
    ) -> ExprId {
        let named = matches!(stands, StandsFor::Name { .. });
        let argument = matches!(stands, StandsFor::Name { argument: true });
        let qualified = node
            .children_with_tokens()
            .any(|part| part.kind() == COLON2)
            || node
                .first_token()
                .is_some_and(|token| token.kind().is_keyword());
        if qualified {
            // `pkg::a`, `C::a` and `this.a`: packages and classes are not
            // elaborated.
            match stands {
                StandsFor::Name { .. } => return self.unread_reference(loc),
                StandsFor::Call { .. } => {
                    self.unsupported(
                        Section::TasksFunctions,
                        loc,
                        "a call of a task or a function through a scope",
                    );
                    return self.unread_expr(loc);
                }
                StandsFor::Disable(_) => {
                    self.unsupported(Section::Names, loc, "a disable through a scope");
                    return self.unread_expr(loc);
                }
            }
        }
        let mut root = false;
        let mut parts: Vec<(String, Loc, Vec<SyntaxNode>)> = Vec::new();
        for child in node.children() {
            match child.kind() {
                PATH_NAME => {
                    let Some(name) = child.first_token_text() else {
                        continue;
                    };
                    if parts.is_empty() && name == "$root" {
                        root = true;
                    } else {
                        parts.push((name.to_owned(), self.loc(&child), Vec::new()));
                    }
                }
                SELECT => {
                    if root && parts.is_empty() {
                        let message = "the `$root` qualifier cannot take a select".to_owned();
                        let at = self.loc(&child);
                        if matches!(stands, StandsFor::Call { .. }) {
                            self.refuse_call(at, message);
                        } else {
                            self.error(Code::Syntax, at, message);
                        }
                        return self.unread_expr(loc);
                    }
                    if let Some((_, _, selects)) = parts.last_mut() {
                        selects.push(child);
                    }
                }
                _ => {}
            }
        }
        let undeclared = match (&stands, parts.as_slice(), root) {
            (StandsFor::Disable(_), [(name, _, _)], false) => {
                Some(format!("nothing declares `{name}`"))
            }
            _ => None,
        };
        if let ([(first, _, _), (member, at, _), ..], false) = (parts.as_slice(), root) {
            if let (Some(LexicalDeclaration::Object(object)), _) =
                self.visible_declaration(ctx, first, loc)
            {
                if let StandsFor::Call { .. } = stands {
                    // A method called on a string, an array or an event.
                    self.unsupported(Section::TasksFunctions, loc, "a method called on an object");
                } else {
                    self.member_select(object, member, *at, loc);
                }
                return self.unread_expr(loc);
            }
        }
        match ctx.names {
            HierarchicalNames::Read => {}
            HierarchicalNames::Refused(code) => {
                if let Some(message) = hierarchical_name_error(node, |_| true) {
                    self.error(code, loc, message);
                }
                return self.unread_expr(loc);
            }
            HierarchicalNames::Unread(section, what) => {
                self.unsupported(section, loc, what);
                return self.unread_expr(loc);
            }
        }
        // The selects after the last name are of the object it names; a
        // call and a `disable` take none.
        let selects = parts
            .last_mut()
            .map(|(_, _, selects)| std::mem::take(selects))
            .unwrap_or_default();
        if !named && !selects.is_empty() {
            self.unsupported(
                Section::Names,
                loc,
                "a select after the name of a call or of a `disable` through a hierarchy",
            );
            return self.unread_expr(loc);
        }
        // An argument of a system task can name a scope instead, and its
        // indices then select an element of an instance array, `top.u[1]`
        // (IEEE 1800 §23.6). They are read here, where the scope of the
        // name is; what reading them reported waits for the path, and is
        // dropped where the name leads to an object.
        let read = (argument && !selects.is_empty()).then(|| {
            let counted = (self.report_attempts, self.error_attempts);
            let outer = self.deferring.replace(Vec::new());
            let mut values = Vec::with_capacity(selects.len());
            for select in &selects {
                match self.instance_select(ctx, select) {
                    Some(value) => values.push(value),
                    None => break,
                }
            }
            let diagnostics = self.deferring.take().unwrap_or_default();
            self.deferring = outer;
            (self.report_attempts, self.error_attempts) = counted;
            (values, diagnostics)
        });
        let mut segments = Vec::with_capacity(parts.len());
        for (name, at, written) in parts {
            let mut indices = Vec::with_capacity(written.len());
            for select in &written {
                match self.instance_select(ctx, select) {
                    Some(index) => indices.push(index),
                    None => return self.unread_expr(loc),
                }
            }
            segments.push(Segment {
                name,
                indices,
                loc: at,
            });
        }
        let base = self.unread_expr(loc);
        self.builder
            .set_reference_name(base, reference_text(root, &segments));
        self.references.locs.insert(loc);
        // A call is written from its name to its last actual; what the
        // typing layer says of the name alone is of the hierarchical name.
        let node_loc = self.loc(node);
        self.references.locs.insert(node_loc);
        let held = self.deferring.is_some();
        let kind = match stands {
            StandsFor::Name { .. } => Referred::Name,
            StandsFor::Call { call, site } => Referred::Call(self.held_call(
                ctx,
                call.as_ref(),
                site,
                !node.language().is_systemverilog(),
            )),
            StandsFor::Disable(stmt) => Referred::Disable(stmt),
        };
        let index = read.map(|(values, diagnostics)| IndexSelect {
            whole: base,
            values,
            diagnostics,
        });
        // Its place is that after the references of the actuals of a call.
        let at = self.references.met.len();
        self.references.by_expr.insert(base, at);
        self.references.met.push(Reference {
            expr: base,
            node: node.clone(),
            node_loc,
            ctx,
            root,
            segments,
            selects: selects.clone(),
            select_references: at + 1..at + 1,
            written: false,
            drive: false,
            drive_control: None,
            by_ref: false,
            event: None,
            argument: false,
            index,
            held,
            undeclared,
            kind,
        });
        if named {
            let selected = self.selects(ctx, selects.into_iter(), base, loc);
            self.references.met[at].select_references.end = self.references.met.len();
            selected
        } else {
            base
        }
    }

    /// The index of an instance select, `u[2]` in `u[2].x`: one constant
    /// (IEEE 1364-2005 §12.5; IEEE 1800 §23.6).
    fn instance_select(&mut self, ctx: Ctx, select: &SyntaxNode) -> Option<i64> {
        let indexes: Vec<SyntaxNode> = ast::exprs(select).collect();
        let [index] = indexes.as_slice() else {
            self.error(
                Code::Range,
                self.loc(select),
                "an index in a hierarchical name selects one instance, and this is a range \
                 (IEEE 1800 §23.6)"
                    .to_owned(),
            );
            return None;
        };
        let value = self.declaration_constant(ctx, index, ConstantSite::InstanceSelect);
        match plan::element_index(index, &value) {
            plan::IndexRead::Index(index) => Some(index),
            plan::IndexRead::Unknown if matches!(value, plan::Value::Error) => None,
            _ => {
                self.error(
                    Code::Range,
                    self.loc(index),
                    "an index in a hierarchical name must be a known 64-bit integer".to_owned(),
                );
                None
            }
        }
    }

    fn unread_reference(&mut self, loc: Loc) -> ExprId {
        self.unsupported(Section::Names, loc, "a hierarchical reference");
        self.unread_expr(loc)
    }

    /// A select of a member of an object, `s.f`, where a dotted name starts
    /// with, or goes through, the name of a net, a variable or a constant
    /// (IEEE 1800 §23.7). The members of a structure and the methods of a
    /// string, an array and an event are not elaborated; a vector and a real
    /// have none.
    fn member_select(&mut self, object: ObjectId, member: &str, at: Loc, loc: Loc) {
        let object = self.design().object(object);
        let ty = self.design().r#type(object.ty);
        if ty.is_error()
            || !ty.unpacked.is_empty()
            || matches!(ty.element, Element::String | Element::Event)
        {
            self.unsupported(Section::Names, loc, "a select of a member of an object");
            return;
        }
        let kind = match object.kind {
            ObjKind::Net(_) => "net",
            ObjKind::Var => "variable",
            ObjKind::Param { local: true, .. } => "localparam",
            ObjKind::Param { local: false, .. } => "parameter",
            ObjKind::Specparam { .. } => "specparam",
            ObjKind::Event => "named event",
        };
        let message = format!(
            "`{}` is a {kind} of type `{ty}` and has no member `{member}` (IEEE 1800 §23.7)",
            object.name
        );
        self.error(Code::Undeclared, at, message);
    }

    // ---- resolution -----------------------------------------------------

    /// Resolves the calls through a hierarchy first. Each names the task or
    /// the function its path leads to, in the instance it leads to, and the
    /// body of that subroutine is lowered after, in the scope it is
    /// declared in: a body lowered here can meet hierarchical names and
    /// calls of its own, which are held as any are, so this goes on until
    /// no call reaches a body that is not lowered. The names of every body
    /// are resolved after, by [`Self::resolve_references`].
    pub(super) fn resolve_hierarchical_calls(&mut self) {
        // The references stay where they are, since `by_expr` holds their
        // places: the calls are copied out as they are met.
        let mut looked = 0;
        let mut calls = Vec::new();
        let mut tree = None;
        loop {
            // What lowering met since the last round.
            let found = &self.references.met[looked..];
            looked = self.references.met.len();
            let before = calls.len();
            calls.extend(
                found
                    .iter()
                    .filter(|reference| matches!(reference.kind, Referred::Call(_)))
                    .cloned(),
            );
            // A call met in a body lowered last round is resolved in this one.
            let mut progressed = calls.len() > before;
            if calls.is_empty() {
                // A body lowered last round can call by name a subroutine
                // no call had reached, and meet nothing to resolve.
                if self.lower_reached_later() {
                    continue;
                }
                return;
            }
            let tree = tree.get_or_insert_with(|| Tree::of(self.design()));
            let mut waiting = Vec::new();
            for reference in calls {
                // A call in the declaration of a subroutine is reached with
                // it: its diagnostics were held back for the call.
                let reached = !reference.held
                    || self
                        .subroutine_around(tree, reference.ctx.scope)
                        .is_none_or(|id| self.called.contains(&id));
                if reached {
                    self.in_scope_of(tree, reference.ctx.scope, reference.held, |elaborator| {
                        elaborator.resolve_reference(tree, &reference);
                    });
                    progressed = true;
                } else {
                    waiting.push(reference);
                }
            }
            calls = waiting;
            if self.lower_reached_later() {
                progressed = true;
            }
            if !progressed {
                break;
            }
        }
    }

    /// Resolves every other hierarchical name, then makes the checks that
    /// waited for their objects. Each body a call through a hierarchy
    /// reached is lowered by then.
    pub(super) fn resolve_references(&mut self) {
        let References { met, checks, .. } = std::mem::take(&mut self.references);
        let bindings = std::mem::take(&mut self.clocking_bindings);
        if met.is_empty() && checks.is_empty() {
            return;
        }
        let tree = Tree::of(self.design());
        // The calls were resolved by [`Self::resolve_hierarchical_calls`].
        for reference in met
            .iter()
            .filter(|reference| !matches!(reference.kind, Referred::Call(_)))
        {
            self.in_scope_of(&tree, reference.ctx.scope, reference.held, |elaborator| {
                elaborator.resolve_reference(&tree, reference);
            });
        }
        // A binding is typed after each binding whose clockvar it reads.
        for index in self.order_bindings(&bindings) {
            self.retype_binding(&bindings[index], &met);
        }
        for reference in &met {
            if reference.selects.is_empty() {
                continue;
            }
            if let ExprKind::Clockvar(var) = self.design().expr(reference.expr).kind {
                self.in_scope_of(&tree, reference.ctx.scope, reference.held, |elaborator| {
                    elaborator.check_clockvar_selects(reference, var, &met);
                });
            }
        }
        for (scope, held, check) in checks {
            self.in_scope_of(&tree, scope, held, |elaborator| {
                elaborator.check(check, &met)
            });
        }
    }

    /// Reports what `run` finds in the source unit of `scope`, unless it was held back for a call of the
    /// subroutine around `scope` and none reaches it.
    fn in_scope_of(
        &mut self,
        tree: &Tree,
        scope: ScopeId,
        held: bool,
        run: impl FnOnce(&mut Self),
    ) {
        let uncalled = held
            && self
                .subroutine_around(tree, scope)
                .is_some_and(|id| !self.called.contains(&id));
        // What waited is read where it was written, whichever source unit
        // was lowered last.
        let unit = self
            .scopes_around(scope)
            .find_map(|scope| self.plan_scopes.get(&scope))
            .map_or(self.unit, |&planned| {
                self.hierarchy.scopes[planned].file as u32
            });
        self.deferring = uncalled.then(Vec::new);
        self.in_unit(unit, run);
        self.deferring = None;
    }

    /// The innermost task or function a scope is in.
    fn subroutine_around(&self, tree: &Tree, scope: ScopeId) -> Option<SubroutineId> {
        self.scopes_around(scope)
            .find_map(|scope| tree.subroutines.get(&scope).copied())
    }

    /// A scope and the scopes around it, up to the one of its instance.
    fn scopes_around(&self, scope: ScopeId) -> impl Iterator<Item = ScopeId> + '_ {
        std::iter::successors(Some(scope), |&scope| self.design().scope(scope).parent)
    }

    fn resolve_reference(&mut self, tree: &Tree, reference: &Reference) {
        match &reference.kind {
            Referred::Name => {}
            Referred::Call(held) => return self.resolve_call(tree, reference, held.clone()),
            Referred::Disable(stmt) => return self.resolve_disable(tree, reference, *stmt),
        }
        let loc = self.design().expr(reference.expr).loc;
        // Where the argument of a system task names a scope, the selects
        // after the name are the indices of an element of an instance array.
        let mut indexed = reference.clone();
        if let Some(index) = &reference.index {
            indexed
                .segments
                .last_mut()
                .expect("a name has a segment")
                .indices
                .extend_from_slice(&index.values);
            // Of several selects, those past the dimensions of the array
            // name a part of the scope, and are reported as that.
            if index.values.len() > 1 && self.find(tree, &indexed).is_err() {
                let shorter = (0..index.values.len()).rev().find_map(|count| {
                    let mut shorter = reference.clone();
                    let last = shorter.segments.last_mut()?;
                    last.indices.extend_from_slice(&index.values[..count]);
                    self.find(tree, &shorter).is_ok().then_some(shorter)
                });
                if let Some(shorter) = shorter {
                    indexed = shorter;
                }
            }
        }
        let reference = &indexed;
        let Some(target) = self.find_or_report(tree, reference, loc, "a hierarchical reference")
        else {
            return;
        };
        let object = match target {
            Target::Object(object) => object,
            Target::Node(Node::Clocking(block)) => {
                self.clocking_block_named(tree, reference, block);
                return;
            }
            Target::Clockvar(var) => {
                self.clocking_var_named(reference, var);
                return;
            }
            Target::Node(node) => {
                self.scope_as_value(tree, reference, node, loc);
                return;
            }
        };
        let last = reference.segments.last().map_or(loc, |last| last.loc);
        if self.refuse_automatic(tree, object, last) {
            return;
        }
        self.builder.set_reference(reference.expr, object);
        // The first select past the unpacked dimensions is a packed one.
        let ty = self.design().object(object).ty;
        let unpacked = self.design().r#type(ty).unpacked.len();
        if let Some(select) = reference.selects.get(unpacked) {
            self.refuse_select_of_vectored_net(reference.expr, reference.select_loc(select));
        }
        if reference.written {
            // A cycle delay inside the assignment is of the drive of a
            // clocking block signal alone (IEEE 1800 §14.16): where the
            // path leads to any other object, it is an error at the `##`.
            if let Some(DriveControl::Cycle(cycle)) = reference.drive_control {
                self.error(
                    Code::Clocking,
                    cycle,
                    format!(
                        "`{}` is no signal of a clocking block, and its drive takes no cycle \
                         delay: a cycle delay inside an assignment is of the drive of a signal \
                         of a clocking block alone, `cb.q <= ##2 y;` (IEEE 1800 §14.16)",
                        reference_text(reference.root, &reference.segments)
                    ),
                );
            }
            // A hierarchical destination's dimensions become known here.
            if let Some((last, indices)) = reference.selects.split_last() {
                let single = ast::exprs(last).count() == 1;
                if let Some(message) = self.destination_select_error(object, indices.len(), single)
                {
                    self.error(
                        Code::Assignment,
                        reference.select_loc(last),
                        message.to_owned(),
                    );
                }
            }
            self.check_writable_target(reference.expr);
        } else if let Some(select) = reference.selects.first() {
            if self.is_scalar_object(object) {
                let name = &self.design().object(object).name;
                self.error(
                    Code::Assignment,
                    reference.select_loc(select),
                    format!("cannot select from scalar `{name}`"),
                );
            }
        }
    }

    /// Reports why a path leads nowhere. Where the one index of an argument
    /// of a system task is no constant, that is the error where the path
    /// misses its element, and not the element.
    fn report_fault(&mut self, reference: &Reference, diagnostic: Diagnostic) {
        let at_last = reference
            .segments
            .last()
            .is_some_and(|last| diagnostic.loc == Some(last.loc));
        if !(at_last && self.report_index(reference)) {
            self.report(diagnostic);
        }
    }

    fn find_or_report(
        &mut self,
        tree: &Tree,
        reference: &Reference,
        loc: Loc,
        unread: &str,
    ) -> Option<Target> {
        match self.find(tree, reference) {
            Ok(target) => Some(target),
            Err(Miss::Unread) => {
                self.unsupported(Section::Names, loc, unread);
                None
            }
            Err(Miss::Member { object, member }) => {
                self.member_select(object, &member.name, member.loc, loc);
                None
            }
            Err(Miss::Fault(diagnostic)) => {
                self.report_fault(reference, diagnostic);
                None
            }
        }
    }

    /// A call through a hierarchy, once every scope is lowered: its path
    /// names the task or the function it calls, in the instance, the
    /// generate block or the scope around it that it leads to (IEEE
    /// 1364-2005 §10.2.2; IEEE 1800-2017 §13.3.1, §13.4.2, §23.6), and the
    /// call is bound to it as a call by name is. An automatic task or
    /// function can be called so, though no hierarchical name reaches what
    /// it declares. What else the path leads to cannot be called, which is
    /// an error at the path; a path through what is not elaborated is a gap.
    fn resolve_call(&mut self, tree: &Tree, reference: &Reference, held: HeldCall) {
        let expr = reference.expr;
        let loc = self.design().expr(expr).loc;
        let name = reference_text(reference.root, &reference.segments);
        let Some(target) = self.find_or_report(
            tree,
            reference,
            loc,
            "a call through what is not elaborated",
        ) else {
            return;
        };
        let message = match target {
            Target::Node(Node::Scope(scope)) if let Some(&id) = tree.subroutines.get(&scope) => {
                return self.bind_held_call(id, &name, held, expr);
            }
            Target::Object(object) => self.object_not_callable(object, &name),
            target => {
                let what = self.target_description(tree, target);
                format!("`{name}` names {what} and cannot be called")
            }
        };
        self.error(Code::Undeclared, loc, message);
    }

    /// A `disable` through a hierarchy, of a task by its name, or of a
    /// named block that does not enclose the statement, once every body is
    /// lowered: its path names the block or the task the statement ends
    /// (IEEE 1364-2005 clause 11, §12.5; IEEE 1800-2017 §9.6, §9.6.2, §23.6,
    /// §23.7.1), by the search a hierarchical name goes through, and the
    /// statement takes that block, or the body of that task, as its target:
    /// every activation of it, in the instance the path leads to, and none
    /// elsewhere. A name of one part nothing declares is reported as any
    /// name of a statement is. A function cannot be disabled. A task no
    /// call reaches has no body in the design and no activation to end:
    /// the statement is held with its name and ends nothing, as both
    /// references read it.
    fn resolve_disable(&mut self, tree: &Tree, reference: &Reference, stmt: StmtId) {
        let loc = self.design().stmt(stmt).loc;
        // A path is written from its parts; a name of one part is held as
        // it is written.
        let name = match reference.segments.as_slice() {
            [only] if !reference.root => only.name.clone(),
            _ => reference_text(reference.root, &reference.segments),
        };
        let mut statement = self.design().stmt(stmt).clone();
        let StmtKind::Disable { name: written, .. } = &mut statement.kind else {
            unreachable!("a hierarchical `disable` is held as a `disable` statement");
        };
        *written = name.clone();
        self.builder.set_stmt(stmt, statement);
        let Some(target) = self.find_or_report(
            tree,
            reference,
            loc,
            "a disable through what is not elaborated",
        ) else {
            return;
        };
        let found = match target {
            Target::Node(Node::Scope(scope)) if let Some(&id) = tree.subroutines.get(&scope) => {
                let subroutine = self.design().subroutine(id);
                if subroutine.kind != SubroutineKind::Task {
                    self.error(
                        Code::Undeclared,
                        loc,
                        format!(
                            "`{name}` names a function and cannot be disabled (IEEE 1800 §9.6.2)"
                        ),
                    );
                    return;
                }
                let Some(body) = subroutine.body else {
                    return;
                };
                body
            }
            Target::Node(Node::Scope(scope))
                if let Some(&block) = self.block_statements.get(&scope) =>
            {
                block
            }
            Target::Object(object) => {
                let declared = self.design().object(object).loc;
                self.report(
                    Diagnostic::error(
                        Code::Undeclared,
                        loc,
                        format!("`{name}` does not name a block or a task for `disable`"),
                    )
                    .with_note(declared, "declared here"),
                );
                return;
            }
            target => {
                let what = self.target_description(tree, target);
                self.error(
                    Code::Undeclared,
                    loc,
                    format!("`{name}` names {what} and cannot be disabled"),
                );
                return;
            }
        };
        let mut statement = self.design().stmt(stmt).clone();
        let StmtKind::Disable { target, .. } = &mut statement.kind else {
            unreachable!("a hierarchical `disable` is held as a `disable` statement");
        };
        *target = Some(found);
        self.builder.set_stmt(stmt, statement);
    }

    /// What reading the index of an element reported, for a name that leads
    /// to a scope. Says whether anything was reported.
    fn report_index(&mut self, reference: &Reference) -> bool {
        let Some(diagnostics) = reference.index.as_ref().map(|index| &index.diagnostics) else {
            return false;
        };
        if diagnostics.is_empty() {
            return false;
        }
        for diagnostic in diagnostics.clone() {
            self.report(diagnostic);
        }
        true
    }

    /// A path that ends at a scope: an argument some system tasks take, and
    /// a value nowhere.
    fn scope_as_value(&mut self, tree: &Tree, reference: &Reference, node: Node, loc: Loc) {
        let name = reference_text(reference.root, &reference.segments);
        if let Node::Scope(scope) = node {
            if let Some(&id) = tree.subroutines.get(&scope) {
                if self.design().subroutine(id).kind != SubroutineKind::Task {
                    self.unsupported(
                        Section::TasksFunctions,
                        loc,
                        &format!("a call of a function through a scope or a hierarchy, `{name}`"),
                    );
                    return;
                }
            }
        }
        if reference.argument {
            if self.report_index(reference) {
                return;
            }
            // The selects past the one index name no variable of a scope.
            if let Some(select) = reference.selects.get(if reference.index.is_some() {
                reference
                    .segments
                    .last()
                    .map_or(0, |last| last.indices.len())
            } else {
                0
            }) {
                let the = self.target_description(tree, Target::Node(node));
                self.error(
                    Code::Undeclared,
                    reference.select_loc(select),
                    format!("`{name}` names {the}, and a select of it names no variable"),
                );
                return;
            }
            let found = match node {
                Node::Instance(instance) => Found::Instance(instance),
                Node::Scope(scope) => Found::Scope(scope),
                Node::Clocking(_) => {
                    unreachable!("a clocking block is read by `clocking_block_named`")
                }
            };
            let expr = reference
                .index
                .as_ref()
                .map_or(reference.expr, |index| index.whole);
            self.builder.set_reference_name(expr, name.clone());
            self.builder.set_scope_reference(expr, found);
            if expr != reference.expr {
                self.builder.set_scope_reference(reference.expr, found);
            }
            return;
        }
        let the = self.target_description(tree, Target::Node(node));
        self.error(
            Code::Undeclared,
            loc,
            format!("`{name}` names {the} and cannot be used as a value"),
        );
    }

    /// A path that ends at a clocking block: the event an item of an event
    /// control waits for, `@(cb)`, `@(u.cb)` and `@(cb or negedge clk)`
    /// (IEEE 1800 clause 14), and a value nowhere. An edge before the name
    /// is refused, as Verilator 5.054 refuses it: the event of a block is
    /// the one it is clocked on.
    fn clocking_block_named(&mut self, tree: &Tree, reference: &Reference, block: ClockingId) {
        let loc = self.design().expr(reference.expr).loc;
        let name = reference_text(reference.root, &reference.segments);
        let what = self.target_description(tree, Target::Node(Node::Clocking(block)));
        let Some(event) = reference.event else {
            self.error(
                Code::Undeclared,
                loc,
                format!("`{name}` names {what} and cannot be used as a value"),
            );
            return;
        };
        if let Some(select) = reference.selects.first() {
            self.error(
                Code::Undeclared,
                reference.select_loc(select),
                format!("`{name}` names {what}, and a select of it names no variable"),
            );
            return;
        }
        if let Some(edge) = event.edge {
            self.error(
                Code::EventControl,
                loc,
                format!(
                    "`{}` requires an integral expression, and `{name}` names {what} (IEEE 1800 §9.4.2)",
                    edge.keyword()
                ),
            );
            return;
        }
        self.builder.set_clocking_event(reference.expr, block);
    }

    /// The order to type the explicit bindings in, each after those of the
    /// clockvars it reads. A binding that reads its own clockvar, directly
    /// or through others, is reported, and the read that closes the cycle is
    /// cut so that no later walk of the types follows it.
    fn order_bindings(&mut self, bindings: &[Binding]) -> Vec<usize> {
        enum Step {
            Enter(usize, Option<ExprId>),
            Leave(usize),
        }
        let index: HashMap<ExprId, usize> = bindings
            .iter()
            .enumerate()
            .map(|(index, binding)| (binding.expr, index))
            .collect();
        let mut order = Vec::with_capacity(bindings.len());
        let mut entered = vec![false; bindings.len()];
        // The bindings from the one the walk started at to the current one.
        let mut path = Vec::new();
        let mut on_path = vec![false; bindings.len()];
        for start in 0..bindings.len() {
            let mut steps = vec![Step::Enter(start, None)];
            while let Some(step) = steps.pop() {
                match step {
                    Step::Enter(at, read) => {
                        if let Some(read) = read.filter(|_| on_path[at]) {
                            self.refuse_binding_cycle(read, &path, at);
                            continue;
                        }
                        if std::mem::replace(&mut entered[at], true) {
                            continue;
                        }
                        on_path[at] = true;
                        path.push(at);
                        steps.push(Step::Leave(at));
                        let mut operands = vec![bindings[at].expr];
                        while let Some(expr) = operands.pop() {
                            let node = self.design().expr(expr);
                            if let ExprKind::Clockvar(var) = node.kind {
                                let bound = self.design().clocking_signal(var).bound();
                                if let Some(&next) = bound.and_then(|bound| index.get(&bound)) {
                                    steps.push(Step::Enter(next, Some(expr)));
                                }
                            }
                            operands.extend(node.operands());
                        }
                    }
                    Step::Leave(at) => {
                        on_path[at] = false;
                        path.pop();
                        order.push(at);
                    }
                }
            }
        }
        order
    }

    /// Reports the read of a clockvar that closes a cycle of bindings, the
    /// bindings of `path` from `first` on, and cuts it.
    fn refuse_binding_cycle(&mut self, read: ExprId, path: &[usize], first: usize) {
        let ExprKind::Clockvar(var) = self.design().expr(read).kind else {
            return;
        };
        let name = self.design().clocking_signal(var).name.clone();
        let from = path.iter().position(|&at| at == first).unwrap_or(0);
        let through = match path.len() - from {
            1 => String::new(),
            2 => " through another clockvar".to_owned(),
            length => format!(" through {} other clockvars", length - 1),
        };
        let loc = self.design().expr(read).loc;
        self.error(
            Code::Clocking,
            loc,
            format!(
                "the expression bound to clockvar `{name}` depends on `{name}` itself{through} \
                 (IEEE 1800 §14.5)"
            ),
        );
        self.builder.set_expr(read, ExprKind::Unsupported);
    }

    /// A binding that holds a hierarchical name could not be typed before
    /// the name resolved: type it again with what each of its names holds.
    fn retype_binding(&mut self, binding: &Binding, met: &[Reference]) {
        let hierarchical: Vec<_> = met
            .iter()
            .filter(|reference| {
                reference.ctx.scope == binding.scope && binding.loc.contains(reference.node_loc)
            })
            .filter_map(|reference| self.resolved_reference_type(reference))
            .collect();
        if !hierarchical.is_empty() {
            self.type_binding(binding, &hierarchical);
        }
    }

    fn resolved_reference_type(&self, reference: &Reference) -> Option<(SyntaxNode, DataType)> {
        Some((reference.node.clone(), self.stored_type(reference.expr)?))
    }

    /// Check reads and drives once the clockvar's binding has resolved, even
    /// when the use precedes the block that declares it.
    fn check_clockvar_selects(
        &mut self,
        reference: &Reference,
        var: ClockingVar,
        met: &[Reference],
    ) {
        let Some(mut ty) = self
            .design()
            .clocking_signal(var)
            .bound()
            .and_then(|bound| self.bound_type(bound))
        else {
            return;
        };
        let ctx = reference.ctx;
        let loc = reference.node_loc;
        let hierarchical: Vec<_> = met[reference.select_references.clone()]
            .iter()
            .filter_map(|reference| self.resolved_reference_type(reference))
            .collect();
        let (excess, found) = self.with_expression_site(ctx, loc, |site| {
            self.clockvar_query(ctx.plan_scope, site, &hierarchical, |evaluator| {
                for select in &reference.selects {
                    let dimensions = plan::elaborated_type(&ty)
                        .and_then(|shape| Self::value_select_dimensions(&shape))?;
                    if dimensions == 0 {
                        return Some(select);
                    }
                    ty = evaluator.select(&ty, None, select, false).ty;
                }
                None
            })
        });
        self.report_clockvar_operands(loc, found);
        if let Some(excess) = excess {
            let name = reference_text(reference.root, &reference.segments);
            self.error(
                Code::Clocking,
                reference.select_loc(excess),
                format!(
                    "no dimension left to select in clockvar `{name}` (IEEE 1800 §11.5.1, §14.3)"
                ),
            );
        }
    }

    /// A path that ends at a signal of a clocking block, `cb.q`, `u.cb.q`
    /// and `g.cb.q`: the clockvar, read where the expression stands or
    /// driven where a nonblocking assignment writes it (IEEE 1800 §14.3,
    /// §14.16). An `input` signal is sampled and not driven, an `output`
    /// signal driven and not read, and an `inout` signal both; a clockvar is
    /// written by a nonblocking assignment alone.
    fn clocking_var_named(&mut self, reference: &Reference, var: ClockingVar) {
        let signal = self.design().clocking_signal(var);
        let direction = signal.direction;
        let name = reference_text(reference.root, &reference.segments);
        let loc = self.design().expr(reference.expr).loc;
        if let Some(DriveControl::Other(control)) = reference.drive_control {
            self.error(
                Code::Clocking,
                control,
                format!(
                    "`{name}` is a clockvar, and its drive takes a cycle delay alone, no other \
                     delay and no event control (IEEE 1800 §14.16)"
                ),
            );
        }
        if (reference.written || reference.by_ref) && !reference.drive {
            self.error(
                Code::Clocking,
                loc,
                format!(
                    "`{name}` is a signal of a clocking block, which a nonblocking assignment \
                     alone writes, `cb.q <= 1;` (IEEE 1800 §14.16)"
                ),
            );
        } else if reference.drive && direction == ClockingDirection::Input {
            self.error(
                Code::Clocking,
                loc,
                format!("`{name}` is an input clockvar and cannot be driven (IEEE 1800 §14.3)"),
            );
        } else if !reference.written && direction == ClockingDirection::Output {
            self.error(
                Code::Clocking,
                loc,
                format!("`{name}` is an output clockvar and cannot be read (IEEE 1800 §14.3)"),
            );
        }
        self.builder.set_clocking_var(reference.expr, var);
    }

    /// An object of an automatic task or function has no hierarchical name,
    /// a `static` variable of one included (IEEE 1364-2005 §10.2.1; IEEE
    /// 1800 §6.21, §23.6), and neither has an automatic variable of a
    /// block, whose references stand where it is in scope. Says whether it
    /// reported one.
    fn refuse_automatic(&mut self, tree: &Tree, object: ObjectId, loc: Loc) -> bool {
        let object = self.design().object(object);
        let Some(subroutine) = self
            .subroutine_around(tree, object.scope)
            .map(|id| self.design().subroutine(id))
            .filter(|subroutine| subroutine.automatic)
        else {
            if !object.automatic {
                return false;
            }
            let message = format!(
                "`{}` is an automatic variable of a block: no hierarchical name reaches it (IEEE \
                 1800 §6.21)",
                object.name
            );
            let declared = object.loc;
            self.report(
                Diagnostic::error(Code::Undeclared, loc, message)
                    .with_note(declared, "declared here"),
            );
            return true;
        };
        let what = match subroutine.kind {
            SubroutineKind::Task => "task",
            SubroutineKind::Function { .. } => "function",
        };
        let message = format!(
            "`{}` is declared in the automatic {what} `{}`: no hierarchical name reaches it (IEEE \
             1800 §6.21, §23.6)",
            object.name, subroutine.name
        );
        let declared = object.loc;
        self.report(
            Diagnostic::error(Code::Undeclared, loc, message).with_note(declared, "declared here"),
        );
        true
    }

    /// Resolves a hierarchical name from the scope it is written in (IEEE
    /// 1800 §23.8). A first name declared in a lexical scope around it
    /// decides the path. Otherwise the first name is the module the
    /// name is written in, or a scope or the module of an enclosing
    /// instance, nearest first, where a path that does not lead to the end
    /// does not end the search; and last a top-level module. Where no scope
    /// is found, an object of an enclosing instance makes the name a select
    /// of a member of it. A `$root` path starts at the top-level modules.
    fn find(&self, tree: &Tree, reference: &Reference) -> Result<Target, Miss> {
        let design = self.design();
        let Some((first, rest)) = reference.segments.split_first() else {
            return Err(Miss::Unread);
        };
        let mut fault = None;
        // An object of an enclosing instance the first name is that of.
        let mut object = None;
        let starts = path_starts(
            reference.ctx.scope,
            reference.root,
            |id| self.lexical_parent(id),
            |id| design.scope(id).parent,
            |id| design.instance(design.scope(id).instance).parent_scope,
        );
        for start in starts {
            let candidate = match start {
                PathStart::Local(scope) | PathStart::Enclosing(scope) => {
                    if matches!(start, PathStart::Enclosing(_)) {
                        object = object.or_else(|| design.lookup(scope, &first.name));
                    }
                    let Some(child) = self.child(tree, scope, first) else {
                        if self.declares_unread(tree, scope, &first.name) {
                            return Err(Miss::Unread);
                        }
                        continue;
                    };
                    child
                }
                PathStart::Nested {
                    instance: scope, ..
                }
                | PathStart::Module(scope) => {
                    let instance = design.scope(scope).instance;
                    if !self.is_module_name(instance, first) {
                        continue;
                    }
                    Ok(Node::Instance(instance))
                }
                PathStart::Root => {
                    let Some(&root) = tree
                        .roots
                        .get(identifier_key(&first.name))
                        .filter(|_| first.indices.is_empty())
                    else {
                        continue;
                    };
                    Ok(Node::Instance(root))
                }
            };
            match candidate.and_then(|node| self.descend(tree, node, rest)) {
                Err(Miss::Fault(found)) if !start.is_local() => {
                    fault.get_or_insert(found);
                }
                decided => return decided,
            }
        }
        if let Some(fault) = fault {
            return Err(Miss::Fault(fault));
        }
        if let (Some(object), Some(member)) = (object, rest.first()) {
            let member = member.clone();
            return Err(Miss::Member { object, member });
        }
        let name = &first.name;
        let message = if reference.root {
            format!("the design has no top-level module `{name}`")
        } else if self.is_open(reference.ctx.scope, first) {
            return Err(Miss::Unread);
        } else if let Some(undeclared) = &reference.undeclared {
            undeclared.clone()
        } else {
            format!("no scope `{name}` is found from here (IEEE 1800 §23.6, §23.8)")
        };
        Err(Miss::Fault(Diagnostic::error(
            Code::Undeclared,
            first.loc,
            message,
        )))
    }

    /// Whether a segment is the name of the module an instance is of.
    fn is_module_name(&self, instance: InstanceId, segment: &Segment) -> bool {
        let def = self.design().instance(instance).def;
        segment.indices.is_empty()
            && identifier_key(&self.design().def(def).name) == identifier_key(&segment.name)
    }

    /// The instance or the scope a segment names inside a scope, `None` when
    /// the scope has none of the name. An element of an array takes an
    /// index, and nothing else does (IEEE 1800 §23.6). A generate block
    /// written without a name has one for external interfaces alone, which
    /// is part of no hierarchical name (§23.6, §27.6).
    fn child(&self, tree: &Tree, scope: ScopeId, segment: &Segment) -> Option<Result<Node, Miss>> {
        let name = &segment.name;
        let fault = |message| {
            Some(Err(Miss::Fault(Diagnostic::error(
                Code::Undeclared,
                segment.loc,
                message,
            ))))
        };
        if matches!(
            self.non_value(scope, name),
            Some(NonValueName::LocalDefinition(_))
        ) {
            return fault(format!(
                "`{name}` names a local definition with no instance of that name"
            ));
        }
        let elements = tree
            .children
            .get(&(scope, identifier_key(name).to_owned()))?;
        let &(ref shape, first) = elements.first()?;
        if self.is_unnamed_generate(first) {
            return fault(format!(
                "`{name}` is the external name of a generate block without a name: no \
                 hierarchical name reads it (IEEE 1800 §23.6, §27.6)"
            ));
        }
        let written: Vec<i128> = segment.indices.iter().map(|&i| i128::from(i)).collect();
        match (shape.len(), written.len()) {
            (0, 0) => Some(Ok(first)),
            (_, 0) => fault(format!(
                "`{name}` is an array: a hierarchical name selects one element of it with an \
                 index (IEEE 1800 §23.6)"
            )),
            (0, _) => fault(format!("`{name}` is no array and takes no index")),
            (dimensions, count) if dimensions != count => fault(format!(
                "`{name}` is an array of {dimensions} dimension(s): an element of it takes one \
                 index for each, and this name has {count} (IEEE 1800 §23.6)"
            )),
            _ => elements
                .iter()
                .find(|(element, _)| *element == written)
                .map(|&(_, node)| Ok(node))
                .or_else(|| {
                    let written = match written.as_slice() {
                        [index] => index.to_string(),
                        indices => indices.iter().map(|i| format!("[{i}]")).collect(),
                    };
                    fault(format!("`{name}` has no element {written}"))
                }),
        }
    }

    fn is_unnamed_generate(&self, node: Node) -> bool {
        let Node::Scope(scope) = node else {
            return false;
        };
        self.plan_scopes
            .get(&scope)
            .is_some_and(|&scope| self.hierarchy.scopes[scope].is_unnamed_generate())
    }

    /// Follows the names after the first down from what the first names.
    fn descend(&self, tree: &Tree, mut node: Node, rest: &[Segment]) -> Result<Target, Miss> {
        for (position, segment) in rest.iter().enumerate() {
            let last = position + 1 == rest.len();
            // A clocking block declares its signals alone, `cb.q`.
            if let Node::Clocking(block) = node {
                let after = rest.get(position + 1);
                return Self::clockvar_of(self.design(), block, segment, after);
            }
            let scope = match node {
                Node::Instance(instance) => self.design().instance(instance).scope,
                Node::Scope(scope) => Some(scope),
                Node::Clocking(_) => None,
            };
            let object = scope.and_then(|scope| self.design().lookup(scope, &segment.name));
            match (object, last) {
                (Some(object), true) => return Ok(Target::Object(object)),
                (Some(object), false) => {
                    return Err(Miss::Member {
                        object,
                        member: rest[position + 1].clone(),
                    })
                }
                (None, _) => {}
            }
            match scope.and_then(|scope| self.child(tree, scope, segment)) {
                Some(child) => node = child?,
                None if scope
                    .is_some_and(|scope| self.declares_unread(tree, scope, &segment.name)) =>
                {
                    return Err(Miss::Unread);
                }
                None => {
                    let message = match scope.and_then(|scope| self.non_value(scope, &segment.name))
                    {
                        Some(genvar @ NonValueName::Genvar(_)) => {
                            self.value_error(genvar, &segment.name)
                        }
                        _ => self.missing_member(tree, node, &segment.name),
                    };
                    return Err(Miss::Fault(Diagnostic::error(
                        Code::Undeclared,
                        segment.loc,
                        message,
                    )));
                }
            }
        }
        Ok(Target::Node(node))
    }

    /// The name after a clocking block in a path: the signal of the block
    /// it names, `cb.q`, where it is the last name (IEEE 1800 §14.2.2).
    fn clockvar_of(
        design: &Design,
        block: ClockingId,
        segment: &Segment,
        after: Option<&Segment>,
    ) -> Result<Target, Miss> {
        let held = design.clocking_block(block);
        let name = held.name.clone().unwrap_or_default();
        let signal = held
            .signals
            .iter()
            .position(|signal| identifier_key(&signal.name) == identifier_key(&segment.name));
        let fault = |message: String| {
            Miss::Fault(Diagnostic::error(Code::Undeclared, segment.loc, message))
        };
        match (signal, after) {
            (Some(signal), None) => Ok(Target::Clockvar(ClockingVar {
                block,
                signal: signal as u32,
            })),
            (Some(_), Some(after)) => Err(fault(format!(
                "`{name}.{}` names a signal of a clocking block, which has no member `{}`",
                segment.name, after.name
            ))),
            (None, _) => Err(fault(format!(
                "the clocking block `{name}` declares no `{}`",
                segment.name
            ))),
        }
    }

    fn scope_kind(&self, tree: &Tree, scope: ScopeId) -> &'static str {
        match tree.subroutines.get(&scope) {
            Some(&id) if self.design().subroutine(id).kind == SubroutineKind::Task => "task",
            Some(_) => "function",
            None if self.plan_scopes.contains_key(&scope) => "generate block",
            None => "block",
        }
    }

    /// The kind of target with its indefinite article, as in `names an instance`.
    fn target_description(&self, tree: &Tree, target: Target) -> impl fmt::Display {
        let (article, kind) = match target {
            Target::Node(Node::Instance(_)) => ("an", "instance"),
            Target::Node(Node::Scope(scope)) => ("a", self.scope_kind(tree, scope)),
            Target::Node(Node::Clocking(_)) => ("a", "clocking block"),
            Target::Clockvar(_) => ("a", "signal of a clocking block"),
            Target::Object(_) => ("an", "object"),
        };
        fmt::from_fn(move |f| write!(f, "{article} {kind}"))
    }

    /// Report an instance by its definition's name and a block by its own.
    fn missing_member(&self, tree: &Tree, node: Node, member: &str) -> String {
        let design = self.design();
        let (kind, name) = match node {
            Node::Instance(instance) => {
                let def = design.def(design.instance(instance).def);
                let what = match def.kind {
                    DefKind::Module | DefKind::Macromodule => "module",
                    DefKind::Interface => "interface",
                    DefKind::Program => "program",
                    DefKind::Gate(_) => "gate",
                    DefKind::Udp => "user-defined primitive",
                };
                (what, def.name.as_str())
            }
            Node::Scope(scope) => {
                let name = &design.scope(scope).name;
                let name = match path_segments(name).as_deref() {
                    Some([segment]) => segment.identifier,
                    _ => name,
                };
                (self.scope_kind(tree, scope), name)
            }
            Node::Clocking(_) => unreachable!("clockvar_of reports missing clocking signals"),
        };
        format!("the {kind} `{name}` declares no `{member}`")
    }

    // ---- what elaboration did not read ----------------------------------

    /// Whether a scope declares `name` in something elaboration did not
    /// read, so that a path through it is a gap and no error: an instance
    /// that was reported, a port of an interface, a block of a statement
    /// that was not read or of a subroutine no call reaches.
    fn declares_unread(&self, tree: &Tree, scope: ScopeId, name: &str) -> bool {
        let key = identifier_key(name);
        if matches!(
            self.non_value(scope, name),
            Some(NonValueName::Block(_) | NonValueName::Instance(_))
        ) {
            return true;
        }
        let names = |node: &SyntaxNode| {
            node.descendants().any(|node| {
                node.kind() == NAME && node.first_token_text().map(identifier_key) == Some(key)
            })
        };
        let Some(&planned) = self.plan_scopes.get(&scope) else {
            return tree
                .subroutines
                .get(&scope)
                .and_then(|id| self.subroutine_nodes.get(id))
                .is_some_and(|node| {
                    plan::block_names(node)
                        .iter()
                        .any(|label| label.first_token_text().map(identifier_key) == Some(key))
                });
        };
        let planned = &self.hierarchy.scopes[planned];
        if !planned.incomplete_generates.is_empty() || planned.declares_instance(key) {
            return true;
        }
        let unread = planned.items.iter().any(|item| match item {
            ast::GenerateKind::Item(item) => is_unread_item(item) && names(item.syntax()),
            _ => false,
        });
        unread
            || self.design().scope(scope).parent.is_none()
                && self
                    .module_of(self.design().scope(scope).instance)
                    .and_then(|module| module.header())
                    .is_some_and(|header| {
                        header.syntax().descendants().any(|node| {
                            ast::PortDecl::cast(node.clone())
                                .is_some_and(|port| super::interface_port(&port))
                                && names(&node)
                        })
                    })
    }

    /// What a scope declares under a name that is no object.
    pub(super) fn non_value(&self, scope: ScopeId, name: &str) -> Option<NonValueName> {
        self.non_value_names
            .get(&scope)?
            .get(identifier_key(name))
            .copied()
    }

    fn module_of(&self, instance: InstanceId) -> Option<&ast::ModuleDecl> {
        self.modules[self.design().instance(instance).def.index()].as_ref()
    }

    /// Whether a name nothing in the hierarchy declares may come from what
    /// is around the module it is written in: an import (IEEE 1800 §23.7) or
    /// an item of the compilation unit, neither of which is elaborated.
    fn is_open(&self, scope: ScopeId, segment: &Segment) -> bool {
        let instance = self.design().scope(scope).instance;
        let imports = self.module_of(instance).is_some_and(|module| {
            module
                .syntax()
                .descendants()
                .any(|node| node.kind() == IMPORT_DECL)
        });
        let key = identifier_key(&segment.name);
        imports
            || self.hierarchy.files[segment.loc.unit as usize]
                .parse
                .syntax()
                .child_nodes(MODULE_ITEM)
                .any(|item| {
                    item.descendants().any(|node| {
                        node.kind() == IMPORT_DECL
                            || node.kind() == NAME
                                && node.first_token_text().map(identifier_key) == Some(key)
                    })
                })
    }

    // ---- the checks that waited -----------------------------------------

    fn check(&mut self, check: Check, met: &[Reference]) {
        match check {
            Check::Assignment {
                target,
                source,
                braces,
                loc,
                value,
                retype,
            } => {
                let target = match target {
                    Typed::Awaited(expr) => {
                        let Some(target) = self.assignment_target_type(expr) else {
                            return;
                        };
                        target
                    }
                    target => target,
                };
                if matches!(target, Typed::Known(DataType::Array(_))) && braces.concatenation {
                    self.unsupported(
                        Section::SvAssignments,
                        loc,
                        "an unpacked array concatenation",
                    );
                    return;
                }
                // No array takes the empty braces. A path that leads
                // nowhere is the one error of its assignment. A scalar
                // target still needs the other operands checked.
                if !braces.empty.is_empty() {
                    if matches!(target, Typed::Unknown) {
                        return;
                    }
                    for at in braces.empty {
                        self.error(Code::Assignment, at, EMPTY_BRACES.to_owned());
                    }
                }
                let source = match source {
                    Some(Typed::Awaited(expr)) => self.stored_type(expr).map(Typed::Known),
                    source => source,
                };
                let source = retype
                    .and_then(|read| self.retyped(*read, loc, met))
                    .map(Typed::Known)
                    .or_else(|| source.filter(|_| !self.reported_in_apart_from_selects(loc)));
                if let Some(source) = source {
                    self.compare_assigned(&target, &source, loc, value.text());
                }
            }
            Check::PatternAssignment { write, retype } => {
                match self.resolved_types(&retype.references, met) {
                    Some(hierarchical) => {
                        let lowered = plan::Lowered {
                            hierarchical: &hierarchical,
                            fixed_slices: &retype.fixed_slices,
                            formals: &retype.formals,
                            untaken: retype.untaken,
                        };
                        self.finish_pattern_assignment(&write, lowered);
                    }
                    // A name that leads nowhere was reported where it stands.
                    None => {
                        let (target, value) = (self.loc(&write.target), self.loc(&write.value));
                        self.drop_pattern_target(write.lhs, target, value);
                    }
                }
            }
            Check::TargetOperand(operand) => self.check_target_operand(operand),
            Check::Value {
                retype,
                target,
                constant,
                code,
            } => {
                let loc = self.loc(&retype.value);
                let read = if constant {
                    Read::Constant
                } else {
                    target.as_ref().map_or(Read::Alone, Read::In)
                };
                self.retyped_by(retype, loc, met, &read, code);
            }
            Check::Callees { value, found, code } => self.report_callees(value, found, code),
            Check::ReplicationCount {
                replication,
                needs_runtime,
            } => {
                let ctx = replication.ctx;
                let hierarchical = self.reference_types(&replication, met);
                let (node, expr) = (replication.value, replication.expr);
                let syntax = ast::Replication::from_syntax(node.clone());
                let (Some(count), Some(inner)) = (syntax.count(), syntax.operand()) else {
                    return;
                };
                let loc = self.loc(&count);
                let string = self.string_count_type(ctx, &count, inner.syntax(), &hierarchical);
                let runtime = needs_runtime
                    || (string.is_none() && self.reads_runtime_value(ctx, &count, &hierarchical));
                self.check_replication_count(loc, string, runtime);
                if !runtime {
                    self.check_packed_count(ctx, &node, expr, &hierarchical);
                }
            }
            Check::SelectOperand { operand, kind } => {
                let hierarchical = self.reference_types(&operand, met);
                if kind != SelectOperand::Index
                    && self.reads_runtime_value(operand.ctx, &operand.value, &hierarchical)
                {
                    self.nonconstant_operand(self.loc(&operand.value));
                } else {
                    self.check_select_operand(operand.ctx, &operand.value, kind, &hierarchical);
                }
            }
            Check::Cast {
                target,
                operand,
                loc,
            } => {
                if let Some(ty) = self.stored_type(operand) {
                    self.check_cast_operand(target, &ty, loc);
                }
            }
            Check::Edge { edge, expr, loc } => {
                if let Some(ty) = self.stored_type(expr) {
                    self.check_edge_type(edge, loc, &ty);
                }
            }
            Check::Terminal { instance, index } => self.check_terminal(instance, index, None),
            Check::Inout { ctx, index } => self.check_inout_actual(ctx, index),
            Check::Weight { expr, loc } => {
                if let Some(ty) = self.stored_type(expr) {
                    self.check_weight_type(loc, &ty);
                }
            }
            Check::Event {
                operand_of,
                expr,
                loc,
            } => {
                if let Some(ty) = self.stored_type(expr) {
                    self.check_event_type(operand_of, loc, &ty);
                }
            }
            Check::BitQuery { name, operand } => self.check_string_operand(&name, operand),
            Check::SystemDestination {
                destination,
                message,
            } => {
                self.check_system_destination(destination, message);
            }
            Check::RefActual { actual, formal, of } => {
                self.check_ref_object(actual, formal, &of);
            }
            Check::Foreach {
                stmt,
                array,
                array_loc,
                path,
                waiting,
            } => self.check_foreach(stmt, array, array_loc, &path, &waiting),
        }
    }

    /// A hierarchical read is not available during the first fold. Probe
    /// again with the resolved types, so `$bits(child.x)` stays constant.
    fn reads_runtime_value(
        &self,
        ctx: Ctx,
        node: &SyntaxNode,
        hierarchical: &[(SyntaxNode, DataType)],
    ) -> bool {
        self.inspect_operand(ctx, node, hierarchical, |evaluator| {
            evaluator.reads_runtime_value(node)
        })
    }

    /// What the evaluator reads of an operand of a connection or a target,
    /// at its own place and with the types its hierarchical names have.
    pub(super) fn inspect_operand<T>(
        &self,
        ctx: Ctx,
        node: &SyntaxNode,
        hierarchical: &[(SyntaxNode, DataType)],
        read: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        let lowered = plan::Lowered {
            hierarchical,
            ..self.lowered()
        };
        self.with_expression_site(ctx, self.loc(node), |site| {
            plan::inspect_expression_resolved(self.hierarchy, ctx.plan_scope, site, lowered, read).0
        })
    }

    fn reference_types(&self, retype: &Retype, met: &[Reference]) -> Vec<(SyntaxNode, DataType)> {
        retype
            .references
            .iter()
            .filter_map(|&index| self.resolved_reference_type(&met[index]))
            .collect()
    }

    /// What each of the references holds, and the formal type of each input
    /// a call among them takes, in the order of the source. `None` where a
    /// name leads nowhere.
    fn resolved_types(
        &self,
        references: &[usize],
        met: &[Reference],
    ) -> Option<Vec<(SyntaxNode, DataType)>> {
        let mut hierarchical = Vec::new();
        for &index in references {
            let reference = &met[index];
            hierarchical.push(self.resolved_reference_type(reference)?);
            if let Referred::Call(held) = &reference.kind {
                self.resolved_inputs(reference.expr, held, &mut hierarchical);
            }
        }
        hierarchical.sort_by_key(|(node, _)| node.text_range().start);
        Some(hierarchical)
    }

    /// The type of a value, read with what each hierarchical name inside it
    /// turned out to hold. A name that leads nowhere leaves it unknown.
    fn retyped(&mut self, retype: Retype, loc: Loc, met: &[Reference]) -> Option<DataType> {
        self.retyped_by(retype, loc, met, &Read::Alone, Code::Assignment)
    }

    /// [`Self::retyped`] reading the value as `read` says, and reporting what
    /// it finds under `code`.
    fn retyped_by(
        &mut self,
        retype: Retype,
        loc: Loc,
        met: &[Reference],
        read: &Read<'_>,
        code: Code,
    ) -> Option<DataType> {
        let Retype {
            ctx,
            fixed_slices,
            formals,
            untaken,
            references,
            by_operand,
            ref value,
            ..
        } = retype;
        let hierarchical = self.resolved_types(&references, met)?;
        let lowered = plan::Lowered {
            hierarchical: &hierarchical,
            fixed_slices: &fixed_slices,
            formals: &formals,
            untaken,
        };
        let mut depth_limited = false;
        let queried = self.with_expression_site(ctx, loc, |site| {
            plan::query_expression_resolved(
                self.hierarchy,
                ctx.plan_scope,
                site,
                lowered,
                |evaluator| {
                    let ty = read.of(evaluator, value);
                    depth_limited = evaluator.depth_limited();
                    ty
                },
            )
        });
        let found = match queried {
            Ok(ty) => return (ty != DataType::Error).then_some(ty),
            Err(found) => found,
        };
        let constant = matches!(read, Read::Constant);
        if !(depth_limited && by_operand) {
            self.report_resolved(loc, &found, code);
            if constant {
                self.report_callees(loc, found, code);
            }
            return None;
        }
        let (in_operands, aggregates) = self.type_operands(ctx, value, loc, lowered, read);
        self.report_resolved(loc, &in_operands, code);
        if constant {
            self.report_callees(loc, in_operands, code);
        }
        for aggregate in aggregates {
            if !self.reported_around_or_in(aggregate.loc) {
                self.report(aggregate);
            }
        }
        // The walk can also refuse an operator above the one it stopped at.
        // It says nothing new about one whose operand is in error.
        for diagnostic in &found {
            if !Evaluator::is_depth_error(&diagnostic.message)
                && !diagnostic
                    .loc
                    .is_some_and(|at| self.reported_in_apart_from_selects(at))
            {
                self.report_resolved(loc, std::slice::from_ref(diagnostic), code);
            }
        }
        None
    }

    /// Reports what a read with resolved names finds in the value at `loc`.
    /// Resolution checks casts and clockvar selects itself: their
    /// diagnostics stand, and a different operand is still reported.
    fn report_resolved(&mut self, loc: Loc, found: &[Diagnostic], code: Code) {
        for diagnostic in found {
            if !self.reported_around_or_in(diagnostic.loc) {
                self.report_in_value(loc, std::slice::from_ref(diagnostic), code);
            }
        }
    }

    /// Whether an error was reported, held back for a call or not, at a
    /// place that holds `at`.
    pub(super) fn reported_around(&self, at: Option<Loc>) -> bool {
        at.is_some_and(|at| {
            self.diagnostics
                .iter()
                .chain(self.deferring.iter().flatten())
                .any(|prior| {
                    prior.severity == crate::design::Severity::Error
                        && prior.loc.is_some_and(|reported| reported.contains(at))
                })
        })
    }

    /// Whether an error was reported at a place that holds `at`, or at one
    /// `at` holds: what the layer found of an operand says nothing new
    /// beside the error lowering reported in it.
    pub(super) fn reported_around_or_in(&self, at: Option<Loc>) -> bool {
        self.reported_around(at) || at.is_some_and(|at| self.reported_in(at))
    }

    /// Binding has put the actuals in formal order. Match them back to
    /// their written arguments by expression identity so named arguments
    /// take the right type and defaults stay in the callee (§13.5).
    fn resolved_inputs(
        &self,
        call: ExprId,
        held: &HeldCall,
        types: &mut Vec<(SyntaxNode, DataType)>,
    ) {
        let call = self.design().expr(call);
        // A failed binding retains the actuals in written order for
        // recovery. They cannot be paired with formals by position.
        if self.reported_in_apart_from_selects(call.loc) {
            return;
        }
        let ExprKind::Call {
            callee: Callee::Function(id),
            args,
        } = &call.kind
        else {
            return;
        };
        let supplied: HashMap<_, _> = held.supplied().collect();
        let formals = &self.design().subroutine(*id).arguments;
        for (formal, expr) in formals.iter().zip(args) {
            let Some(arg) = supplied.get(expr) else {
                continue;
            };
            if formal.direction != Direction::Input {
                continue;
            }
            types.push((arg.syntax().clone(), self.object_type(formal.object)));
        }
    }

    /// A `foreach` over an array named through a hierarchy, `foreach
    /// (u.a[j])` (IEEE 1800 §12.7.3; A.6.8), once every path names what it
    /// leads to: the loop variables take the dimensions of the array in the
    /// instance its path leads to, counted as a `foreach` counts them, the
    /// characters of a string among them. The rules of the header are read
    /// as they are where the array is declared around the loop. A path
    /// that leads nowhere was reported where it stands; one that leads to
    /// what is no array is an error at its name.
    fn check_foreach(
        &mut self,
        stmt: StmtId,
        array: ExprId,
        array_loc: Loc,
        path: &str,
        waiting: &[AwaitedVariable],
    ) {
        let object = match self.design().expr(array).kind {
            ExprKind::Ref(object) => object,
            ExprKind::Unsupported => return,
            _ => {
                self.error(Code::Loop, array_loc, foreach_no_dimension(path));
                return;
            }
        };
        let ty = self.design().r#type(self.design().object(object).ty);
        if ty.is_error() {
            return;
        }
        let dimensions = foreach_dimensions(ty);
        let characters = (ty.element == Element::String).then_some(dimensions.len());
        let count = dimensions.len() + usize::from(characters.is_some());
        if count == 0 {
            self.error(Code::Loop, array_loc, foreach_no_dimension(path));
            return;
        }
        let mut statement = self.design().stmt(stmt).clone();
        let StmtKind::Foreach { vars, .. } = &mut statement.kind else {
            unreachable!("a `foreach` over an array through a hierarchy is held as a `foreach`");
        };
        for waited in waiting {
            let Some(var) = waited.var else {
                continue;
            };
            let dim = if characters == Some(waited.index) {
                LoopDimension::Characters
            } else if let Some(dim) = dimensions.get(waited.index).copied() {
                LoopDimension::Bounds(dim)
            } else {
                self.error(
                    Code::Loop,
                    waited.loc,
                    foreach_past_dimensions(&waited.name, waited.index, path, count),
                );
                continue;
            };
            vars[waited.index] = Some(LoopVariable { var, dim });
        }
        self.builder.set_stmt(stmt, statement);
    }
}

/// Whether an item is one elaboration reports as not read
/// ([`Elaborator::unread_item`]).
fn is_unread_item(item: &Item) -> bool {
    !matches!(
        item,
        Item::Port(_)
            | Item::Param(_)
            | Item::Net(_)
            | Item::Var(_)
            | Item::Event(_)
            | Item::Genvar(_)
            | Item::Specparam(_)
            | Item::Assign(_)
            | Item::Instantiation(_)
            | Item::Defparam(_)
            | Item::Process(_)
            | Item::Function(_)
            | Item::Task(_)
            | Item::Generate(_)
            | Item::GenerateConstruct(_)
            | Item::Specify(_)
            | Item::Timeunit(_)
            | Item::ExternHeader(_)
            | Item::Module(_)
            | Item::Interface(_)
            | Item::Program(_)
            | Item::Error(_)
            | Item::Clocking(_)
    )
}

/// A path as an expression of the design writes it, each index by its value
/// in the instance: `u[1].x` for `u[N].x`.
fn reference_text(root: bool, segments: &[Segment]) -> String {
    let mut text = String::new();
    if root {
        text.push_str("$root");
    }
    for segment in segments {
        if !text.is_empty() {
            text.push('.');
        }
        Design::write_identifier(&mut text, &segment.name);
        for index in &segment.indices {
            text.push_str(&format!("[{index}]"));
        }
    }
    text
}
