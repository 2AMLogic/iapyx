//! The tables of the user-defined primitives a design holds (IEEE
//! 1364-2005 clause 8; IEEE 1800 clause 29): the value the output starts
//! from and the output after each event on the inputs.
//!
//! [`initial`] gives the first value of the output of a sequential
//! primitive. [`evaluate`] gives the output after one event, from the
//! previous and the new value of every input, in the order of the ports,
//! and from the current output. [`Instance`] holds those values and
//! applies the events one at a time. A combinational table, a
//! level-sensitive sequential table and an edge-sensitive one are read. A
//! combination no row matches gives `x`, and a `z` on an input reads as
//! `x`. Nothing schedules, delays or generates a notifier: the notifier of
//! a timing check is an input like any other.
//!
//! ```
//! use iapyx::design::SourceUnit;
//! use iapyx::elab::{elaborate, SourceFile};
//! use iapyx::udp::evaluate;
//! use iapyx_syntax::Language;
//! use iapyx_value::Bit;
//!
//! let text = "primitive nand2 (output y, input a, input b);\n  table 0 ? : 1 ; ? 0 : 1 ; 1 1 : 0 ; endtable\nendprimitive";
//! let unit = SourceUnit::file("top.v", std::sync::Arc::from(text));
//! let found = elaborate(vec![SourceFile::new("top.v", Language::Verilog2005.parse(text))], None);
//! let nand = &found.design.udps()[0];
//! let output = evaluate(nand, &[Bit::Zero, Bit::One], &[Bit::One, Bit::One], Bit::One).unwrap();
//! assert_eq!(output, Bit::Zero);
//! ```

use core::fmt;

use iapyx_value::Bit;

use crate::design::{Udp, UdpEdge, UdpEntry, UdpLevel, UdpNext, UdpSymbol};

/// Why a table is not evaluated. Elaboration refuses each in a design with
/// the code `udp`, so one reaches a caller that built a [`Udp`] by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The previous and the new values are not one per input port.
    Inputs {
        previous: usize,
        inputs: usize,
        expected: usize,
    },
    /// More than one input of a sequential primitive changes in one call:
    /// the events are applied one at a time, in an order the caller chooses
    /// ([`Instance::event`]).
    Changes { changed: usize },
    /// No input port has the number.
    Port { port: usize, inputs: usize },
    /// A row of the table is not one the clause gives.
    Row { row: usize, problem: Problem },
}

