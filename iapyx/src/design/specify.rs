//! The module paths, the pulse styles and the system timing checks of an
//! elaborated design: what the specify blocks of a module declare between
//! and at its ports, by index into the design.

use iapyx_value::Bit;

use super::source::Loc;
use super::stmt::Edge;
use super::{Design, ExprId, InstanceId, ObjectId, ScopeId};

/// The polarity operator of a module path, before its `=>` or `*>`, or of
/// the data source of an edge-sensitive path, before its `:` (IEEE 1800
/// §30.4.3, §30.4.7). It says whether a transition at the source reaches
/// the destination inverted, for a timing analysis tool, and has no
/// effect on what a run computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polarity {
    /// `+`: a rise at the source is a rise at the destination, or nothing.
    Positive,
    /// `-`: a rise at the source is a fall at the destination, or nothing.
    Negative,
}

impl Polarity {
    /// The operator as it is written.
    pub fn symbol(self) -> &'static str {
        match self {
            Polarity::Positive => "+",
            Polarity::Negative => "-",
        }
    }
}

/// When a module path gives its delay (IEEE 1800 §30.4.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathCondition {
    /// The path has no condition.
    Unconditional,
    /// `if (expression)`: while the expression is true. An `x` or a `z`
    /// counts as true, and the least significant bit of a wider value is
    /// the result (IEEE 1800 §30.4.4.1).
    If(ExprId),
    /// `ifnone`: when the condition of no other state-dependent path
    /// between the same source and destination is true (IEEE 1800
    /// §30.4.4.4).
    Ifnone,
}

/// How a module path connects its sources to its destinations (IEEE 1800
/// §30.4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathConnection {
    /// `=>`: each bit of the one source to the corresponding bit of the
    /// one destination, which is as wide.
    Parallel,
    /// `*>`: every bit of every source to every bit of every destination.
    Full,
}

impl PathConnection {
    /// The operator as it is written.
    pub fn symbol(self) -> &'static str {
        match self {
            PathConnection::Parallel => "=>",
            PathConnection::Full => "*>",
        }
    }
}

/// The data source of an edge-sensitive path, `d` in `(posedge clk => (q
/// +: d))` (IEEE 1800 §30.4.3): an expression that describes the flow of
/// data to the destination, lowered in the scope of the instance. It does
/// not affect how a value propagates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataSource {
    pub polarity: Option<Polarity>,
    pub expr: ExprId,
}

/// The pulse limits a `PATHPULSE$` specparam gives a module path (IEEE 1800
/// §30.7, §30.7.1): a pulse at the destination that is narrower than the
/// reject limit is rejected, one that is not and is narrower than the error
/// limit becomes an `x`, and any other passes. Each is a constant expression
/// of the instance as it is written, possibly a `min:typ:max`, in the time
/// unit of its module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PulseLimits {
    pub reject: ExprId,
    /// The same expression as [`Self::reject`] when the specparam gives one
    /// limit, which is then both.
    pub error: ExprId,
}

/// What a pulse style or a showcancelled declaration has the outputs it
/// names do (IEEE 1800 §30.7.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PulseStyle {
    /// `pulsestyle_onevent`: a pulse filtered to `x` is an `x` from the time
    /// its leading edge is scheduled for. The default.
    OnEvent,
    /// `pulsestyle_ondetect`: the `x` starts when the pulse is detected.
    OnDetect,
    /// `showcancelled`: a pulse whose trailing edge is scheduled before its
    /// leading one is an `x`.
    ShowCancelled,
    /// `noshowcancelled`: such a pulse leaves nothing. The default.
    NoShowCancelled,
}

impl PulseStyle {
    pub const ALL: [PulseStyle; 4] = [
        PulseStyle::OnEvent,
        PulseStyle::OnDetect,
        PulseStyle::ShowCancelled,
        PulseStyle::NoShowCancelled,
    ];

    /// The keyword of the declaration.
    pub fn keyword(self) -> &'static str {
        match self {
            PulseStyle::OnEvent => "pulsestyle_onevent",
            PulseStyle::OnDetect => "pulsestyle_ondetect",
            PulseStyle::ShowCancelled => "showcancelled",
            PulseStyle::NoShowCancelled => "noshowcancelled",
        }
    }

    /// The subclause of IEEE 1800 that defines the declaration.
    pub fn clause(self) -> &'static str {
        match self {
            PulseStyle::OnEvent | PulseStyle::OnDetect => "§30.7.4.1",
            PulseStyle::ShowCancelled | PulseStyle::NoShowCancelled => "§30.7.4.2",
        }
    }

    /// The style a keyword declares.
    pub fn from_keyword(keyword: &str) -> Option<PulseStyle> {
        Self::ALL
            .into_iter()
            .find(|style| style.keyword() == keyword)
    }
}

