//! The elaborated design: the instance tree, the objects every scope
//! declares, and the processes that run, with every expression and
//! statement resolved to a tree of indices.
//!
//! The kernel reads a [`Design`] and nothing else. A design holds no
//! syntax: its expressions and statements are trees of [`ExprId`] and
//! [`StmtId`] into the design's own tables, a name is an [`ObjectId`], a
//! literal is its value. What a part of the design came from is a [`Loc`],
//! which [`Design::place`] resolves to a file, a line and a column through
//! `` `include `` directives and macro expansions. The design note is
//! `docs/elaborated-design.md`.
//!
//! ```
//! use iapyx::elab::{elaborate, SourceFile};
//! use iapyx::design::SourceUnit;
//! use std::sync::Arc;
//!
//! let text = "module m(input wire a, output wire y); assign y = ~a; endmodule\n";
//! let parse = iapyx_syntax::parse(text);
//! let unit = SourceUnit::file("m.v", Arc::from(text));
//! let elaborated = elaborate(vec![SourceFile::with_source(parse, unit)], None);
//! assert!(!elaborated.has_errors(), "{}", elaborated.render());
//! let design = &elaborated.design;
//! let top = design.roots()[0];
//! assert_eq!(design.instance_path(top), "m");
//! assert_eq!(design.processes_of(top).count(), 1);
//! ```

/// Declares an enum whose every variant has one spelling, once. The header
/// gives the enum with its doc comment and derives, and names its two
/// lookups: the first takes a variant and returns its spelling, and is
/// public; the second takes a spelling and returns the variant it names,
/// when it is one, with the visibility the header gives. The rows give each
/// variant, with its doc comment and its spelling, and nothing else names a
/// variant: the enum, the list of every variant and both lookups all come
/// from the rows, so a variant is left out of none of them. The order of
/// the rows is the order of the variants and of the list.
macro_rules! spelled_enum {
    (
        $(#[$attr:meta])*
        $vis:vis enum $name:ident: $spelling:ident, $from_vis:vis $from:ident
        {
            $($(#[$variant_doc:meta])* $variant:ident => $text:literal,)*
        }
    ) => {
        $(#[$attr])*
        $vis enum $name {
            $($(#[$variant_doc])* $variant,)*
        }

        impl $name {
            /// Every variant, in the order declared.
            pub const ALL: &'static [$name] = &[$($name::$variant,)*];

            /// The spelling of the variant.
            pub fn $spelling(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)*
                }
            }

            /// The variant a spelling names, when it is one of them.
            // A spelling given to two variants names the first alone, so
            // the arm of the second can never be reached. A repeated
            // spelling is an error here, where it is otherwise a warning.
            #[deny(unreachable_patterns)]
            $from_vis fn $from(spelling: &str) -> Option<$name> {
                Some(match spelling {
                    $($text => $name::$variant,)*
                    _ => return None,
                })
            }
        }
    };
}

pub mod clocking;
pub mod diagnostic;
pub mod expr;
pub mod gate;
mod ports;
pub mod source;
pub mod specify;
pub mod stmt;
pub mod subroutine;
pub mod types;
pub mod udp;

use std::collections::HashMap;
use std::fmt;

use crate::typing::scope::identifier_key;
use iapyx_value::Vec4;

pub use clocking::{
    ClockingBlock, ClockingDirection, ClockingSignal, ClockingSkew, ClockingVar, SkewDelay,
};
pub use diagnostic::{render_all, Code, Diagnostic, Note, Section, Severity};
pub use expr::{
    BinaryOp, Callee, CastForm, CastTarget, Const, Expr, ExprKind, PatternElement, Select, UnaryOp,
};
pub(crate) use ports::{PortBinding, PortSelect};
pub use source::{Expansion, Loc, Place, Position, SourceUnit, Sources};
pub use specify::{
    DataSource, EdgeTransition, ModulePath, PathCondition, PathConnection, Polarity, PulseLimits,
    PulseStyle, PulseStyleDeclaration, TimingCheck, TimingCheckArgument, TimingCheckCondition,
    TimingCheckEdge, TimingCheckEvent, TimingCheckKind,
};
pub use stmt::{
    AssertionKind, CaseArm, CaseKind, Deferred, Delay, Edge, EventControl, Join, LoopDimension,
    LoopVariable, ProcdAssignKind, Qualifier, RandCaseArm, Sensitivity, Stmt, StmtKind,
    TimingControl,
};
pub use types::{
    Charge, Dim, Direction, Drive, Element, NetType, Scale, Strength, TimeScale, TimeUnit, Type,
};

pub use subroutine::{Argument, Initializer, Subroutine, SubroutineKind};
pub use udp::{Udp, UdpEdge, UdpEntry, UdpLevel, UdpNext, UdpSymbol};

macro_rules! index_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u32);

        impl $name {
            /// The index into the design's table.
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }

        impl From<u32> for $name {
            fn from(index: u32) -> Self {
                $name(index)
            }
        }
    };
}

index_type!(
    /// A definition of the design: a module, a built-in gate or a
    /// user-defined primitive.
    DefId
);
index_type!(
    /// An instance of a definition, in the instance tree.
    InstanceId
);
index_type!(
    /// A scope: an instance's, or a named block's.
    ScopeId
);
index_type!(
    /// A net, a variable, a parameter or an event an instance declares.
    ObjectId
);
index_type!(
    /// A data type.
    TypeId
);
index_type!(
    /// An expression of the design.
    ExprId
);
index_type!(
    /// A statement of the design.
    StmtId
);
index_type!(
    /// A process: what the kernel schedules.
    ProcessId
);
index_type!(
    /// A task or a function of the design.
    SubroutineId
);
index_type!(
    /// A module path of a specify block.
    PathId
);
index_type!(
    /// A pulse style or a showcancelled declaration of a specify block.
    PulseStyleId
);
index_type!(
    /// A system timing check of a specify block.
    TimingCheckId
);
index_type!(
    /// A clocking block of an instance.
    ClockingId
);

/// What a definition is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefKind {
    Module,
    Macromodule,
    Interface,
    Program,
    /// A gate or switch type of the language.
    Gate(GateKind),
    Udp,
}

spelled_enum! {
    /// A gate or switch type (IEEE 1364-2005 clause 7; IEEE 1800 clause 28).
    /// The order of the rows is the order of [`GateKind::ALL`], which is the
    /// order elaboration defines the types in and so the order of their
    /// definitions in a design.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum GateKind: name, pub from_name {
        And => "and",
        Nand => "nand",
        Or => "or",
        Nor => "nor",
        Xor => "xor",
        Xnor => "xnor",
        Buf => "buf",
        Not => "not",
        Bufif0 => "bufif0",
        Bufif1 => "bufif1",
        Notif0 => "notif0",
        Notif1 => "notif1",
        Nmos => "nmos",
        Pmos => "pmos",
        Cmos => "cmos",
        Rnmos => "rnmos",
        Rpmos => "rpmos",
        Rcmos => "rcmos",
        Tran => "tran",
        Tranif0 => "tranif0",
        Tranif1 => "tranif1",
        Rtran => "rtran",
        Rtranif0 => "rtranif0",
        Rtranif1 => "rtranif1",
        Pullup => "pullup",
        Pulldown => "pulldown",
    }
}

impl GateKind {
    /// How many terminals the gate takes: the fewest, and the most when
    /// the count is fixed.
    pub fn terminals(self) -> (usize, Option<usize>) {
        match self {
            GateKind::And
            | GateKind::Nand
            | GateKind::Or
            | GateKind::Nor
            | GateKind::Xor
            | GateKind::Xnor
            | GateKind::Buf
            | GateKind::Not => (2, None),
            GateKind::Bufif0
            | GateKind::Bufif1
            | GateKind::Notif0
            | GateKind::Notif1
            | GateKind::Nmos
            | GateKind::Pmos
            | GateKind::Rnmos
            | GateKind::Rpmos
            | GateKind::Tranif0
            | GateKind::Tranif1
            | GateKind::Rtranif0
            | GateKind::Rtranif1 => (3, Some(3)),
            GateKind::Cmos | GateKind::Rcmos => (4, Some(4)),
            GateKind::Tran | GateKind::Rtran => (2, Some(2)),
            GateKind::Pullup | GateKind::Pulldown => (1, None),
        }
    }

    /// How many of the gate's first terminals are outputs, and so must be
    /// connected to something that takes a value.
    pub fn outputs(self) -> (usize, Option<usize>) {
        match self {
            GateKind::Buf | GateKind::Not | GateKind::Pullup | GateKind::Pulldown => (1, None),
            GateKind::Tran
            | GateKind::Tranif0
            | GateKind::Tranif1
            | GateKind::Rtran
            | GateKind::Rtranif0
            | GateKind::Rtranif1 => (0, Some(0)),
            _ => (1, Some(1)),
        }
    }
}

/// A port of a definition, as its header lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// The name an instance connects: empty for a blank slot in a non-ANSI
    /// header, and for a port a header binds to a select of its object,
    /// `bus[1]`, which has no name and connects by position alone (IEEE
    /// 1364-2005 §12.3.2). `.SEL(bus[1])` names the port `SEL`.
    pub name: String,
    /// The local object name, such as `sig` in `.EXT(sig)` or `bus` in
    /// `bus[1]` (IEEE 1364-2005 §12.3.2), and in `input .EXT(sig)` of an
    /// ANSI-style header (IEEE 1800 §23.2.2.2). A port written with an empty
    /// pair of parentheses, `.E()`, binds nothing and has an empty object
    /// name, and so has a port whose expression or concatenation
    /// elaboration reported and does not bind.
    pub object: Option<String>,
    /// The objects a concatenation in the header binds the port to, one
    /// per reference and in order: `b` and `c` for `.CX({b, c})` or
    /// `{b, c}` (IEEE 1364-2005 §12.3.2). Empty for every other port. Such
    /// a port binds a concatenation of its members, which
    /// [`Design::port_select`] gives for each instance.
    pub members: Vec<String>,
    /// `None` for a blank slot or a port with no direction declaration.
    pub direction: Option<Direction>,
    /// Whether the header declares the input with a default value,
    /// `input logic a = 1'b0` (IEEE 1800 §23.2.2.4): an instance that
    /// leaves the port unconnected takes it, and so does a `.*` that finds
    /// no name of the port in the instantiating scope (§23.3.2.4).
    pub default: bool,
    pub loc: Loc,
}

impl Port {
    /// The name of the object the port binds: its own, or the one its
    /// header names apart from it. Empty for a slot with no local binding
    /// and for a port bound to a concatenation, whose objects
    /// [`Self::objects`] names.
    /// For a selected port, [`Design::port_select`] gives the part of the
    /// object bound in each instance.
    pub fn object_name(&self) -> &str {
        if !self.members.is_empty() {
            return "";
        }
        self.object.as_deref().unwrap_or(&self.name)
    }

