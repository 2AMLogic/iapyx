//! The clocking blocks of an elaborated design (IEEE 1800 clause 14): what
//! each block waits for and the signals it samples and drives, as written.

use super::source::Loc;
use super::{ClockingId, Edge, EventControl, ExprId, InstanceId, ScopeId};

/// The direction of a clocking signal (IEEE 1800 §14.2.2, §14.3); a
/// signal written `input #1 output #2` is an `Inout`, with a skew for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockingDirection {
    Input,
    Output,
    Inout,
}

impl ClockingDirection {
    /// The keyword as it is written before the signals.
    pub fn keyword(self) -> &'static str {
        match self {
            ClockingDirection::Input => "input",
            ClockingDirection::Output => "output",
            ClockingDirection::Inout => "inout",
        }
    }
}

/// The delay of a clocking skew (IEEE 1800 §14.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkewDelay {
    /// A delay as written, `#10ns`: an expression of the instance.
    Delay(ExprId),
    /// `#1step`, the time check unit: the signal is sampled in the region
    /// the clocking event is observed in. When in that region is the
    /// kernel's.
    Step,
}

/// A clocking skew (IEEE 1800 §14.4): an edge, a delay or both, as written
/// after a direction or in the `default` item of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockingSkew {
    pub edge: Option<Edge>,
    pub delay: Option<SkewDelay>,
}

/// A clocking signal, a clockvar (IEEE 1800 §14.2.2): the name it is known
/// by in the block and what it samples or drives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockingSignal {
    pub name: String,
    /// The net or the variable the name declares in the scope of the block,
    /// a reference, for a signal written without `= expression`. `None`
    /// for one written with it, whose name stands for no object, and when
    /// the name declares nothing, which is an error at the name.
    pub signal: Option<ExprId>,
    pub direction: ClockingDirection,
    /// The input skew of an `input` or an `inout` signal, when its
    /// declaration writes one; the default of the block applies otherwise.
    pub input_skew: Option<ClockingSkew>,
    /// The output skew of an `output` or an `inout` signal, when its
    /// declaration writes one.
    pub output_skew: Option<ClockingSkew>,
    /// The expression written after `=`, `input a = u.q;`: what the
    /// clockvar is bound to (IEEE 1800 §14.5). It is no default value.
    pub default: Option<ExprId>,
    pub loc: Loc,
}

impl ClockingSignal {
    /// The expression the clockvar samples or drives: the one written after
    /// `=` (IEEE 1800 §14.5), and otherwise the signal of its own name.
    pub(crate) fn bound(&self) -> Option<ExprId> {
        self.default.or(self.signal)
    }
}

/// A clockvar named through its block, `cb.q` or `u.cb.q` (IEEE 1800
/// §14.2.2, §14.16): the block and its signal by its position among the
/// signals of the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockingVar {
    pub block: ClockingId,
    pub signal: u32,
}

/// A clocking block of an instance (IEEE 1800 clause 14): the event it is
/// clocked on, the default skews of its signals and its signals, in the
/// order they are written. Which of two default skews a signal takes, when
/// it samples and drives, and what a clocking statement does, is for the
/// kernel to decide as the design runs.
#[derive(Clone, Debug, PartialEq)]
pub struct ClockingBlock {
    pub instance: InstanceId,
    /// The scope its names are resolved in: the instance's own, or a
    /// generate block's.
    pub scope: ScopeId,
    /// The name after `clocking`; `None` for a block written without one.
    pub name: Option<String>,
    pub event: EventControl,
    /// The default input skew of the block, `default input #1step ...`.
    pub default_input: Option<ClockingSkew>,
    /// The default output skew of the block, `... output #0;`.
    pub default_output: Option<ClockingSkew>,
    pub signals: Box<[ClockingSignal]>,
    /// Whether the block is the global one (IEEE 1800 §14.12).
    pub global: bool,
    /// From `default` or `clocking` to the name, when there is one.
    pub loc: Loc,
}