/// A pulse style or a showcancelled declaration of a specify block (IEEE
/// 1800 §30.7.4.1, §30.7.4.2). It comes before every module path to an
/// output it names. The standard does not say what two declarations of one
/// output that contradict each other mean; the instance holds both, in the
/// order they are written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PulseStyleDeclaration {
    pub instance: InstanceId,
    /// The scope its names are resolved in: the instance's own.
    pub scope: ScopeId,
    pub style: PulseStyle,
    /// The outputs, in the order they are written: each a reference to the
    /// net or the variable of an output or inout port, or a bit or part
    /// select of it whose index or bounds are constants of the instance.
    pub outputs: Box<[ExprId]>,
    /// From the keyword to the `;`.
    pub loc: Loc,
}

/// A module path of a specify block (IEEE 1364-2005 clause 14; IEEE 1800
/// clause 30): the ports of the instance it connects and the delays it
/// gives a transition at a destination. A simple path has no data source;
/// an edge-sensitive path has one, and may name the edge of its source
/// that makes it active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModulePath {
    pub instance: InstanceId,
    /// The scope its names are resolved in: the instance's own.
    pub scope: ScopeId,
    pub condition: PathCondition,
    /// The edge of the source an edge-sensitive path is active on,
    /// detected on the least significant bit of a vector; `None` is any
    /// transition (IEEE 1800 §30.4.3).
    pub edge: Option<Edge>,
    /// The sources, in the order they are written: each a reference to
    /// the net of an input or inout port, or a bit or part select of it
    /// whose index or bounds are constants of the instance.
    pub sources: Box<[ExprId]>,
    pub polarity: Option<Polarity>,
    pub connection: PathConnection,
    /// The destinations, in the order they are written: each a reference
    /// to the net or the variable of an output or inout port, or a bit or
    /// part select of it.
    pub destinations: Box<[ExprId]>,
    pub data_source: Option<DataSource>,
    /// The delay values as they are written, constant expressions of the
    /// instance, each possibly a `min:typ:max`: one, two, three, six or
    /// twelve of them, which Table 30-2 of IEEE 1800 §30.5.1 gives their
    /// transitions. A negative value is treated as zero when the path is
    /// used.
    pub delays: Box<[ExprId]>,
    /// The pulse limits of the `PATHPULSE$` specparam that names the path,
    /// or of the one that names every path of the module; `None` when there
    /// is neither, and each limit is then the delay (IEEE 1800 §30.7).
    pub pulse_limits: Option<PulseLimits>,
    /// From the `if` or the `ifnone`, or from the parenthesis that opens
    /// the path description, to the `;`.
    pub loc: Loc,
}

impl ModulePath {
    /// Whether the path is edge-sensitive: it has a data source.
    pub fn is_edge_sensitive(&self) -> bool {
        self.data_source.is_some()
    }
}

/// Which system timing check a [`TimingCheck`] is (IEEE 1800 §31.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimingCheckKind {
    Setup,
    Hold,
    SetupHold,
    Recovery,
    Removal,
    RecRem,
    Skew,
    TimeSkew,
    FullSkew,
    Period,
    Width,
    NoChange,
}

/// What an argument of a system timing check is, by its position (IEEE 1800
/// A.7.5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimingCheckArgument {
    Reference,
    Data,
    /// A limit, which is not negative.
    Limit,
    /// A limit of `$setuphold` or `$recrem`, which may be negative (IEEE
    /// 1800 §31.9).
    SignedLimit,
    /// The start or the end edge offset of `$nochange`.
    Offset,
    Threshold,
    Notifier,
    TimestampCondition,
    TimecheckCondition,
    DelayedReference,
    DelayedData,
    EventBasedFlag,
    RemainActiveFlag,
}