    /// The local object names in header order. A concatenation yields its
    /// members and a blank slot yields no names.
    pub fn objects(&self) -> impl Iterator<Item = &str> {
        let single = self.object_name();
        (!single.is_empty())
            .then_some(single)
            .into_iter()
            .chain(self.members.iter().map(String::as_str))
    }
}

/// A parameter of a definition's header, with its default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub loc: Loc,
}

/// A definition the design instantiates.
#[derive(Clone, Debug, PartialEq)]
pub struct Def {
    pub name: String,
    pub kind: DefKind,
    /// Where the definition was written; `None` for a built-in gate.
    pub loc: Option<Loc>,
    /// The ports in the order the header lists them. A gate has none:
    /// its terminals are positional.
    pub ports: Vec<Port>,
    /// The parameters the header lists, in order.
    pub params: Vec<Param>,
}

/// What an instance connects to one port of its definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    /// The port, by its index in the definition's list.
    pub port: Option<u32>,
    /// The expression, or `None` for an open or disconnected port.
    /// Where the elements of an instance array reach one [`ExprId`] that
    /// calls a function, it is one evaluation, whose result they share.
    pub expr: Option<ExprId>,
    pub loc: Loc,
}

/// One instance of the instance tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub def: DefId,
    /// The instance's name; empty when the construct allows none, as a
    /// gate's does.
    pub name: String,
    pub parent: Option<InstanceId>,
    /// The enclosing scope in the parent instance, including generate blocks.
    pub parent_scope: Option<ScopeId>,
    pub children: Vec<InstanceId>,
    /// The scope the instance declares its objects in; `None` for a
    /// gate, which declares nothing.
    pub scope: Option<ScopeId>,
    pub processes: Vec<ProcessId>,
    /// The module paths the specify blocks of the instance declare, in
    /// the order they are written (IEEE 1364-2005 clause 14; IEEE 1800
    /// clause 30).
    pub paths: Vec<PathId>,
    /// The pulse style and showcancelled declarations of the specify blocks
    /// of the instance, in the order they are written (IEEE 1364-2005
    /// §14.6.4; IEEE 1800 §30.7.4).
    pub pulse_styles: Vec<PulseStyleId>,
    /// The system timing checks the specify blocks of the instance hold, in
    /// the order they are written (IEEE 1364-2005 clause 15; IEEE 1800
    /// clause 31).
    pub timing_checks: Vec<TimingCheckId>,
    /// The clocking blocks the instance declares, in the order they are
    /// written (IEEE 1800 clause 14).
    pub clocking_blocks: Vec<ClockingId>,
    /// The default clocking block of the instance (IEEE 1800 §14.11), when
    /// it declares one.
    pub default_clocking: Option<ClockingId>,
    pub connections: Vec<Connection>,
    /// The delay of an instance of a user-defined primitive: one value, or
    /// the rise and fall values in the order written (IEEE 1800-2017 A.5.4
    /// `delay2`). `None` without one, and for every other instance; the
    /// delay of a gate is on its process ([`ProcessKind::Gate`]).
    pub delay: Option<Delay>,
    pub time_scale: Option<TimeScale>,
    pub loc: Loc,
}

/// The construct a scope comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    /// An instance's own scope.
    Instance,
    /// A generate block (IEEE 1800 §27), one iteration of a loop included.
    Generate,
    /// A block of statements, named or not: `begin`, `fork` or the scope of
    /// a loop's variables (IEEE 1800 §9.3).
    Block,
    /// A task or a function.
    Subroutine,
}

/// A scope: an instance's own, a generate block's, a named block's (IEEE
/// 1364-2005 §9.8.1) or a subroutine's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub kind: ScopeKind,
    pub name: String,
    pub parent: Option<ScopeId>,
    pub instance: InstanceId,
    /// The objects declared in the scope, in source order.
    pub objects: Vec<ObjectId>,
    pub loc: Loc,
}

/// The advisory access modifier on a net declaration
/// (IEEE 1364-2005 §4.3.2 and IEEE 1800-2023 §6.9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorKind {
    Scalared,
    Vectored,
}

/// The strength, the charge, the delay and the vector kind a net's
/// declaration gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetProps {
    pub drive: Option<Drive>,
    pub charge: Option<Charge>,
    pub delay: Option<Delay>,
    pub vector: Option<VectorKind>,
}

/// Where an instance's parameter value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterOrigin {
    Default,
    Positional,
    Named,
    Defparam,
}

/// What an object is.
#[derive(Clone, Debug, PartialEq)]
pub enum ObjKind {
    Net(NetType),
    Var,
    /// A parameter or a localparam, with its default as written and its
    /// value once evaluated.
    Param {
        local: bool,
        default: Option<Loc>,
        value: Option<Const>,
        origin: ParameterOrigin,
        value_loc: Option<Loc>,
    },
    /// A specparam of a module body, with its value once evaluated (IEEE
    /// 1364-2005 §3.12; IEEE 1800 §6.20.5). It gives a delay or a timing
    /// check its value; no parameter takes its value from it.
    Specparam {
        value: Option<Const>,
        /// Whether its references must follow its declaration: not so for
        /// one a specify block declares (IEEE 1800-2017 §6.20.5).
        ordered: bool,
    },
    Event,
}

impl ObjKind {
    /// Includes named event variables (IEEE 1800 §15.5).
    pub fn is_variable(&self) -> bool {
        matches!(self, Self::Var | Self::Event)
    }
}

/// A net, a variable, a parameter, a specparam or an event that a scope declares.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub name: String,
    pub scope: ScopeId,
    pub kind: ObjKind,
    pub ty: TypeId,
    /// The direction, when the object is a port. An object the explicit
    /// ports of an ANSI-style header bind, `input .EXT(sig)`, has the
    /// direction they give it: `Inout` where some are inputs and some are
    /// outputs, and `Ref` where one is a `ref`.
    pub port: Option<Direction>,
    /// Whether the rules for implicit nets declared the object.
    pub implicit: bool,
    /// Whether a variable or named event has automatic storage (IEEE 1800
    /// §6.21): one of a block, a loop variable, one a task or function
    /// declares `automatic`, or an argument, a body variable or the return
    /// variable of an `automatic` task or function.
    /// Each entry or call has separate storage.
    /// Forked processes extend the lifetime of their enclosing activations:
    /// after `join_any` or `join_none` a child can still use its own call's
    /// variables, including those declared outside the fork. The activation
    /// lasts through scope exit and completion of its spawned processes.
    pub automatic: bool,
    /// A net's strength, charge and delay.
    pub net: Option<NetProps>,
    pub loc: Loc,
}

/// Which construct a procedural process comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Construct {
    /// A static variable's declaration assignment, applied before processes start.
    VariableInit,
    Initial,
    Always,
    AlwaysComb,
    AlwaysFF,
    AlwaysLatch,
    Final,
}

/// One assignment of a continuous assignment statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assign {
    pub lhs: ExprId,
    pub rhs: ExprId,
    pub loc: Loc,
}

/// What a process runs.
#[derive(Clone, Debug, PartialEq)]
pub enum ProcessKind {
    /// A variable initializer, an `initial`, an `always` or a `final` construct with its
    /// statement.
    Procedural { construct: Construct, body: StmtId },
    /// A continuous assignment, or a net declaration assignment.
    Continuous {
        assigns: Box<[Assign]>,
        drive: Option<Drive>,
        delay: Option<Delay>,
    },
    /// A gate or switch instance of the parent instance.
    Gate {
        instance: InstanceId,
        drive: Option<Drive>,
        delay: Option<Delay>,
    },
}

/// What the kernel schedules: a process of one instance.
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub kind: ProcessKind,
    pub instance: InstanceId,
    pub scope: ScopeId,
    pub loc: Loc,
}

/// What a hierarchical path names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Instance(InstanceId),
    Scope(ScopeId),
    Object(ObjectId),
}

/// An elaborated design.
#[derive(Debug)]
pub struct Design {
    pub sources: Sources,
    defs: Vec<Def>,
    instances: Vec<Instance>,
    scopes: Vec<Scope>,
    block_segments: HashMap<ScopeId, usize>,
    /// The finest time precision the sources declare or an instance has.
    time_precision: Option<Scale>,
    objects: Vec<Object>,
    types: Vec<Type>,
    exprs: Vec<Expr>,
    stmts: Vec<Stmt>,
    processes: Vec<Process>,
    subroutines: Vec<Subroutine>,
    paths: Vec<ModulePath>,
    pulse_styles: Vec<PulseStyleDeclaration>,
    timing_checks: Vec<TimingCheck>,
    clocking_blocks: Vec<ClockingBlock>,
    udps: Vec<Udp>,
    roots: Vec<InstanceId>,
    /// Where the constructs elaboration could not read were, so a tool
    /// can tell a design nothing is missing from.
    unread: Vec<Loc>,
    names: HashMap<(ScopeId, Box<str>), ObjectId>,
    /// Bound ref port declarations, each mapped to the ultimate variable.
    ref_bindings: HashMap<ObjectId, ObjectId>,
    /// Exceptions to a whole-object binding, by instance and header slot.
    /// A rejected expression has an entry with no lvalue. It must never
    /// fall back to the whole object named by the definition.
    port_selects: HashMap<(InstanceId, u32), Option<ExprId>>,
    /// The hierarchical name each expression was written as, `u[1].x`, with
    /// its indexes evaluated: the text of the reference.
    reference_names: HashMap<ExprId, Box<str>>,
    /// What elaboration knows of the expressions of the specify blocks,
    /// which an annotator reads.
    specify: SpecifyFacts,
}

/// What elaboration read of the specify blocks beside their expressions.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SpecifyFacts {
    /// The value of each constant expression under the `min`, `typ` and
    /// `max` selections, as the constant evaluator gives it.
    pub constants: HashMap<ExprId, [Option<Const>; 3]>,
    /// Each condition as the source spells it, white space apart.
    pub conditions: HashMap<ExprId, Box<str>>,
    /// Timing conditions with a scalar operator applied to a sampled signal.
    pub timing_conditions: HashMap<ExprId, TimingCheckCondition>,
    /// The bits each terminal names: the lowest, counted from the least
    /// significant bit of its object, and how many.
    pub terminals: HashMap<ExprId, (u64, u64)>,
    /// The specparams the value of each specparam reads.
    pub specparam_reads: HashMap<ObjectId, Vec<ObjectId>>,
    /// The value of each specparam under the `min`, `typ` and `max`
    /// selections.
    pub specparam_values: HashMap<ObjectId, [Option<Const>; 3]>,
    /// The values of the constant select operands of port connections that
    /// are not literals.
    pub select_constants: HashMap<ExprId, i64>,
}

/// Puts a design together, table by table.
#[derive(Debug)]
pub(crate) struct Builder {
    design: Design,
}

