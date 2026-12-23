//! The module paths of an elaborated design: what the specify blocks of a
//! module declare between its ports, by index into the design.

use super::source::Loc;
use super::stmt::Edge;
use super::{ExprId, InstanceId, ScopeId};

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
