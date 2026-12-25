//! The user-defined primitives of an elaborated design (IEEE 1364-2005
//! clause 8; IEEE 1800 clause 29): the ports of each primitive, the value
//! its output starts from and the rows of its table, as they are written.

use super::source::Loc;
use super::{Const, DefId};

/// A level symbol of a primitive's table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UdpLevel {
    /// `0`: logic 0.
    Zero,
    /// `1`: logic 1.
    One,
    /// `x` or `X`: unknown.
    Unknown,
    /// `b` or `B`: 0 or 1.
    Bit,
    /// `?`: 0, 1 or x.
    Any,
}

impl UdpLevel {
    /// The symbol as a table writes it.
    pub fn symbol(self) -> &'static str {
        match self {
            UdpLevel::Zero => "0",
            UdpLevel::One => "1",
            UdpLevel::Unknown => "x",
            UdpLevel::Bit => "b",
            UdpLevel::Any => "?",
        }
    }
}

/// An edge indicator of a row of a sequential primitive: an edge symbol,
/// or two level symbols in parentheses, the level left and the level
/// reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UdpEdge {
    /// `r` or `R`: 0 to 1.
    Rising,
    /// `f` or `F`: 1 to 0.
    Falling,
    /// `p` or `P`: 0 to 1, 0 to x or x to 1.
    Positive,
    /// `n` or `N`: 1 to 0, 1 to x or x to 0.
    Negative,
    /// `*`: any transition.
    Any,
    /// `(01)`, `(0x)`, `(b1)`: two level symbols.
    Transition(UdpLevel, UdpLevel),
}

impl UdpEdge {
    /// The indicator as a table writes it.
    pub fn text(self) -> String {
        match self {
            UdpEdge::Rising => "r".to_owned(),
            UdpEdge::Falling => "f".to_owned(),
            UdpEdge::Positive => "p".to_owned(),
            UdpEdge::Negative => "n".to_owned(),
            UdpEdge::Any => "*".to_owned(),
            UdpEdge::Transition(from, to) => {
                format!("({}{})", from.symbol(), to.symbol())
            }
        }
    }
}

/// One symbol of the input list of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UdpSymbol {
    Level(UdpLevel),
    Edge(UdpEdge),
}

impl UdpSymbol {
    /// The symbol as a table writes it.
    pub fn text(self) -> String {
        match self {
            UdpSymbol::Level(level) => level.symbol().to_owned(),
            UdpSymbol::Edge(edge) => edge.text(),
        }
    }
}

/// What a row gives the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UdpNext {
    /// A level symbol, `0`, `1` or `x`.
    Level(UdpLevel),
    /// `-`: the output keeps its value, in a sequential primitive alone.
    Hold,
}

impl UdpNext {
    /// The symbol as a table writes it.
    pub fn text(self) -> &'static str {
        match self {
            UdpNext::Level(level) => level.symbol(),
            UdpNext::Hold => "-",
        }
    }
}

/// One row of a primitive's table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UdpEntry {
    /// One symbol per input port, in the order of the ports.
    pub inputs: Box<[UdpSymbol]>,
    /// The current state of a row of a sequential primitive; `None` for a
    /// row of a combinational one.
    pub state: Option<UdpLevel>,
    /// What the row gives the output.
    pub output: UdpNext,
    pub loc: Loc,
}

/// A user-defined primitive: its ports, the value its output starts from
/// and its table. The output is the first port; it is declared `reg` in a
/// sequential primitive, whose rows give the current state and the next
/// state, and not in a combinational one. Which row matches a set of
/// inputs as the design runs is the kernel's.
#[derive(Clone, Debug, PartialEq)]
pub struct Udp {
    pub def: DefId,
    /// The name of the output port.
    pub output: String,
    /// Whether the output is declared `reg`: a sequential primitive.
    pub sequential: bool,
    /// The names of the input ports, after the output, in order.
    pub inputs: Box<[String]>,
    /// The value the `initial` statement gives the output, a bit that is
    /// 0, 1 or x; `None` when the primitive declares none.
    pub initial: Option<Const>,
    /// The rows of the table, in the order they are written. Only the rows
    /// elaboration could read are held.
    pub entries: Box<[UdpEntry]>,
    /// From `primitive` to `endprimitive`.
    pub loc: Loc,
}

impl Udp {
    /// How many terminals an instance of the primitive takes: its output
    /// and its inputs.
    pub fn terminals(&self) -> usize {
        1 + self.inputs.len()
    }
}