impl TimingCheckArgument {
    /// What the argument is called in a diagnostic.
    pub fn name(self) -> &'static str {
        match self {
            TimingCheckArgument::Reference => "reference event",
            TimingCheckArgument::Data => "data event",
            TimingCheckArgument::Limit | TimingCheckArgument::SignedLimit => "limit",
            TimingCheckArgument::Offset => "edge offset",
            TimingCheckArgument::Threshold => "threshold",
            TimingCheckArgument::Notifier => "notifier",
            TimingCheckArgument::TimestampCondition => "timestamp condition",
            TimingCheckArgument::TimecheckCondition => "timecheck condition",
            TimingCheckArgument::DelayedReference => "delayed reference",
            TimingCheckArgument::DelayedData => "delayed data",
            TimingCheckArgument::EventBasedFlag => "event-based flag",
            TimingCheckArgument::RemainActiveFlag => "remain-active flag",
        }
    }

    /// Whether every call of the check gives the argument.
    pub fn is_required(self) -> bool {
        matches!(
            self,
            TimingCheckArgument::Reference
                | TimingCheckArgument::Data
                | TimingCheckArgument::Limit
                | TimingCheckArgument::SignedLimit
                | TimingCheckArgument::Offset
        )
    }
}

impl TimingCheckKind {
    pub const ALL: [TimingCheckKind; 12] = [
        TimingCheckKind::Setup,
        TimingCheckKind::Hold,
        TimingCheckKind::SetupHold,
        TimingCheckKind::Recovery,
        TimingCheckKind::Removal,
        TimingCheckKind::RecRem,
        TimingCheckKind::Skew,
        TimingCheckKind::TimeSkew,
        TimingCheckKind::FullSkew,
        TimingCheckKind::Period,
        TimingCheckKind::Width,
        TimingCheckKind::NoChange,
    ];

    /// The name as it is written, `$setup`.
    pub fn name(self) -> &'static str {
        match self {
            TimingCheckKind::Setup => "$setup",
            TimingCheckKind::Hold => "$hold",
            TimingCheckKind::SetupHold => "$setuphold",
            TimingCheckKind::Recovery => "$recovery",
            TimingCheckKind::Removal => "$removal",
            TimingCheckKind::RecRem => "$recrem",
            TimingCheckKind::Skew => "$skew",
            TimingCheckKind::TimeSkew => "$timeskew",
            TimingCheckKind::FullSkew => "$fullskew",
            TimingCheckKind::Period => "$period",
            TimingCheckKind::Width => "$width",
            TimingCheckKind::NoChange => "$nochange",
        }
    }

    /// The subclause of IEEE 1800 that defines the check.
    pub fn clause(self) -> &'static str {
        match self {
            TimingCheckKind::Setup => "§31.3.1",
            TimingCheckKind::Hold => "§31.3.2",
            TimingCheckKind::SetupHold => "§31.3.3",
            TimingCheckKind::Removal => "§31.3.4",
            TimingCheckKind::Recovery => "§31.3.5",
            TimingCheckKind::RecRem => "§31.3.6",
            TimingCheckKind::Skew => "§31.4.1",
            TimingCheckKind::TimeSkew => "§31.4.2",
            TimingCheckKind::FullSkew => "§31.4.3",
            TimingCheckKind::Width => "§31.4.4",
            TimingCheckKind::Period => "§31.4.5",
            TimingCheckKind::NoChange => "§31.4.6",
        }
    }

    /// The check a name written with its `$` calls.
    pub fn from_name(name: &str) -> Option<TimingCheckKind> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The arguments of the check in the order they are written (IEEE 1800
    /// A.7.5.1). `$setup` alone writes its data event first.
    pub fn arguments(self) -> &'static [TimingCheckArgument] {
        use TimingCheckArgument::*;
        match self {
            TimingCheckKind::Setup => &[Data, Reference, Limit, Notifier],
            TimingCheckKind::Hold
            | TimingCheckKind::Recovery
            | TimingCheckKind::Removal
            | TimingCheckKind::Skew => &[Reference, Data, Limit, Notifier],
            TimingCheckKind::SetupHold | TimingCheckKind::RecRem => &[
                Reference,
                Data,
                SignedLimit,
                SignedLimit,
                Notifier,
                TimestampCondition,
                TimecheckCondition,
                DelayedReference,
                DelayedData,
            ],
            TimingCheckKind::TimeSkew => &[
                Reference,
                Data,
                Limit,
                Notifier,
                EventBasedFlag,
                RemainActiveFlag,
            ],
            TimingCheckKind::FullSkew => &[
                Reference,
                Data,
                Limit,
                Limit,
                Notifier,
                EventBasedFlag,
                RemainActiveFlag,
            ],
            TimingCheckKind::Period => &[Reference, Limit, Notifier],
            TimingCheckKind::Width => &[Reference, Limit, Threshold, Notifier],
            TimingCheckKind::NoChange => &[Reference, Data, Offset, Offset, Notifier],
        }
    }
}