impl Builder {
    pub fn new(sources: Sources) -> Self {
        Builder {
            design: Design {
                sources,
                defs: Vec::new(),
                instances: Vec::new(),
                scopes: Vec::new(),
                block_segments: HashMap::new(),
                time_precision: None,
                objects: Vec::new(),
                types: Vec::new(),
                exprs: Vec::new(),
                stmts: Vec::new(),
                processes: Vec::new(),
                subroutines: Vec::new(),
                paths: Vec::new(),
                pulse_styles: Vec::new(),
                timing_checks: Vec::new(),
                clocking_blocks: Vec::new(),
                udps: Vec::new(),
                roots: Vec::new(),
                unread: Vec::new(),
                names: HashMap::new(),
                ref_bindings: HashMap::new(),
                port_selects: HashMap::new(),
                reference_names: HashMap::new(),
                specify: SpecifyFacts::default(),
            },
        }
    }

    pub fn add_type(&mut self, ty: Type) -> TypeId {
        let id = TypeId::from(self.design.types.len() as u32);
        self.design.types.push(ty);
        id
    }

    pub fn add_def(&mut self, def: Def) -> DefId {
        let id = DefId::from(self.design.defs.len() as u32);
        self.design.defs.push(def);
        id
    }

    pub fn add_scope(&mut self, scope: Scope) -> ScopeId {
        let id = ScopeId::from(self.design.scopes.len() as u32);
        self.design.scopes.push(scope);
        id
    }

    pub fn set_block_segment(&mut self, scope: ScopeId, ordinal: usize) {
        self.design.block_segments.insert(scope, ordinal);
    }

    pub fn add_object(&mut self, object: Object) -> ObjectId {
        let id = ObjectId::from(self.design.objects.len() as u32);
        let key = (object.scope, Box::from(identifier_key(&object.name)));
        self.design.names.insert(key, id);
        self.design.scopes[object.scope.index()].objects.push(id);
        self.design.objects.push(object);
        id
    }

    /// Completes the type of an already declared object.
    pub fn set_object_type(&mut self, id: ObjectId, ty: TypeId) {
        self.design.objects[id.index()].ty = ty;
    }

    /// A variable declared before its port direction is visible from this declaration.
    pub(crate) fn set_object_declaration(&mut self, id: ObjectId, ty: TypeId, loc: Loc) {
        let object = &mut self.design.objects[id.index()];
        object.ty = ty;
        object.loc = loc;
    }

    pub fn add_expr(&mut self, expr: Expr) -> ExprId {
        let id = ExprId::from(self.design.exprs.len() as u32);
        self.design.exprs.push(expr);
        id
    }

    /// The hierarchical name an expression is written as.
    pub fn set_reference_name(&mut self, id: ExprId, name: String) {
        self.design.reference_names.insert(id, name.into());
    }

    /// Gives a hierarchical name the object it refers to, which can be
    /// lowered after the expression that names it.
    pub fn set_reference(&mut self, id: ExprId, object: ObjectId) {
        self.design.exprs[id.index()].kind = ExprKind::Ref(object);
    }

    /// Gives the argument of a system task the scope it names, which is
    /// known when the whole hierarchy is lowered.
    pub fn set_scope_reference(&mut self, id: ExprId, found: Found) {
        self.design.exprs[id.index()].kind = ExprKind::Scope(found);
    }

    /// Gives a name that leads to a signal of a clocking block the clockvar
    /// it names, which is known when the whole hierarchy is lowered.
    pub fn set_clocking_var(&mut self, id: ExprId, var: ClockingVar) {
        self.design.exprs[id.index()].kind = ExprKind::Clockvar(var);
    }

    /// Gives a name that leads to a clocking block the block it names.
    pub fn set_clocking_event(&mut self, id: ExprId, block: ClockingId) {
        self.design.exprs[id.index()].kind = ExprKind::ClockingEvent(block);
    }

    /// Gives an expression held for the path of a call through a hierarchy
    /// the call it stands for, which is known when every scope is lowered.
    pub fn set_expr(&mut self, id: ExprId, kind: ExprKind) {
        self.design.exprs[id.index()].kind = kind;
    }

    pub fn add_stmt(&mut self, stmt: Stmt) -> StmtId {
        let id = StmtId::from(self.design.stmts.len() as u32);
        self.design.stmts.push(stmt);
        id
    }

    /// A statement's index before its content is known, for a block that
    /// names itself; fill it with [`Builder::set_stmt`].
    pub fn reserve_stmt(&mut self) -> StmtId {
        self.add_stmt(Stmt {
            kind: StmtKind::Unsupported,
            loc: Loc::new(0, 0, 0),
        })
    }

    pub fn set_stmt(&mut self, id: StmtId, stmt: Stmt) {
        self.design.stmts[id.index()] = stmt;
    }

    /// Gives a parameter the lowered expression of its default.
    pub fn add_process(&mut self, process: Process) -> ProcessId {
        let id = ProcessId::from(self.design.processes.len() as u32);
        self.design.instances[process.instance.index()]
            .processes
            .push(id);
        self.design.processes.push(process);
        id
    }

    /// A subroutine's index before its body is lowered, so that a call in
    /// its own body can name it; fill it with [`Builder::set_subroutine`].
    pub fn reserve_subroutine(&mut self) -> SubroutineId {
        let id = SubroutineId::from(self.design.subroutines.len() as u32);
        self.design.subroutines.push(Subroutine {
            name: String::new(),
            scope: ScopeId::from(0),
            own: ScopeId::from(0),
            instance: InstanceId::from(0),
            kind: SubroutineKind::Task,
            automatic: false,
            arguments: Vec::new(),
            initializers: Vec::new(),
            body: None,
            loc: Loc::new(0, 0, 0),
        });
        id
    }

    pub fn set_subroutine(&mut self, id: SubroutineId, subroutine: Subroutine) {
        self.design.subroutines[id.index()] = subroutine;
    }

    /// Gives an instance a module path of one of its specify blocks.
    /// The record of what an annotator reads of the specify blocks.
    pub fn specify_facts(&mut self) -> &mut SpecifyFacts {
        &mut self.design.specify
    }

    pub fn add_path(&mut self, path: ModulePath) -> PathId {
        let id = PathId::from(self.design.paths.len() as u32);
        self.design.instances[path.instance.index()].paths.push(id);
        self.design.paths.push(path);
        id
    }

    /// Gives a module path the limits of the `PATHPULSE$` specparam it takes.
    pub fn set_pulse_limits(&mut self, path: PathId, limits: PulseLimits) {
        self.design.paths[path.index()].pulse_limits = Some(limits);
    }

    /// Gives an instance a pulse style or a showcancelled declaration of one
    /// of its specify blocks.
    pub fn add_pulse_style(&mut self, declaration: PulseStyleDeclaration) -> PulseStyleId {
        let id = PulseStyleId::from(self.design.pulse_styles.len() as u32);
        self.design.instances[declaration.instance.index()]
            .pulse_styles
            .push(id);
        self.design.pulse_styles.push(declaration);
        id
    }

    /// Gives an instance a system timing check of one of its specify blocks.
    pub fn add_timing_check(&mut self, check: TimingCheck) -> TimingCheckId {
        let id = TimingCheckId::from(self.design.timing_checks.len() as u32);
        self.design.instances[check.instance.index()]
            .timing_checks
            .push(id);
        self.design.timing_checks.push(check);
        id
    }

    /// Holds the declaration of a user-defined primitive.
    pub fn add_udp(&mut self, udp: Udp) {
        self.design.udps.push(udp);
    }

    /// Gives an instance a clocking block it declares.
    pub fn add_clocking_block(&mut self, block: ClockingBlock) -> ClockingId {
        let id = ClockingId::from(self.design.clocking_blocks.len() as u32);
        self.design.instances[block.instance.index()]
            .clocking_blocks
            .push(id);
        self.design.clocking_blocks.push(block);
        id
    }

    /// Makes a clocking block the default one of its instance (IEEE 1800
    /// §14.11).
    pub fn set_default_clocking(&mut self, instance: InstanceId, block: ClockingId) {
        self.design.instances[instance.index()].default_clocking = Some(block);
    }

    pub fn add_instance(&mut self, instance: Instance) -> InstanceId {
        let id = InstanceId::from(self.design.instances.len() as u32);
        if let Some(parent) = instance.parent {
            self.design.instances[parent.index()].children.push(id);
        }
        self.design.instances.push(instance);
        id
    }

    /// Records where a construct elaboration could not read was.
    pub fn add_unread(&mut self, loc: Loc) {
        self.design.unread.push(loc);
    }

    pub fn add_root(&mut self, root: InstanceId) {
        self.design.roots.push(root);
    }

    /// Lists a scope's objects in source order.
    pub fn sort_scope(&mut self, scope: ScopeId) {
        let objects = &self.design.scopes[scope.index()].objects;
        let mut order: Vec<ObjectId> = objects.clone();
        order.sort_by_key(|object| self.design.objects[object.index()].loc.start);
        self.design.scopes[scope.index()].objects = order;
    }

    /// Gives an instance the scope it declares its objects in.
    pub fn set_scope(&mut self, instance: InstanceId, scope: ScopeId) {
        self.design.instances[instance.index()].scope = Some(scope);
    }

    pub fn bind_ref_port(
        &mut self,
        instance: InstanceId,
        index: usize,
        formal: ObjectId,
        storage: Option<ObjectId>,
    ) {
        if let Some(storage) = storage {
            self.design.ref_bindings.insert(formal, storage);
        } else {
            self.design.instances[instance.index()].connections[index].expr = None;
        }
    }

    /// Gives a port of an instance what it connects to: the part of its
    /// actual an element of an instance array takes, or nothing when the
    /// actual is reported and the port is left unconnected.
    pub fn set_connection(&mut self, instance: InstanceId, port: usize, expr: Option<ExprId>) {
        self.design.instances[instance.index()].connections[port].expr = expr;
    }

    /// Combines an explicit port's direction with those already given to
    /// the object, including by an ordinary ANSI declaration. A reference
    /// determines storage even when another port also uses the object.
    pub fn add_port_direction(&mut self, object: ObjectId, direction: Direction) {
        let port = &mut self.design.objects[object.index()].port;
        *port = Some(match (*port, direction) {
            (Some(Direction::Ref), _) | (_, Direction::Ref) => Direction::Ref,
            (Some(previous), _) if previous != direction => Direction::Inout,
            _ => direction,
        });
    }

    /// Records a select or concatenation, or a failed binding.
    pub fn bind_port_select(&mut self, instance: InstanceId, port: usize, select: Option<ExprId>) {
        self.design
            .port_selects
            .insert((instance, port as u32), select);
    }

    /// Gives an instance the time scale its delays are read in.
    pub fn set_time_scale(&mut self, instance: InstanceId, scale: Option<TimeScale>) {
        self.design.instances[instance.index()].time_scale = scale;
        if let Some(scale) = scale {
            self.declare_time_precision(scale.precision);
        }
    }