/// What is wrong with a row of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The row gives another number of symbols than the primitive has
    /// inputs.
    Width,
    /// An edge indicator in the row of a combinational primitive, or two
    /// in one row.
    Edge,
    /// A current state in the row of a combinational primitive, or none in
    /// the row of a sequential one.
    State,
    /// A next state that is not `0`, `1`, `x` or, in a sequential
    /// primitive, `-`.
    Output,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inputs {
                previous,
                inputs,
                expected,
            } => write!(
                f,
                "the primitive has {expected} inputs, and {previous} previous and {inputs} new \
                 values were given"
            ),
            Self::Changes { changed } => write!(
                f,
                "{changed} inputs of a sequential primitive change at once, and its events are \
                 applied one at a time"
            ),
            Self::Port { port, inputs } => {
                write!(f, "no input port has the number {port}, of {inputs}")
            }
            Self::Row { row, problem } => write!(f, "row {row} of the table: {problem}"),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Width => write!(f, "another number of symbols than the primitive has inputs"),
            Self::Edge => write!(
                f,
                "an edge indicator in the row of a combinational primitive, or two in one row"
            ),
            Self::State => write!(
                f,
                "a current state in the row of a combinational primitive, or none in the row of \
                 a sequential one"
            ),
            Self::Output => write!(
                f,
                "a next state that is not `0`, `1`, `x` or, in a sequential primitive, `-`"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// The value the output of `udp` starts from: what its `initial` statement
/// declares, `1'b0`, `1'b1` or `1'bx`, and `x` when it declares none (IEEE
/// 1364-2005 §8.1.3, §8.5). A combinational primitive holds no output between
/// events, and a constant that is not one bit reads as `x`.
#[must_use]
pub fn initial(udp: &Udp) -> Bit {
    if !udp.sequential {
        return Bit::X;
    }
    udp.initial
        .as_ref()
        .and_then(|initial| initial.bits())
        .filter(|bits| bits.width() == 1)
        .map_or(Bit::X, |bits| bits.bit(0))
}

/// The output of `udp` after an event that takes its inputs from
/// `previous` to `inputs`, one value per input port in the order of the
/// ports, where the output was `output` (IEEE 1364-2005 §8.2 to §8.4).
///
/// A row matches when each of its level symbols matches the new value of
/// its input, each of its edge indicators the change of its input, and its
/// current state, in a sequential primitive, the output. A `z` reads as
/// `x` in each, so an input that goes from `x` to `z` does not change and
/// fires no edge. A row with an edge indicator matches only when that
/// input changes. The first matching row without an edge indicator decides
/// the output, else the first matching row with one, else the output is
/// `x`. A next state of `-` keeps the output. The previous values of a
/// combinational primitive are not read.
///
/// A table that gives the same inputs, edges and current state two outputs
/// is illegal (IEEE 1800 §29.3.4). Elaboration refuses it with the code
/// `udp` and the design still holds its rows: the first such row is taken.
///
/// Several inputs changing at once are one event each, applied in the
/// order the caller chooses, each given the output of the one before
/// ([`Instance::event`]). The order can decide the output, so a call that
/// changes more than one input of a sequential primitive, `z` read as
/// `x`, is [`Error::Changes`]. An event that
/// changes no input, as a `z` for an `x`, is no event for a sequential
/// primitive: its output stays as it is.
pub fn evaluate(udp: &Udp, previous: &[Bit], inputs: &[Bit], output: Bit) -> Result<Bit, Error> {
    let expected = udp.inputs.len();
    if previous.len() != expected || inputs.len() != expected {
        return Err(Error::Inputs {
            previous: previous.len(),
            inputs: inputs.len(),
            expected,
        });
    }
    let changed = previous
        .iter()
        .zip(inputs)
        .filter(|(before, after)| level(**before) != level(**after))
        .count();
    let state = level(output);
    let (mut level_row, mut edge_row) = (None, None);
    for (index, entry) in udp.entries.iter().enumerate() {
        let next = checked(udp, index, entry)?;
        let mut edge = false;
        let mut matched = entry.state.is_none_or(|written| accepts(written, state));
        for ((symbol, before), after) in entry.inputs.iter().zip(previous).zip(inputs) {
            let (before, after) = (level(*before), level(*after));
            match symbol {
                UdpSymbol::Level(written) => matched &= accepts(*written, after),
                UdpSymbol::Edge(written) => {
                    edge = true;
                    matched &= fires(*written, before, after);
                }
            }
        }
        if matched {
            let first = if edge { &mut edge_row } else { &mut level_row };
            first.get_or_insert(next);
        }
    }
    if udp.sequential {
        match changed {
            0 => return Ok(output),
            1 => {}
            _ => return Err(Error::Changes { changed }),
        }
    }
    Ok(match level_row.or(edge_row) {
        Some(UdpNext::Level(written)) => match written {
            UdpLevel::Zero => Bit::Zero,
            UdpLevel::One => Bit::One,
            _ => Bit::X,
        },
        Some(UdpNext::Hold) => output,
        None => Bit::X,
    })
}

/// The inputs and the output of one instance of a primitive, to apply one
/// input event at a time.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance<'a> {
    udp: &'a Udp,
    inputs: Vec<Bit>,
    output: Bit,
}

impl<'a> Instance<'a> {
    /// An instance of `udp` whose inputs are all `x` and whose output is
    /// [`initial`].
    pub fn new(udp: &'a Udp) -> Self {
        Self {
            udp,
            inputs: vec![Bit::X; udp.inputs.len()],
            output: initial(udp),
        }
    }