/// One transition an `edge [ ... ]` list names, `01` or `x1` (IEEE 1800
/// §31.5), as it is written. A `z` is treated as an `x` when the check is
/// run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeTransition {
    pub from: Bit,
    pub to: Bit,
}

/// The transitions a timing check event is limited to (IEEE 1800 A.7.5.3
/// `timing_check_event_control`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimingCheckEdge {
    /// `posedge`, `negedge` or, in SystemVerilog, a bare `edge`.
    Edge(Edge),
    /// `edge [01, x1]`.
    Transitions(Box<[EdgeTransition]>),
}

/// The expression sampled for a conditioned timing event and the values
/// that enable it (IEEE 1800-2017 §31.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimingCheckCondition {
    /// Sample the least significant bit of this expression at the event.
    pub signal: ExprId,
    pub(crate) active: Bit,
    pub(crate) unknown_enables: bool,
}

/// An event of a system timing check: a transition of a port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimingCheckEvent {
    /// The transitions that count; `None` is any.
    pub edge: Option<TimingCheckEdge>,
    /// A reference to a port of the instance, or a bit or part select of it
    /// whose index or bounds are constants of the instance. A transition of
    /// one or more bits of a vector is one transition (IEEE 1800 §31.8).
    pub signal: ExprId,
    /// The whole expression after `&&&`, as written. For evaluation use
    /// [`Self::conditioning`] to identify the signal to sample.
    pub condition: Option<ExprId>,
}

impl TimingCheckEvent {
    /// The timing predicate, including its conditioning signal before a
    /// scalar comparison can turn an unknown input into a known result.
    pub fn conditioning(&self, design: &Design) -> Option<TimingCheckCondition> {
        self.condition.map(|expr| {
            design
                .specify_facts()
                .timing_conditions
                .get(&expr)
                .copied()
                .unwrap_or(TimingCheckCondition {
                    signal: expr,
                    active: Bit::One,
                    unknown_enables: false,
                })
        })
    }
}

/// A system timing check of a specify block (IEEE 1364-2005 clause 15; IEEE
/// 1800 clause 31), as the instance that holds it reads its arguments. Every
/// limit, offset, threshold and flag is a constant expression of the
/// instance, lowered as it is written and possibly a `min:typ:max`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimingCheck {
    pub instance: InstanceId,
    /// The scope its names are resolved in: the instance's own.
    pub scope: ScopeId,
    pub kind: TimingCheckKind,
    pub reference: TimingCheckEvent,
    /// The data event; `None` for `$period`, whose data event is the same
    /// edge of the reference signal, and for `$width`, whose data event is
    /// the opposite one (IEEE 1800 §31.4.4, §31.4.5).
    pub data: Option<TimingCheckEvent>,
    /// The limits in the order they are written: the setup and the hold
    /// limit of `$setuphold`, the recovery and the removal limit of
    /// `$recrem`, the two limits of `$fullskew`, the start and the end edge
    /// offset of `$nochange`, and one limit for any other check.
    pub limits: Box<[ExprId]>,
    /// The threshold of `$width`; zero when it is not given.
    pub threshold: Option<ExprId>,
    /// The variable a violation toggles (IEEE 1800 §31.6).
    pub notifier: Option<ObjectId>,
    pub timestamp_condition: Option<ExprId>,
    pub timecheck_condition: Option<ExprId>,
    /// The signal that carries the reference signal as a negative limit
    /// delays it, a net or a variable or one bit of it (IEEE 1800 §31.9.1).
    pub delayed_reference: Option<ExprId>,
    /// As [`Self::delayed_reference`], for the data signal.
    pub delayed_data: Option<ExprId>,
    pub event_based: Option<ExprId>,
    pub remain_active: Option<ExprId>,
    /// From the name of the check to the `;`.
    pub loc: Loc,
}