    /// Takes a time precision into the design-wide one, which is the finest.
    pub fn declare_time_precision(&mut self, precision: Scale) {
        let finest = &mut self.design.time_precision;
        if finest.is_none_or(|finest| precision.femtoseconds() < finest.femtoseconds()) {
            *finest = Some(precision);
        }
    }

    pub fn design(&self) -> &Design {
        &self.design
    }

    pub fn finish(self) -> Design {
        self.design
    }
}

impl Design {
    pub fn sources(&self) -> &Sources {
        &self.sources
    }

    /// The global time precision: the finest of the precisions the
    /// `` `timescale `` directives and the `timeunit` and `timeprecision`
    /// declarations give, and of those of the instances (IEEE 1800-2017
    /// §3.14.3). `None` when nothing gives one.
    pub fn time_precision(&self) -> Option<Scale> {
        self.time_precision
    }

    /// The user-defined primitives of the design, in the order they were
    /// declared.
    pub fn udps(&self) -> &[Udp] {
        &self.udps
    }

    /// The user-defined primitive a definition declares (IEEE 1364-2005
    /// clause 8; IEEE 1800 clause 29); `None` for any other definition.
    pub fn udp(&self, def: DefId) -> Option<&Udp> {
        self.udps.iter().find(|udp| udp.def == def)
    }

    pub fn defs(&self) -> &[Def] {
        &self.defs
    }