    /// The value of every input, in the order of the ports.
    pub fn inputs(&self) -> &[Bit] {
        &self.inputs
    }

    /// The value of the output.
    pub fn output(&self) -> Bit {
        self.output
    }

    /// The event that takes the input port `port`, counted from 0, to
    /// `value`: the output after it, which the instance holds with the
    /// new input. An event that gives the input the value it reads as
    /// already, `x` for `z`, changes nothing.
    pub fn event(&mut self, port: usize, value: Bit) -> Result<Bit, Error> {
        if port >= self.inputs.len() {
            return Err(Error::Port {
                port,
                inputs: self.inputs.len(),
            });
        }
        let mut inputs = self.inputs.clone();
        inputs[port] = value;
        let output = evaluate(self.udp, &self.inputs, &inputs, self.output)?;
        self.inputs = inputs;
        self.output = output;
        Ok(output)
    }
}

/// The next state of a row, once the row is one the clause gives.
fn checked(udp: &Udp, row: usize, entry: &UdpEntry) -> Result<UdpNext, Error> {
    let edges = entry
        .inputs
        .iter()
        .filter(|symbol| matches!(symbol, UdpSymbol::Edge(_)))
        .count();
    let problem = if entry.inputs.len() != udp.inputs.len() {
        Problem::Width
    } else if entry.state.is_some() != udp.sequential {
        Problem::State
    } else if edges > 1 || (edges == 1 && !udp.sequential) {
        Problem::Edge
    } else if matches!(entry.output, UdpNext::Level(UdpLevel::Bit | UdpLevel::Any))
        || (matches!(entry.output, UdpNext::Hold) && !udp.sequential)
    {
        Problem::Output
    } else {
        return Ok(entry.output);
    };
    Err(Error::Row { row, problem })
}

/// The level a table reads in a value: `z` reads as `x` (IEEE 1364-2005
/// §8.1.5).
fn level(value: Bit) -> UdpLevel {
    match value {
        Bit::Zero => UdpLevel::Zero,
        Bit::One => UdpLevel::One,
        Bit::X | Bit::Z => UdpLevel::Unknown,
    }
}

/// Whether the level symbol `0`, `1`, `x`, `b` or `?` matches `value`
/// (IEEE 1364-2005 §8.1.6, Table 8-1).
pub(crate) fn accepts(symbol: UdpLevel, value: UdpLevel) -> bool {
    symbol == value
        || symbol == UdpLevel::Any
        || (symbol == UdpLevel::Bit && matches!(value, UdpLevel::Zero | UdpLevel::One))
}

/// Whether the edge indicator matches the change of one input from
/// `before` to `after` (IEEE 1364-2005 §8.1.6, Table 8-1; §8.4): an input that
/// does not change fires no edge.
pub(crate) fn fires(edge: UdpEdge, before: UdpLevel, after: UdpLevel) -> bool {
    if before == after {
        return false;
    }
    let pair = (before, after);
    match edge {
        UdpEdge::Rising => pair == (UdpLevel::Zero, UdpLevel::One),
        UdpEdge::Falling => pair == (UdpLevel::One, UdpLevel::Zero),
        UdpEdge::Positive => matches!(
            pair,
            (UdpLevel::Zero, UdpLevel::One)
                | (UdpLevel::Zero, UdpLevel::Unknown)
                | (UdpLevel::Unknown, UdpLevel::One)
        ),
        UdpEdge::Negative => matches!(
            pair,
            (UdpLevel::One, UdpLevel::Zero)
                | (UdpLevel::One, UdpLevel::Unknown)
                | (UdpLevel::Unknown, UdpLevel::Zero)
        ),
        UdpEdge::Any => true,
        UdpEdge::Transition(from, to) => accepts(from, before) && accepts(to, after),
    }
}