    pub fn def(&self, id: DefId) -> &Def {
        &self.defs[id.index()]
    }

    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    pub fn instance(&self, id: InstanceId) -> &Instance {
        &self.instances[id.index()]
    }

    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }

    pub fn scope(&self, id: ScopeId) -> &Scope {
        &self.scopes[id.index()]
    }

    pub fn objects(&self) -> &[Object] {
        &self.objects
    }

    pub fn object(&self, id: ObjectId) -> &Object {
        &self.objects[id.index()]
    }

    /// The variable whose storage a reference to this declaration reads or writes.
    /// An ordinary variable or a top-level variable port owns its storage.
    /// An instantiated `ref` port shares its actual's storage, including
    /// through other ports. An unbound instance `ref` port or a non-variable
    /// returns `None`.
    pub fn variable_storage(&self, id: ObjectId) -> Option<ObjectId> {
        let object = self.object(id);
        if !object.kind.is_variable() {
            return None;
        }
        if object.port == Some(Direction::Ref)
            // A port is declared in the scope of its instance alone; an
            // argument a `ref` formal of a task or a function names is
            // declared in the scope of the subroutine, inside it.
            && self.scope(object.scope).parent.is_none()
            && self
                .instance(self.scope(object.scope).instance)
                .parent
                .is_some()
        {
            self.ref_bindings.get(&id).copied()
        } else {
            Some(id)
        }
    }

    /// What a port of the definition binds in this instance when the
    /// header does not bind it to the whole of one object: the
    /// select of part of one, `bus[1]` or `bus[3:0]`, or the concatenation
    /// of its references, `{b, c[1]}` (IEEE 1364-2005 §12.3.2), as an
    /// lvalue in the scope of the instance, read with the parameters of
    /// the instance. `None` for a port that binds the whole object
    /// `Port::object_name` names or a port without a valid binding.
    pub fn port_select(&self, instance: InstanceId, port: usize) -> Option<ExprId> {
        self.port_selects
            .get(&(instance, port as u32))
            .copied()
            .flatten()
    }

    pub(crate) fn specify_facts(&self) -> &SpecifyFacts {
        &self.specify
    }

    pub fn types(&self) -> &[Type] {
        &self.types
    }

    pub fn r#type(&self, id: TypeId) -> &Type {
        &self.types[id.index()]
    }

    pub fn exprs(&self) -> &[Expr] {
        &self.exprs
    }

    pub fn expr(&self, id: ExprId) -> &Expr {
        &self.exprs[id.index()]
    }

    /// The object a path terminal or a check event names, below its selects.
    pub(crate) fn root_object(&self, mut expr: ExprId) -> Option<ObjectId> {
        loop {
            match self.expr(expr).kind {
                ExprKind::Ref(object) => return Some(object),
                ExprKind::Select { base, .. } => expr = base,
                _ => return None,
            }
        }
    }

    /// Visit an expression and then each operand's subtree in written order.
    pub(crate) fn walk_expr(&self, root: ExprId) -> impl Iterator<Item = &Expr> {
        let mut pending = vec![root];
        std::iter::from_fn(move || {
            let expr = self.expr(pending.pop()?);
            pending.extend(expr.operands().into_iter().rev());
            Some(expr)
        })
    }

    pub fn stmts(&self) -> &[Stmt] {
        &self.stmts
    }

    pub fn stmt(&self, id: StmtId) -> &Stmt {
        &self.stmts[id.index()]
    }

    pub fn processes(&self) -> &[Process] {
        &self.processes
    }

    pub fn process(&self, id: ProcessId) -> &Process {
        &self.processes[id.index()]
    }

    /// The tasks and functions of the design, in the order they were
    /// declared, an instance at a time.
    pub fn subroutines(&self) -> &[Subroutine] {
        &self.subroutines
    }

    pub fn subroutine(&self, id: SubroutineId) -> &Subroutine {
        &self.subroutines[id.index()]
    }

    /// The tasks and functions declared in a scope.
    pub fn subroutines_of(&self, scope: ScopeId) -> impl Iterator<Item = SubroutineId> + '_ {
        self.subroutines
            .iter()
            .enumerate()
            .filter(move |(_, subroutine)| subroutine.scope == scope)
            .map(|(index, _)| SubroutineId::from(index as u32))
    }

    /// The module paths of the design, in the order they were declared,
    /// an instance at a time.
    pub fn paths(&self) -> &[ModulePath] {
        &self.paths
    }

    pub fn path(&self, id: PathId) -> &ModulePath {
        &self.paths[id.index()]
    }

    /// The module paths the specify blocks of an instance declare, in the
    /// order they are written.
    pub fn paths_of(&self, instance: InstanceId) -> impl Iterator<Item = PathId> + '_ {
        self.instance(instance).paths.iter().copied()
    }

    pub fn pulse_style(&self, id: PulseStyleId) -> &PulseStyleDeclaration {
        &self.pulse_styles[id.index()]
    }

    /// The pulse style and showcancelled declarations of the specify blocks
    /// of an instance, in the order they are written.
    pub fn pulse_styles_of(&self, instance: InstanceId) -> impl Iterator<Item = PulseStyleId> + '_ {
        self.instance(instance).pulse_styles.iter().copied()
    }

    /// The system timing checks of the design, in the order they were
    /// declared, an instance at a time.
    pub fn timing_checks(&self) -> &[TimingCheck] {
        &self.timing_checks
    }

    pub fn timing_check(&self, id: TimingCheckId) -> &TimingCheck {
        &self.timing_checks[id.index()]
    }

    /// The system timing checks the specify blocks of an instance hold, in
    /// the order they are written.
    pub fn timing_checks_of(
        &self,
        instance: InstanceId,
    ) -> impl Iterator<Item = TimingCheckId> + '_ {
        self.instance(instance).timing_checks.iter().copied()
    }

    /// The clocking blocks of the design, in the order they were declared,
    /// an instance at a time.
    pub fn clocking_blocks(&self) -> &[ClockingBlock] {
        &self.clocking_blocks
    }

    pub fn clocking_block(&self, id: ClockingId) -> &ClockingBlock {
        &self.clocking_blocks[id.index()]
    }

    /// The signal of a clocking block a clockvar names. Panics on a
    /// clockvar that is not of this design.
    pub fn clocking_signal(&self, var: ClockingVar) -> &ClockingSignal {
        &self.clocking_block(var.block).signals[var.signal as usize]
    }

    /// The clocking blocks an instance declares, in the order they are
    /// written.
    pub fn clocking_blocks_of(
        &self,
        instance: InstanceId,
    ) -> impl Iterator<Item = ClockingId> + '_ {
        self.instance(instance).clocking_blocks.iter().copied()
    }

    /// The default clocking block of an instance (IEEE 1800 §14.11): the
    /// one its `default clocking` names, which a cycle delay and a clocking
    /// statement written without a name wait for.
    pub fn default_clocking_of(&self, instance: InstanceId) -> Option<ClockingId> {
        self.instance(instance).default_clocking
    }

    /// The top-level instances, in the order the design lists their
    /// modules.
    pub fn roots(&self) -> &[InstanceId] {
        &self.roots
    }

    /// The instances an instance holds.
    pub fn children(&self, instance: InstanceId) -> &[InstanceId] {
        &self.instance(instance).children
    }

    /// The processes that run in an instance.
    pub fn processes_of(&self, instance: InstanceId) -> impl Iterator<Item = ProcessId> + '_ {
        self.instance(instance).processes.iter().copied()
    }

    /// The objects declared in an instance's own scope; a gate declares
    /// none.
    pub fn objects_of(&self, instance: InstanceId) -> &[ObjectId] {
        self.instance(instance)
            .scope
            .map_or(&[], |scope| self.scope(scope).objects.as_slice())
    }

    /// The object a scope declares under a name.
    pub fn lookup(&self, scope: ScopeId, name: &str) -> Option<ObjectId> {
        self.names
            .get(&(scope, Box::from(identifier_key(name))))
            .copied()
    }

    /// Where a location of the design sits in the original sources.
    pub fn place(&self, loc: Loc) -> Option<Place> {
        self.sources.place(loc)
    }

    /// The file, line and column a location starts at.
    pub fn position(&self, loc: Loc) -> Option<Position> {
        self.sources.position(loc)
    }

    /// The hierarchical name of an instance, including enclosing generate scopes.
    pub fn instance_path(&self, instance: InstanceId) -> String {
        let instance = self.instance(instance);
        let mut path = instance.parent_scope.map_or_else(String::new, |scope| {
            let mut path = self.scope_path(scope);
            path.push('.');
            path
        });
        Self::write_path_name(&mut path, &instance.name);
        path
    }

    /// The hierarchical name of an instance, generate, or procedural scope.
    /// A scope without a name, the scope of a loop's variables, is no
    /// segment of a path, unless two scopes of one name would then share a
    /// path: IEEE 1800 §9.3.5 gives a block without a name no name, so the
    /// named blocks of two such blocks are told apart by `unnamedblk<n>`,
    /// the block that holds the second, where the first keeps the plain
    /// path.
    pub fn scope_path(&self, scope: ScopeId) -> String {
        let found = self.scope(scope);
        if found.name.is_empty() {
            return match found.parent {
                Some(parent) => self.scope_path(parent),
                None => self.instance_path(found.instance),
            };
        }
        if let Some(parent) = found.parent {
            let mut path = self.scope_path(parent);
            if let Some(n) = self.block_segments.get(&scope) {
                path.push_str(&format!(".unnamedblk{n}"));
            }
            path.push('.');
            Self::write_path_name(&mut path, &found.name);
            path
        } else {
            self.instance_path(found.instance)
        }
    }

    /// The path of what a scope holds: the path of a scope with a name, and
    /// for one without, the path of the scope around it with the
    /// `unnamedblk<n>` segment both references make up for it, so two blocks
    /// without a name do not share one.
    fn container_path(&self, scope: ScopeId) -> String {
        let mut path = self.scope_path(scope);
        if self.scope(scope).name.is_empty() {
            path.push_str(&format!(".unnamedblk{}", self.block_segments[&scope]));
        }
        path
    }

    /// The hierarchical name of an object, through its enclosing scopes. A
    /// variable of a scope without a name, a block's or a loop's, is named
    /// through the `unnamedblk<n>` segment of that scope.
    pub fn object_path(&self, object: ObjectId) -> String {
        let object = self.object(object);
        let mut path = self.container_path(object.scope);
        path.push('.');
        Self::write_path_name(&mut path, &object.name);
        path
    }

    /// Finds an instance, scope or object by its hierarchical name.
    pub fn find(&self, path: &str) -> Option<Found> {
        let segments = path_segments(path)?;
        self.find_by_walk(&segments)
            .or_else(|| self.find_by_path(&segments))
    }

    /// Finds an instance, scope or object by a hierarchical name that starts
    /// in `scope` and goes down from it.
    pub fn find_in(&self, scope: ScopeId, path: &str) -> Option<Found> {
        self.walk(Found::Scope(scope), &path_segments(path)?)
            .or_else(|| {
                // A path through an `unnamedblk<n>` segment.
                let path = format!("{}.{path}", self.container_path(scope));
                self.find_by_path(&path_segments(&path)?)
            })
    }

    /// Finds a scope or an object by the path `scope_path` writes for it
    /// when a segment names a block without a name, which the walk of
    /// `find_by_walk` does not take.
    fn find_by_path(&self, wanted: &[PathSegment<'_>]) -> Option<Found> {
        let (last, parent) = wanted.split_last()?;
        for (index, scope) in self.scopes.iter().enumerate() {
            let id = ScopeId::from(index as u32);
            let named = !scope.name.is_empty();
            let holder = self.container_path(id);
            let segments = path_segments(&holder)?;
            if named && segments == wanted {
                return Some(Found::Scope(id));
            }
            if last.indices.is_empty() && segments == parent {
                if let Some(object) = self.lookup(id, last.identifier) {
                    return Some(Found::Object(object));
                }
            }
        }
        None
    }

    fn find_by_walk(&self, segments: &[PathSegment<'_>]) -> Option<Found> {
        let (first, rest) = segments.split_first()?;
        let root = self
            .roots
            .iter()
            .copied()
            .find(|root| first.matches_local_name(&self.instance(*root).name))?;
        self.walk(Found::Instance(root), rest)
    }

    /// Goes down from `found` by one segment at a time.
    fn walk(&self, mut found: Found, rest: &[PathSegment<'_>]) -> Option<Found> {
        for (index, segment) in rest.iter().enumerate() {
            let scope = match found {
                Found::Instance(instance) => self.instance(instance).scope?,
                Found::Scope(scope) => scope,
                Found::Object(_) => return None,
            };
            if let Some(child) = self
                .children(self.scope(scope).instance)
                .iter()
                .copied()
                .find(|child| {
                    let child = self.instance(*child);
                    child.parent_scope == Some(scope) && segment.matches_local_name(&child.name)
                })
            {
                found = Found::Instance(child);
            } else if let Some(child) = self.child_scope(scope, segment) {
                found = Found::Scope(child);
            } else if index + 1 == rest.len() && segment.indices.is_empty() {
                return self.lookup(scope, segment.identifier).map(Found::Object);
            } else {
                return None;
            }
        }
        Some(found)
    }

    /// The scope `segment` names in `scope`. A scope without a name is no
    /// segment of a path, so what it holds is named through the scope around
    /// it, as `scope_path` writes it. Of several of one name a named scope
    /// takes the one that owns the plain path; a scope without a name, which
    /// only [`Self::find_in`] starts from, takes its own.
    fn child_scope(&self, scope: ScopeId, segment: &PathSegment<'_>) -> Option<ScopeId> {
        let anonymous = self.scope(scope).name.is_empty();
        let named = || {
            (0..self.scopes.len() as u32)
                .map(ScopeId::from)
                .filter(|&id| segment.matches_local_name(&self.scope(id).name))
        };
        if anonymous {
            if let Some(id) = named().find(|&id| self.scope(id).parent == Some(scope)) {
                return Some(id);
            }
        }
        named().find(|&id| {
            let mut parent = self.scope(id).parent;
            while let Some(above) = parent {
                if above == scope {
                    return anonymous || !self.block_segments.contains_key(&id);
                }
                let above = self.scope(above);
                if !above.name.is_empty() {
                    break;
                }
                parent = above.parent;
            }
            false
        })
    }

    /// The nearest scope with a name, from `scope` outward.
    pub(crate) fn named_parent(&self, mut scope: Option<ScopeId>) -> Option<ScopeId> {
        while let Some(id) = scope {
            let found = self.scope(id);
            if !found.name.is_empty() {
                return Some(id);
            }
            scope = found.parent;
        }
        None
    }

    /// Whether the path of a named scope goes through the `unnamedblk<n>`
    /// segment of the block without a name around it, as another scope has
    /// the plain path ([`Self::scope_path`]).
    pub(crate) fn has_block_segment(&self, scope: ScopeId) -> bool {
        self.block_segments.contains_key(&scope)
    }

    fn write_path_name(path: &mut String, name: &str) {
        path.push_str(name);
        // An index on an escaped name already follows its delimiting space.
        if name.starts_with('\\') && !name.contains(char::is_whitespace) {
            path.push(' ');
        }
    }

    /// Where the constructs elaboration could not read were, in the
    /// order found.
    pub fn unread(&self) -> &[Loc] {
        &self.unread
    }

    /// Whether elaboration read every construct of the design. One it
    /// could not read is reported where it stands, and the design is not
    /// run.
    pub fn is_complete(&self) -> bool {
        self.unread.is_empty()
    }

    /// The expression as Verilog writes it, for a diagnostic.
    pub fn expr_text(&self, id: ExprId) -> String {
        let mut out = String::new();
        self.write_expr(&mut out, id, 1);
        out
    }

    /// The statement as Verilog writes it, without its line breaks, for a
    /// diagnostic.
    pub fn stmt_text(&self, id: StmtId) -> String {
        let mut out = String::new();
        self.write_stmt(&mut out, id);
        out
    }

    /// The module path as Verilog writes it, without its `;`: its
    /// condition, its description and its delays, `if (en) (posedge clk =>
    /// (q +: d)) = (1, 2)`. The delays are in parentheses, which the
    /// grammar lets a declaration leave out (IEEE 1800 §30.5).
    pub fn path_text(&self, id: PathId) -> String {
        let path = self.path(id);
        let mut out = String::new();
        match path.condition {
            PathCondition::Unconditional => {}
            PathCondition::If(condition) => {
                out.push_str("if (");
                self.write_expr(&mut out, condition, 1);
                out.push_str(") ");
            }
            PathCondition::Ifnone => out.push_str("ifnone "),
        }
        out.push('(');
        if let Some(edge) = path.edge {
            out.push_str(edge.keyword());
            out.push(' ');
        }
        self.write_list(&mut out, &path.sources, 1);
        out.push(' ');
        if let Some(polarity) = path.polarity {
            out.push_str(polarity.symbol());
        }
        out.push_str(path.connection.symbol());
        out.push(' ');
        match path.data_source {
            Some(source) => {
                out.push('(');
                self.write_list(&mut out, &path.destinations, 1);
                out.push(' ');
                if let Some(polarity) = source.polarity {
                    out.push_str(polarity.symbol());
                }
                out.push_str(": ");
                self.write_expr(&mut out, source.expr, 1);
                out.push(')');
            }
            None => self.write_list(&mut out, &path.destinations, 1),
        }
        out.push_str(") = (");
        self.write_list(&mut out, &path.delays, 0);
        out.push(')');
        out
    }

    /// The pulse limits of a module path as a `PATHPULSE$` specparam gives
    /// them, `(2, 9)`, or `(3)` for one limit that is both. `None` when no
    /// specparam gives the path any.
    pub fn pulse_limits_text(&self, id: PathId) -> Option<String> {
        let limits = self.path(id).pulse_limits?;
        let mut written = vec![limits.reject];
        if limits.error != limits.reject {
            written.push(limits.error);
        }
        let mut out = String::from("(");
        self.write_list(&mut out, &written, 0);
        out.push(')');
        Some(out)
    }

    /// The pulse style or showcancelled declaration as Verilog writes it,
    /// without its `;`: `pulsestyle_ondetect q, bus[3:0]`.
    pub fn pulse_style_text(&self, id: PulseStyleId) -> String {
        let declaration = self.pulse_style(id);
        let mut out = format!("{} ", declaration.style.keyword());
        self.write_list(&mut out, &declaration.outputs, 1);
        out
    }

    /// The system timing check as Verilog writes it, without its `;`:
    /// `$setup(d, posedge clk &&& en, 1, notifier)`. A null argument before
    /// one that is given is written as nothing between its commas, and the
    /// null arguments at the end are left out. A `min:typ:max` is written
    /// without parentheses as a limit or an offset, and in parentheses
    /// anywhere else: a threshold and an event-based flag take it in them
    /// alone (IEEE 1800 A.7.5.2).
    pub fn timing_check_text(&self, id: TimingCheckId) -> String {
        use TimingCheckArgument as Argument;
        let check = self.timing_check(id);
        let mut limits = check.limits.iter().copied();
        let mut arguments: Vec<String> = Vec::new();
        for argument in check.kind.arguments() {
            let value = match argument {
                Argument::Reference => {
                    arguments.push(self.timing_check_event_text(&check.reference));
                    continue;
                }
                Argument::Data => {
                    let event = check.data.as_ref();
                    arguments.push(
                        event.map_or_else(String::new, |event| self.timing_check_event_text(event)),
                    );
                    continue;
                }
                Argument::Notifier => {
                    let name = check.notifier.map(|notifier| {
                        let mut name = String::new();
                        Self::write_identifier(&mut name, &self.object(notifier).name);
                        name
                    });
                    arguments.push(name.unwrap_or_default());
                    continue;
                }
                Argument::Limit | Argument::SignedLimit | Argument::Offset => limits.next(),
                Argument::Threshold => check.threshold,
                Argument::TimestampCondition => check.timestamp_condition,
                Argument::TimecheckCondition => check.timecheck_condition,
                Argument::DelayedReference => check.delayed_reference,
                Argument::DelayedData => check.delayed_data,
                Argument::EventBasedFlag => check.event_based,
                Argument::RemainActiveFlag => check.remain_active,
            };
            let required = match argument {
                Argument::Limit | Argument::SignedLimit | Argument::Offset => 0,
                _ => 1,
            };
            let mut text = String::new();
            if let Some(value) = value {
                self.write_expr(&mut text, value, required);
            }
            arguments.push(text);
        }
        let given = arguments
            .iter()
            .rposition(|argument| !argument.is_empty())
            .map_or(0, |last| last + 1);
        format!("{}({})", check.kind.name(), arguments[..given].join(", "))
    }

    fn timing_check_event_text(&self, event: &TimingCheckEvent) -> String {
        let mut out = String::new();
        match &event.edge {
            None => {}
            Some(TimingCheckEdge::Edge(edge)) => {
                out.push_str(edge.keyword());
                out.push(' ');
            }
            Some(TimingCheckEdge::Transitions(transitions)) => {
                let listed: Vec<String> = transitions
                    .iter()
                    .map(|transition| format!("{}{}", transition.from, transition.to))
                    .collect();
                out.push_str(&format!("edge [{}] ", listed.join(", ")));
            }
        }
        self.write_expr(&mut out, event.signal, 1);
        if let Some(condition) = event.condition {
            out.push_str(" &&& ");
            self.write_expr(&mut out, condition, 1);
        }
        out
    }

    /// The user-defined primitive a definition declares, as Verilog writes
    /// it with a list of port names and their declarations: the rows
    /// elaboration could read alone.
    pub fn udp_text(&self, def: DefId) -> Option<String> {
        let udp = self.udp(def)?;
        let mut out = String::from("primitive ");
        Self::write_identifier(&mut out, &self.def(def).name);
        out.push_str(" (");
        Self::write_identifier(&mut out, &udp.output);
        for input in udp.inputs.iter() {
            out.push_str(", ");
            Self::write_identifier(&mut out, input);
        }
        out.push_str(");\n  output ");
        if udp.sequential {
            out.push_str("reg ");
        }
        Self::write_identifier(&mut out, &udp.output);
        out.push(';');
        if !udp.inputs.is_empty() {
            out.push_str("\n  input ");
            for (index, input) in udp.inputs.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                Self::write_identifier(&mut out, input);
            }
            out.push(';');
        }
        if let Some(initial) = &udp.initial {
            let bit = match initial.bits().map(|value| value.bit(0)) {
                Some(iapyx_value::Bit::Zero) => "0",
                Some(iapyx_value::Bit::One) => "1",
                _ => "x",
            };
            out.push_str("\n  initial ");
            Self::write_identifier(&mut out, &udp.output);
            out.push_str(&format!(" = 1'b{bit};"));
        }
        out.push_str("\n  table");
        for entry in udp.entries.iter() {
            out.push_str("\n    ");
            let inputs: Vec<String> = entry.inputs.iter().map(|symbol| symbol.text()).collect();
            out.push_str(&inputs.join(" "));
            if let Some(state) = entry.state {
                out.push_str(" : ");
                out.push_str(state.symbol());
            }
            out.push_str(" : ");
            out.push_str(entry.output.text());
            out.push_str(" ;");
        }
        out.push_str("\n  endtable\nendprimitive");
        Some(out)
    }

    /// The clocking block as Verilog writes it, without the items
    /// elaboration does not read: `clocking cb @(posedge clk); ...`
    /// around its default skews and its signals, each on a line.
    pub fn clocking_text(&self, id: ClockingId) -> String {
        let block = self.clocking_block(id);
        let mut out = String::new();
        if block.global {
            out.push_str("global ");
        }
        out.push_str("clocking ");
        if let Some(name) = &block.name {
            Self::write_identifier(&mut out, name);
            out.push(' ');
        }
        self.write_event(&mut out, &block.event);
        out.push(';');
        if block.default_input.is_some() || block.default_output.is_some() {
            out.push_str("\n  default");
            if let Some(skew) = &block.default_input {
                out.push_str(" input ");
                self.write_skew(&mut out, skew);
            }
            if let Some(skew) = &block.default_output {
                out.push_str(" output ");
                self.write_skew(&mut out, skew);
            }
            out.push(';');
        }
        for signal in block.signals.iter() {
            out.push_str("\n  ");
            self.write_clocking_signal(&mut out, signal);
            out.push(';');
        }
        out.push_str("\nendclocking");
        out
    }

    fn write_clocking_signal(&self, out: &mut String, signal: &ClockingSignal) {
        // `inout` takes no skew (IEEE 1800 A.1.4), so a signal of both
        // directions that has one is written `input ... output ...`, each
        // skew after its keyword.
        let skewed = signal.input_skew.is_some() || signal.output_skew.is_some();
        let keywords: &[(&str, Option<&ClockingSkew>)] =
            if signal.direction == ClockingDirection::Inout && skewed {
                &[
                    ("input", signal.input_skew.as_ref()),
                    ("output", signal.output_skew.as_ref()),
                ]
            } else {
                // One of the two skews at most is written here.
                &[(
                    signal.direction.keyword(),
                    signal.input_skew.as_ref().or(signal.output_skew.as_ref()),
                )]
            };
        for (index, (keyword, skew)) in keywords.iter().enumerate() {
            if index > 0 {
                out.push(' ');
            }
            out.push_str(keyword);
            if let Some(skew) = skew {
                out.push(' ');
                self.write_skew(out, skew);
            }
        }
        out.push(' ');
        Self::write_identifier(out, &signal.name);
        if let Some(default) = signal.default {
            out.push_str(" = ");
            out.push_str(&self.expr_text(default));
        }
    }

    fn write_skew(&self, out: &mut String, skew: &ClockingSkew) {
        if let Some(edge) = skew.edge {
            out.push_str(edge.keyword());
            if skew.delay.is_some() {
                out.push(' ');
            }
        }
        match &skew.delay {
            None => {}
            Some(SkewDelay::Step) => out.push_str("#1step"),
            // A number or a name stands alone after `#`; any other
            // delay is written in parentheses (IEEE 1800 A.1.4, A.2.2.3).
            Some(SkewDelay::Delay(value)) => {
                out.push('#');
                let text = self.expr_text(*value);
                match self.is_delay_value(*value) {
                    true => out.push_str(&text),
                    false => {
                        out.push('(');
                        out.push_str(&text);
                        out.push(')');
                    }
                }
            }
        }
    }

    /// Append a SystemVerilog expression that reproduces the real value.
    pub(crate) fn write_real(out: &mut String, value: f64) {
        if value.is_nan() {
            // Preserve the sign and payload of the NaN (IEEE 1800-2017 §20.4).
            out.push_str(&format!("$bitstoreal(64'h{:016x})", value.to_bits()));
        } else if value.is_infinite() {
            // No literal spells an infinity (IEEE 1364-2005 A.8.7),
            // and `inf` is a name: it prints as the literal Icarus
            // Verilog 13.0 and Verilator 5.054 overflow to one.
            if value.is_sign_negative() {
                out.push('-');
            }
            out.push_str("1e999");
        } else {
            // A real keeps its decimal point, or `1.0` reads as an integer.
            let text = value.to_string();
            out.push_str(&text);
            if text.chars().all(|c| c.is_ascii_digit() || c == '-') {
                out.push_str(".0");
            }
        }
    }

    /// Append a string literal whose escapes decode to exactly these bytes (§5.9).
    pub(crate) fn write_quoted(out: &mut String, bytes: &[u8]) {
        out.push('"');
        for &byte in bytes {
            match byte {
                b'"' => out.push_str("\\\""),
                b'\\' => out.push_str("\\\\"),
                b'\n' => out.push_str("\\n"),
                0x20..=0x7e => out.push(byte as char),
                _ => out.push_str(&format!("\\{byte:03o}")),
            }
        }
        out.push('"');
    }

    pub(crate) fn write_identifier(out: &mut String, name: &str) {
        out.push_str(name);
        // An escaped identifier ends at white space (IEEE 1364-2005 §2.7.1).
        if name.starts_with('\\') {
            out.push(' ');
        }
    }

    /// How tightly an expression binds, by the operator precedence of
    /// IEEE 1364-2005 §5.1 table; a higher number binds tighter.
    fn precedence(&self, id: ExprId) -> u8 {
        match &self.expr(id).kind {
            // Only a delay value admits an unparenthesized min:typ:max.
            ExprKind::MinTypMax { .. } => 0,
            ExprKind::Conditional { .. } => 1,
            ExprKind::Binary { op, .. } => match op {
                BinaryOp::LogicalOr | BinaryOp::Implies | BinaryOp::Equiv => 2,
                BinaryOp::LogicalAnd => 3,
                BinaryOp::BitOr => 4,
                BinaryOp::BitXor | BinaryOp::BitXnor => 5,
                BinaryOp::BitAnd => 6,
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::CaseEq
                | BinaryOp::CaseNe
                | BinaryOp::WildcardEq
                | BinaryOp::WildcardNe => 7,
                BinaryOp::Less | BinaryOp::LessEq | BinaryOp::Greater | BinaryOp::GreaterEq => 8,
                BinaryOp::ShiftLeft
                | BinaryOp::ShiftRight
                | BinaryOp::ArithShiftLeft
                | BinaryOp::ArithShiftRight => 9,
                BinaryOp::Add | BinaryOp::Sub => 10,
                BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => 11,
                BinaryOp::Pow => 12,
            },
            ExprKind::Unary { .. } => 13,
            ExprKind::Const(_)
            | ExprKind::Ref(_)
            | ExprKind::Scope(_)
            | ExprKind::Concat(_)
            | ExprKind::PatternTarget { .. }
            | ExprKind::Replicate { .. }
            | ExprKind::Select { .. }
            | ExprKind::Clockvar(_)
            | ExprKind::ClockingEvent(_)
            | ExprKind::Call { .. }
            | ExprKind::Cast { .. }
            | ExprKind::Omitted
            | ExprKind::Unsupported => 14,
        }
    }

    fn write_expr(&self, out: &mut String, id: ExprId, required: u8) {
        let parens = self.precedence(id) < required;
        if parens {
            out.push('(');
        }
        let expr = self.expr(id);
        let named = self.reference_names.contains_key(&id);
        match &expr.kind {
            ExprKind::Ref(_)
            | ExprKind::Scope(_)
            | ExprKind::Clockvar(_)
            | ExprKind::ClockingEvent(_)
            | ExprKind::Unsupported
                if named =>
            {
                out.push_str(&self.reference_names[&id]);
            }
            // A call through a hierarchy writes the path it was written
            // with, not the name of the subroutine it leads to.
            ExprKind::Call { args, .. } if named => {
                out.push_str(&self.reference_names[&id]);
                out.push('(');
                self.write_list(out, args, 1);
                out.push(')');
            }
            // Nothing is written between the commas.
            ExprKind::Omitted => {}
            ExprKind::Unsupported => out.push_str("<unsupported>"),
            ExprKind::Scope(_) => out.push_str("<scope>"),
            ExprKind::Clockvar(_) => out.push_str("<clockvar>"),
            ExprKind::ClockingEvent(_) => out.push_str("<clocking block>"),
            ExprKind::Const(value) => self.write_const(out, value),
            ExprKind::Ref(object) => Self::write_identifier(out, &self.object(*object).name),
            ExprKind::Unary { op, operand } => {
                out.push_str(op.symbol());
                let mut text = String::new();
                // A unary operator applies to a primary (IEEE 1364-2005
                // A.8.3; IEEE 1800-2017 A.8.3), so a unary operand is
                // written in parentheses.
                self.write_expr(&mut text, *operand, 14);
                // `-` then `-2` must not read as the one token `--`.
                if text.starts_with(|c| "+-&|^~!<>=*/%".contains(c)) {
                    out.push(' ');
                }
                out.push_str(&text);
            }
            ExprKind::Binary { .. } => {
                let level = self.precedence(id);
                let mut left = id;
                let mut rest = Vec::new();
                // A left operand at the same precedence needs no parentheses.
                while let ExprKind::Binary { op, lhs, rhs } = self.expr(left).kind {
                    rest.push((op, rhs));
                    left = lhs;
                    if self.precedence(left) != level {
                        break;
                    }
                }
                self.write_expr(out, left, level);
                for (op, rhs) in rest.into_iter().rev() {
                    out.push(' ');
                    out.push_str(op.symbol());
                    out.push(' ');
                    self.write_expr(out, rhs, level + 1);
                }
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
            } => {
                self.write_expr(out, *cond, 2);
                out.push_str(" ? ");
                self.write_expr(out, *then, 1);
                out.push_str(" : ");
                self.write_expr(out, *otherwise, 1);
            }
            ExprKind::Concat(parts) => {
                out.push('{');
                self.write_list(out, parts, 1);
                out.push('}');
            }
            // The targets in order say all the write does: two arrays that are
            // assignment compatible have equivalent elements (§7.6).
            ExprKind::PatternTarget { elements, .. } => {
                let targets: Vec<ExprId> = elements.iter().map(|one| one.target).collect();
                out.push_str("'{");
                self.write_list(out, &targets, 1);
                out.push('}');
            }
            ExprKind::Replicate { count, parts } => {
                out.push('{');
                self.write_expr(out, *count, 14);
                out.push('{');
                self.write_list(out, parts, 1);
                out.push_str("}}");
            }
            ExprKind::Select { .. } => {
                // A select binds as tightly as the select it is the base
                // of, so a chain is written from its base outwards without
                // a frame per select.
                let mut selects = Vec::new();
                let mut base = id;
                while let ExprKind::Select {
                    base: inner,
                    select,
                } = &self.expr(base).kind
                {
                    selects.push(select);
                    base = *inner;
                }
                self.write_expr(out, base, 14);
                for select in selects.into_iter().rev() {
                    self.write_select(out, select);
                }
            }
            ExprKind::Call { callee, args } => {
                match callee {
                    Callee::System(name) => {
                        out.push('$');
                        out.push_str(name);
                    }
                    Callee::Cast(_) => out.push_str("$cast"),
                    Callee::Function(id) => {
                        Self::write_identifier(out, &self.subroutine(*id).name);
                    }
                }
                // System calls may omit an empty list (IEEE 1364-2005 A.8.2,
                // IEEE 1800 A.8.2). A user call here is printed with one.
                if !args.is_empty() || matches!(callee, Callee::Function(_)) {
                    out.push('(');
                    self.write_list(out, args, 1);
                    out.push(')');
                }
            }
            ExprKind::Cast { target, operand } => {
                match target {
                    CastTarget::Type(ty) => out.push_str(&self.r#type(*ty).name()),
                    CastTarget::Size(width) => out.push_str(&width.to_string()),
                    CastTarget::Signing { signed: true } => out.push_str("signed"),
                    CastTarget::Signing { signed: false } => out.push_str("unsigned"),
                    CastTarget::Const => out.push_str("const"),
                }
                out.push_str("'(");
                self.write_expr(out, *operand, 1);
                out.push(')');
            }
            ExprKind::MinTypMax { min, typ, max } => {
                self.write_expr(out, *min, 1);
                out.push(':');
                self.write_expr(out, *typ, 1);
                out.push(':');
                self.write_expr(out, *max, 1);
            }
        }
        if parens {
            out.push(')');
        }
    }

    /// The `[ ... ]` after the expression it selects.
    fn write_select(&self, out: &mut String, select: &Select) {
        match select {
            Select::Bit(index) => {
                out.push('[');
                self.write_expr(out, *index, 1);
                out.push(']');
            }
            Select::Part { left, right } => {
                out.push('[');
                self.write_expr(out, *left, 1);
                out.push(':');
                self.write_expr(out, *right, 1);
                out.push(']');
            }
            Select::Up { base, width } | Select::Down { base, width } => {
                out.push('[');
                self.write_expr(out, *base, 1);
                out.push_str(if matches!(select, Select::Up { .. }) {
                    " +: "
                } else {
                    " -: "
                });
                self.write_expr(out, *width, 1);
                out.push(']');
            }
        }
    }

    fn write_list(&self, out: &mut String, ids: &[ExprId], required: u8) {
        for (index, id) in ids.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            self.write_expr(out, *id, required);
        }
    }

    /// Whether an integer literal is written as a plain decimal, `5`: it has
    /// the width and the sign of an unsized literal and holds no more than an
    /// `int`.
    fn is_plain_decimal(value: &Vec4, signed: bool) -> bool {
        value.width() == 32 && signed && value.to_u64().is_some_and(|bits| bits <= i32::MAX as u64)
    }

    fn write_const(&self, out: &mut String, value: &Const) {
        match value {
            Const::Int { value, signed } => {
                // A two-state value that fits in 64 bits prints as a
                // decimal: plain for the width of an unsized literal.
                let width = value.width();
                match value.to_u64() {
                    Some(bits) => {
                        // A sized decimal carries the unsigned magnitude of its
                        // bit pattern; signedness is encoded by 's in the base.
                        if !Self::is_plain_decimal(value, *signed) {
                            out.push_str(&width.to_string());
                            out.push('\'');
                            if *signed {
                                out.push('s');
                            }
                            out.push('d');
                        }
                        out.push_str(&bits.to_string());
                    }
                    None => {
                        out.push_str(&width.to_string());
                        out.push('\'');
                        if *signed {
                            out.push('s');
                        }
                        out.push('b');
                        out.push_str(&value.to_string());
                    }
                }
            }
            Const::Fill(bit) => {
                out.push('\'');
                out.push(bit.as_char());
            }
            Const::Real(value) => Self::write_real(out, *value),
            Const::Str(bytes) => Self::write_quoted(out, bytes),
            Const::Time { value, unit } => {
                if value.is_infinite() {
                    // Icarus Verilog 13.0 and Verilator 5.054 refuse an
                    // exponent before a unit, so the literal that overflows,
                    // `10^309`, is written in its digits.
                    if value.is_sign_negative() {
                        out.push('-');
                    }
                    out.push('1');
                    out.extend(std::iter::repeat_n('0', 309));
                } else {
                    out.push_str(&value.to_string());
                }
                out.push_str(unit.name());
            }
            Const::Type(ty) => out.push_str(&self.r#type(*ty).name()),
            Const::Array(elements) => {
                out.push_str("'{");
                for (index, element) in elements.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    self.write_const(out, element);
                }
                out.push('}');
            }
        }
    }

    fn write_stmt(&self, out: &mut String, id: StmtId) {
        let stmt = self.stmt(id);
        match &stmt.kind {
            StmtKind::Null => out.push(';'),
            StmtKind::Unsupported => out.push_str("<unsupported>;"),
            StmtKind::Block { name, stmts } => {
                out.push_str("begin");
                if let Some(name) = name {
                    out.push_str(" : ");
                    out.push_str(name);
                }
                for stmt in stmts.iter() {
                    out.push(' ');
                    self.write_stmt(out, *stmt);
                }
                out.push_str(" end");
            }
            StmtKind::Parallel {
                name,
                join,
                entry,
                stmts,
            } => {
                out.push_str("fork");
                if let Some(name) = name {
                    out.push_str(" : ");
                    out.push_str(name);
                }
                if !entry.is_empty() {
                    out.push_str(" (entry:");
                    for stmt in entry.iter() {
                        out.push(' ');
                        self.write_stmt(out, *stmt);
                    }
                    out.push(')');
                }
                for stmt in stmts.iter() {
                    out.push(' ');
                    self.write_stmt(out, *stmt);
                }
                out.push(' ');
                out.push_str(match join {
                    Join::All => "join",
                    Join::Any => "join_any",
                    Join::None => "join_none",
                });
            }
            StmtKind::If {
                qualifier,
                cond,
                then,
                otherwise,
            } => {
                if let Some(qualifier) = qualifier {
                    out.push_str(qualifier.keyword());
                    out.push(' ');
                }
                out.push_str("if (");
                out.push_str(&self.expr_text(*cond));
                out.push_str(") ");
                self.write_stmt(out, *then);
                if let Some(otherwise) = otherwise {
                    out.push_str(" else ");
                    self.write_stmt(out, *otherwise);
                }
            }
            StmtKind::Case {
                kind,
                qualifier,
                selector,
                arms,
                default,
            } => {
                if let Some(qualifier) = qualifier {
                    out.push_str(qualifier.keyword());
                    out.push(' ');
                }
                out.push_str(match kind {
                    CaseKind::Case => "case (",
                    CaseKind::CaseZ => "casez (",
                    CaseKind::CaseX => "casex (",
                });
                out.push_str(&self.expr_text(*selector));
                out.push(')');
                for arm in arms.iter() {
                    out.push(' ');
                    self.write_list(out, &arm.patterns, 1);
                    out.push_str(": ");
                    match arm.body {
                        Some(body) => self.write_stmt(out, body),
                        None => out.push(';'),
                    }
                }
                if let Some(body) = default {
                    out.push_str(" default: ");
                    self.write_stmt(out, *body);
                }
                out.push_str(" endcase");
            }
            StmtKind::For {
                init,
                cond,
                step,
                body,
            } => {
                out.push_str("for (");
                if let Some(init) = init {
                    let text = self.stmt_text(*init);
                    out.push_str(text.trim_end_matches(';'));
                }
                out.push_str("; ");
                if let Some(cond) = cond {
                    out.push_str(&self.expr_text(*cond));
                }
                out.push_str("; ");
                if let Some(step) = step {
                    let text = self.stmt_text(*step);
                    out.push_str(text.trim_end_matches(';'));
                }
                out.push_str(") ");
                self.write_stmt(out, *body);
            }
            StmtKind::While { cond, body } => {
                out.push_str("while (");
                out.push_str(&self.expr_text(*cond));
                out.push_str(") ");
                self.write_stmt(out, *body);
            }
            StmtKind::DoWhile { cond, body } => {
                out.push_str("do ");
                self.write_stmt(out, *body);
                out.push_str(" while (");
                out.push_str(&self.expr_text(*cond));
                out.push_str(");");
            }
            StmtKind::Repeat { count, body } => {
                out.push_str("repeat (");
                out.push_str(&self.expr_text(*count));
                out.push_str(") ");
                self.write_stmt(out, *body);
            }
            StmtKind::Foreach { array, vars, body } => {
                out.push_str("foreach (");
                out.push_str(&self.expr_text(*array));
                out.push('[');
                for (index, var) in vars.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    if let Some(var) = var {
                        Self::write_identifier(out, &self.object(var.var).name);
                    }
                }
                out.push_str("]) ");
                self.write_stmt(out, *body);
            }
            StmtKind::Forever { body } => {
                out.push_str("forever ");
                self.write_stmt(out, *body);
            }
            StmtKind::Delay { delay, body } => {
                self.write_delay(out, delay);
                self.write_body(out, *body);
            }
            StmtKind::Event { control, body } => {
                self.write_event(out, control);
                self.write_body(out, *body);
            }
            StmtKind::Wait { cond, body } => {
                out.push_str("wait (");
                out.push_str(&self.expr_text(*cond));
                out.push(')');
                self.write_body(out, *body);
            }
            StmtKind::Disable { name, .. } => {
                out.push_str("disable ");
                Self::write_identifier(out, name);
                out.push(';');
            }
            StmtKind::DisableFork => out.push_str("disable fork;"),
            StmtKind::WaitFork => out.push_str("wait fork;"),
            StmtKind::Break => out.push_str("break;"),
            StmtKind::Continue => out.push_str("continue;"),
            StmtKind::Trigger {
                event,
                nonblocking,
                control,
            } => {
                out.push_str(if *nonblocking { "->> " } else { "-> " });
                if let Some(control) = control {
                    match control {
                        TimingControl::Delay(delay) => self.write_delay(out, delay),
                        TimingControl::Event(event) => self.write_event(out, event),
                        TimingControl::Cycle(count) => self.write_cycle_delay(out, *count),
                    }
                    out.push(' ');
                }
                out.push_str(&self.expr_text(*event));
                out.push(';');
            }
            StmtKind::ProceduralAssign { kind, lhs, rhs } => {
                out.push_str(kind.keyword());
                out.push(' ');
                out.push_str(&self.expr_text(*lhs));
                if let Some(rhs) = rhs {
                    out.push_str(" = ");
                    out.push_str(&self.expr_text(*rhs));
                }
                out.push(';');
            }
            StmtKind::Assign {
                blocking,
                lhs,
                rhs,
                control,
            } => {
                out.push_str(&self.expr_text(*lhs));
                out.push_str(if *blocking { " = " } else { " <= " });
                if let Some(control) = control {
                    match control {
                        TimingControl::Delay(delay) => self.write_delay(out, delay),
                        TimingControl::Event(event) => self.write_event(out, event),
                        TimingControl::Cycle(count) => self.write_cycle_delay(out, *count),
                    }
                    out.push(' ');
                }
                out.push_str(&self.expr_text(*rhs));
                out.push(';');
            }
            StmtKind::Call { call } => {
                let dynamic_cast_function = matches!(
                    self.expr(*call).kind,
                    ExprKind::Call {
                        callee: Callee::Cast(CastForm::Function),
                        ..
                    }
                );
                if dynamic_cast_function {
                    out.push_str("void'(");
                }
                self.write_expr(out, *call, 1);
                if dynamic_cast_function {
                    out.push(')');
                }
                out.push(';');
            }
            StmtKind::Return(value) => {
                out.push_str("return");
                if let Some(value) = value {
                    out.push(' ');
                    self.write_expr(out, *value, 1);
                }
                out.push(';');
            }
            StmtKind::ImmediateAssertion {
                kind,
                deferred,
                cond,
                pass,
                fail,
            } => {
                out.push_str(kind.keyword());
                if let Some(deferred) = deferred {
                    out.push(' ');
                    out.push_str(deferred.keyword());
                }
                out.push_str(" (");
                out.push_str(&self.expr_text(*cond));
                out.push(')');
                self.write_actions(out, *pass, *fail);
            }
            StmtKind::RandCase { arms } => {
                out.push_str("randcase");
                for arm in arms.iter() {
                    out.push(' ');
                    out.push_str(&self.expr_text(arm.weight));
                    out.push_str(": ");
                    match arm.body {
                        Some(body) => self.write_stmt(out, body),
                        None => out.push(';'),
                    }
                }
                out.push_str(" endcase");
            }
            StmtKind::WaitOrder { events, pass, fail } => {
                out.push_str("wait_order (");
                for (index, event) in events.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&self.expr_text(*event));
                }
                out.push(')');
                self.write_actions(out, *pass, *fail);
            }
            StmtKind::CycleDelay { count, body } => {
                self.write_cycle_delay(out, *count);
                self.write_body(out, *body);
            }
        }
    }

    /// A cycle delay (IEEE 1800 A.6.2). Print plain integer literals and
    /// simple names bare, and wrap other counts as expressions.
    fn write_cycle_delay(&self, out: &mut String, count: ExprId) {
        let bare = match &self.expr(count).kind {
            ExprKind::Ref(_) => !self.reference_names.contains_key(&count),
            ExprKind::Const(Const::Int { value, signed }) => Self::is_plain_decimal(value, *signed),
            _ => false,
        };
        out.push_str("## ");
        if !bare {
            out.push('(');
        }
        self.write_expr(out, count, 1);
        if !bare {
            out.push(')');
        }
    }

    fn write_body(&self, out: &mut String, body: Option<StmtId>) {
        match body {
            Some(body) => {
                out.push(' ');
                self.write_stmt(out, body);
            }
            None => out.push(';'),
        }
    }

    fn write_actions(&self, out: &mut String, pass: Option<StmtId>, fail: Option<StmtId>) {
        match fail {
            None => self.write_body(out, pass),
            Some(fail) => {
                if let Some(pass) = pass {
                    out.push(' ');
                    self.write_stmt(out, pass);
                }
                out.push_str(" else ");
                self.write_stmt(out, fail);
            }
        }
    }

    /// Whether a delay of one value is written as `expr_text` gives it, with
    /// no parentheses around it: `delay_value` is a name, a number or a
    /// `min:typ:max`, which takes its own from `expr_text` (IEEE 1364-2005
    /// A.2.2.3; IEEE 1800 A.2.2.3 adds the time literal). Any other
    /// expression delays only in parentheses, and so does a hierarchical
    /// name: the name of a `delay_value` is one identifier, not a path.
    fn is_delay_value(&self, id: ExprId) -> bool {
        match &self.expr(id).kind {
            ExprKind::Ref(_) | ExprKind::Scope(_) => !self.reference_names.contains_key(&id),
            ExprKind::MinTypMax { .. } => true,
            ExprKind::Const(constant) => match constant {
                Const::Int { value, signed } => Self::is_plain_decimal(value, *signed),
                // A NaN is written as a system function call.
                Const::Real(number) => number.is_sign_positive() && !number.is_nan(),
                Const::Time { value, .. } => value.is_sign_positive(),
                Const::Fill(_) | Const::Str(_) | Const::Type(_) | Const::Array(_) => false,
            },
            ExprKind::Cast { .. }
            | ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Conditional { .. }
            | ExprKind::Concat(_)
            | ExprKind::PatternTarget { .. }
            | ExprKind::Replicate { .. }
            | ExprKind::Select { .. }
            | ExprKind::Call { .. }
            | ExprKind::Clockvar(_)
            | ExprKind::ClockingEvent(_)
            | ExprKind::Omitted
            | ExprKind::Unsupported => false,
        }
    }

    fn write_delay(&self, out: &mut String, delay: &Delay) {
        out.push('#');
        if delay.values.len() == 1 && self.is_delay_value(delay.values[0]) {
            out.push_str(&self.expr_text(delay.values[0]));
        } else {
            out.push('(');
            self.write_list(out, &delay.values, 0);
            out.push(')');
        }
    }

    fn write_event(&self, out: &mut String, control: &EventControl) {
        if let Some(count) = control.repeat {
            out.push_str("repeat (");
            self.write_expr(out, count, 1);
            out.push_str(") ");
        }
        out.push('@');
        if control.implicit {
            out.push('*');
            return;
        }
        out.push('(');
        for (index, item) in control.items.iter().enumerate() {
            if index > 0 {
                out.push_str(" or ");
            }
            if let Some(edge) = item.edge {
                out.push_str(edge.keyword());
                out.push(' ');
            }
            out.push_str(&self.expr_text(item.expr));
            if let Some(cond) = item.cond {
                out.push_str(" iff ");
                out.push_str(&self.expr_text(cond));
            }
        }
        out.push(')');
    }
}

impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Found::Instance(_) => f.write_str("an instance"),
            Found::Object(_) => f.write_str("an object"),
            Found::Scope(_) => f.write_str("a scope"),
        }
    }
}

/// One component of a lookup path. An index is distinct from brackets in an
/// escaped identifier, and a dot in an escaped identifier is part of that
/// component.
pub(crate) struct PathSegment<'a> {
    pub(crate) identifier: &'a str,
    pub(crate) indices: Vec<i128>,
}

impl PartialEq for PathSegment<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.indices == other.indices
            && identifier_key(self.identifier) == identifier_key(other.identifier)
    }
}

impl<'a> PathSegment<'a> {
    fn matches_local_name(&self, name: &str) -> bool {
        PathSegment::parse(name)
            .is_some_and(|(candidate, rest)| rest.is_empty() && *self == candidate)
    }

    /// Reads one identifier and its indices, if any, leaving the next dot.
    fn parse(path: &'a str) -> Option<(Self, &'a str)> {
        let boundary = if path.starts_with('\\') {
            path.find(char::is_whitespace)
        } else {
            path.find(['.', '['])
        };
        let (identifier, rest) = path.split_at(boundary.unwrap_or(path.len()));
        if identifier.is_empty() {
            return None;
        }
        let mut rest = rest.trim_start();
        let mut indices = Vec::new();
        while let Some(select) = rest.strip_prefix('[') {
            let (index, after) = select.split_once(']')?;
            indices.push(index.trim().parse().ok()?);
            rest = after.trim_start();
        }
        Some((
            Self {
                identifier,
                indices,
            },
            rest,
        ))
    }
}

/// The names of a hierarchical path, split at the dots that are not inside
/// an escaped identifier (IEEE 1364-2005 §2.7.1).
pub(crate) fn path_segments(mut path: &str) -> Option<Vec<PathSegment<'_>>> {
    let mut segments = Vec::new();
    loop {
        let (segment, rest) = PathSegment::parse(path)?;
        segments.push(segment);
        if rest.is_empty() {
            return Some(segments);
        }
        path = rest.strip_prefix('.')?;
    }
}
