//! Extended value change dumps, the port dumps of `$dumpports` (IEEE
//! 1800-2017 §21.7).
//!
//! Give [`Writer::new`] the header text and the ports, in the order that
//! numbers their identifier codes. Call [`Writer::time`] and
//! [`Writer::change`] as drivers change. A change says, for every bit of a
//! port, what drives it from outside the module and what drives it from
//! inside, and the writer derives the state character and the two strength
//! components from them (§21.7.4.3). Advancing the time commits the previous
//! step, with one record per port whose value changed (§21.7.4.1).
//! [`Writer::finish`] commits the last step, writes `$vcdclose`
//! (§21.7.3.6.1) and flushes. This module neither schedules events nor
//! executes system tasks.
//!
//! `docs/extended-vcd.md` cites the subclause of each behaviour and lists the
//! writer's own choices where the clause is silent.
//!
//! No differential test is possible with the pinned references: Icarus
//! Verilog 13.0 stops at `$dumpports` as not implemented, and Verilator
//! 5.054 writes a four-state VCD into the named file.
//!
//! ```
//! use iapyx::design::Scale;
//! use iapyx::evcd::{Direction, Header, Port, PortBit, Side, Writer};
//! use iapyx_value::{Bit, Drive};
//!
//! let a = Port {
//!     scope: vec!["top"],
//!     name: "a",
//!     direction: Direction::Input,
//!     range: None,
//! };
//! let header = Header {
//!     date: "December 29, 2026",
//!     version: "iapyx $dumpports(top, \"a.evcd\")",
//!     scale: Scale::parse("1ns").unwrap(),
//! };
//! let mut dump = Writer::new(Vec::new(), &header, &[a])?;
//! let high = PortBit {
//!     outside: Some(Side::new(Bit::One, Drive::STRONG)),
//!     inside: None,
//! };
//! dump.change(0, &[high])?;
//! dump.time(5)?;
//! let text = String::from_utf8(dump.finish()?).unwrap();
//! assert!(text.ends_with("#0\n$dumpports\npU 0 6 <0\n$end\n#5\n$vcdclose #5 $end\n"));
//! # Ok::<(), iapyx::vcd::Error>(())
//! ```

use std::collections::{BTreeSet, HashSet};
use std::io::{self, Write};

use iapyx_value::{Bit, Drive};

use crate::design::{Dim, Scale};
use crate::vcd::{valid_name, Error};

/// The declared direction of a port. The state of a driven port follows its
/// drivers; the direction only chooses the tri-state character of a port
/// that nothing is connected to drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
    Inout,
}

/// The header sections of a file (§21.7.4.1).
#[derive(Clone, Copy, Debug)]
pub struct Header<'a> {
    /// The text of `$date`.
    pub date: &'a str,
    /// The text of `$version`: the name and version of the simulator, then
    /// the `$dumpports` commands that opened the file.
    pub version: &'a str,
    pub scale: Scale,
}

/// One port of a dumped module (§21.7.4.2). A concatenated port is one entry
/// for each of its parts.
#[derive(Clone, Debug)]
pub struct Port<'a> {
    /// The module instance that has the port, outermost scope first.
    pub scope: Vec<&'a str>,
    pub name: &'a str,
    pub direction: Direction,
    /// The range of a vector, as declared; `None` for a scalar.
    pub range: Option<Dim>,
}

/// The drivers of one bit on one side of a port, already combined. Drivers
/// are primitives, continuous assignments and procedural continuous
/// assignments (§21.7.4.3.2); telling them apart is the caller's part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    /// `z` when the side is connected and tri-stated.
    pub value: Bit,
    pub drive: Drive,
    /// Two or more drivers are active.
    pub several: bool,
}

impl Side {
    /// A side with at most one active driver.
    #[must_use]
    pub const fn new(value: Bit, drive: Drive) -> Self {
        Self {
            value,
            drive,
            several: false,
        }
    }

    // The side as far as it drives: a value on a highz strength is a `z`.
    fn active(self) -> Option<Active> {
        let (zero, one) = self.drive.sides(self.value);
        let (zero, one) = (zero.level(), one.level());
        (zero.max(one) > 0).then_some(Active {
            value: self.value,
            zero,
            one,
            several: self.several,
        })
    }
}

/// What drives one bit of a port. `None` is a side with no driver at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortBit {
    /// The drivers outside the dumped module, the test fixture.
    pub outside: Option<Side>,
    /// The drivers inside the dumped module, the device under test.
    pub inside: Option<Side>,
}

#[derive(Clone, Copy)]
struct Active {
    value: Bit,
    zero: u8,
    one: u8,
    several: bool,
}

impl Active {
    // Strengths 5 to 7 are the strong range, 1 to 4 the weak one
    // (§21.7.4.3.2).
    fn is_strong(self) -> bool {
        self.zero.max(self.one) >= 5
    }
}

// The record of one bit: state character, 0 strength, 1 strength.
#[derive(Clone, Copy)]
struct State {
    character: char,
    zero: u8,
    one: u8,
}

// What `$dumpportsoff` records for every bit.
const OFF: State = State {
    character: 'X',
    zero: 6,
    one: 6,
};

impl PortBit {
    fn state(self, direction: Direction) -> State {
        let mut outside = self.outside.and_then(Side::active);
        let mut inside = self.inside.and_then(Side::active);
        // Of two sides in different ranges only the strong one is recorded,
        // as `d`, `u`, `l` or `h` with its own strengths (§21.7.4.3.2).
        if let (Some(a), Some(b)) = (outside, inside) {
            if a.is_strong() && !b.is_strong() {
                outside = Some(Active { several: true, ..a });
                inside = None;
            } else if b.is_strong() && !a.is_strong() {
                inside = Some(Active { several: true, ..b });
                outside = None;
            }
        }
        let single = |side: Active, chars: [char; 5]| match (side.value, side.several) {
            (Bit::Zero, false) => chars[0],
            (Bit::Zero, true) => chars[1],
            (Bit::One, false) => chars[2],
            (Bit::One, true) => chars[3],
            _ => chars[4],
        };
        let character = match (outside, inside) {
            (Some(a), Some(b)) => match (a.value, b.value) {
                (Bit::Zero, Bit::Zero) => '0',
                (Bit::Zero, Bit::One) => 'A',
                (Bit::Zero, _) => 'a',
                (Bit::One, Bit::One) => '1',
                (Bit::One, Bit::Zero) => 'B',
                (Bit::One, _) => 'b',
                (_, Bit::Zero) => 'C',
                (_, Bit::One) => 'c',
                _ => '?',
            },
            (Some(a), None) => single(a, ['D', 'd', 'U', 'u', 'N']),
            (None, Some(b)) => single(b, ['L', 'l', 'H', 'h', 'X']),
            (None, None) => match (self.outside, self.inside, direction) {
                (Some(_), Some(_), _) => 'f',
                (Some(_), None, _) | (None, None, Direction::Input) => 'Z',
                (None, Some(_), _) | (None, None, Direction::Output) => 'T',
                (None, None, Direction::Inout) => 'F',
            },
        };
        let sides = [outside, inside];
        let sides = sides.iter().flatten();
        State {
            character,
            zero: sides.clone().map(|s| s.zero).max().unwrap_or(0),
            one: sides.map(|s| s.one).max().unwrap_or(0),
        }
    }
}

struct Signal {
    direction: Direction,
    // Least significant bit first, as in a `Vec4`.
    bits: Vec<PortBit>,
    // The value last recorded, without the identifier code.
    last: String,
}

impl Signal {
    fn value(&self, off: bool) -> String {
        let states: Vec<State> = self
            .bits
            .iter()
            .rev()
            .map(|bit| if off { OFF } else { bit.state(self.direction) })
            .collect();
        let characters: String = states.iter().map(|s| s.character).collect();
        let zeros: String = states.iter().map(|s| char::from(b'0' + s.zero)).collect();
        let ones: String = states.iter().map(|s| char::from(b'0' + s.one)).collect();
        format!("p{characters} {zeros} {ones}")
    }
}

// Counts the bytes of the file for `$dumpportslimit`.
struct Counted<W> {
    sink: W,
    bytes: u64,
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let written = self.sink.write(buffer)?;
        self.bytes += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.sink.flush()
    }
}

/// A streaming writer of one extended dump file. Use a buffered sink for
/// files. After an I/O error discard the output; `finish` will not succeed.
#[must_use = "call finish to write the last step and close the dump"]
pub struct Writer<W> {
    output: Counted<W>,
    signals: Vec<Signal>,
    changed: BTreeSet<usize>,
    time: Option<u64>,
    enabled: bool,
    // The keyword sections of the open step, in the order of the calls.
    sections: Vec<&'static str>,
    limit: Option<u64>,
    full: bool,
    failure: Option<io::ErrorKind>,
}

impl<W: Write> Writer<W> {
    /// Write the header. Port `n` of the slice has the identifier code `<n`
    /// and is named `n` in [`Writer::change`]. Before its first change a
    /// port has no driver on either side.
    pub fn new(output: W, header: &Header, ports: &[Port]) -> Result<Self, Error> {
        let scale = header.scale;
        for (section, text) in [("$date", header.date), ("$version", header.version)] {
            if text.contains("$end") {
                return Err(Error::Text(section));
            }
        }
        if !matches!(scale.magnitude, 1 | 10 | 100) {
            return Err(Error::Scale(scale.magnitude));
        }
        let mut writer = Self {
            output: Counted {
                sink: output,
                bytes: 0,
            },
            signals: Vec::new(),
            changed: BTreeSet::new(),
            time: None,
            enabled: true,
            sections: vec!["$dumpports"],
            limit: None,
            full: false,
            failure: None,
        };
        writeln!(writer.output, "$date\n{}\n$end", header.date)?;
        writeln!(writer.output, "$version\n{}\n$end", header.version)?;
        writeln!(
            writer.output,
            "$timescale {}{} $end",
            scale.magnitude,
            scale.unit.name()
        )?;
        writer.declare(ports)?;
        writeln!(writer.output, "$enddefinitions $end")?;
        Ok(writer)
    }

    // One `$scope` with the full path for each run of ports of one module
    // (§21.7.4.2).
    fn declare(&mut self, ports: &[Port]) -> Result<(), Error> {
        let mut current: Option<&[&str]> = None;
        let mut names = HashSet::new();
        for (id, port) in ports.iter().enumerate() {
            let width = port.range.map_or(1, |range| range.size());
            let width = u32::try_from(width).map_err(|_| Error::Declaration(id))?;
            if port.scope.is_empty()
                || !port.scope.iter().copied().all(valid_name)
                || !valid_name(port.name)
                || !names.insert((&port.scope, port.name))
            {
                return Err(Error::Declaration(id));
            }
            if current != Some(&port.scope[..]) {
                if current.is_some() {
                    writeln!(self.output, "$upscope $end")?;
                }
                writeln!(self.output, "$scope module {} $end", port.scope.join("."))?;
                current = Some(&port.scope);
            }
            match port.range {
                Some(range) => write!(self.output, "$var port {range}")?,
                None => write!(self.output, "$var port 1")?,
            }
            writeln!(self.output, " <{id} {} $end", port.name)?;
            self.signals.push(Signal {
                direction: port.direction,
                bits: vec![PortBit::default(); width as usize],
                last: String::new(),
            });
        }
        if current.is_some() {
            writeln!(self.output, "$upscope $end")?;
        }
        Ok(())
    }

    /// Start or continue a step, in ticks of the declared scale.
    pub fn time(&mut self, next: u64) -> Result<(), Error> {
        if let Some(current) = self.time {
            if next < current {
                return Err(Error::Backwards { current, next });
            }
            if next == current {
                return Ok(());
            }
            self.write_step(current)?;
        }
        self.time = Some(next);
        Ok(())
    }

    /// Set the drivers of every bit of a port, least significant bit first,
    /// implicitly at time zero before the first `time` call.
    pub fn change(&mut self, port: usize, bits: &[PortBit]) -> Result<(), Error> {
        let signal = self.signals.get_mut(port).ok_or(Error::Undeclared(port))?;
        if bits.len() != signal.bits.len() {
            return Err(Error::Width {
                signal: port,
                expected: signal.bits.len() as u32,
                actual: u32::try_from(bits.len()).unwrap_or(u32::MAX),
            });
        }
        signal.bits.copy_from_slice(bits);
        self.time.get_or_insert(0);
        if self.enabled && self.sections.is_empty() {
            self.changed.insert(port);
        }
        Ok(())
    }

    /// `$dumpportsoff`: record every port as `X` and suspend changes
    /// (§21.7.3.2). Ignored while dumping is off.
    pub fn dump_ports_off(&mut self) {
        if self.enabled {
            self.time.get_or_insert(0);
            self.enabled = false;
            self.sections.push("$dumpportsoff");
        }
    }

    /// `$dumpportson`: resume, recording every port (§21.7.3.2). Ignored
    /// while dumping is on.
    pub fn dump_ports_on(&mut self) {
        if !self.enabled {
            self.enabled = true;
            self.sections.push("$dumpportson");
        }
    }

    /// `$dumpportsall`: record every port, changed or not (§21.7.3.3).
    /// Ignored while dumping is off, and where the step already records every
    /// port.
    pub fn dump_ports_all(&mut self) {
        if self.enabled {
            self.time.get_or_insert(0);
            if self.sections.is_empty() {
                self.sections.push("$dumpportsall");
            }
        }
    }

    /// `$dumpportslimit`: once a step would take the file past `bytes`, stop
    /// dumping for good and write a comment that says so. The comment and
    /// `$vcdclose` may lie past the limit (§21.7.3.4).
    pub fn dump_ports_limit(&mut self, bytes: u64) {
        self.limit = Some(bytes);
    }

    /// `$dumpportsflush`: flush the committed steps to the sink (§21.7.3.5).
    /// The step
    /// at the present time is still open and is not yet written.
    pub fn dump_ports_flush(&mut self) -> Result<(), Error> {
        self.check_failure()?;
        self.output
            .flush()
            .inspect_err(|e| self.failure = Some(e.kind()))?;
        Ok(())
    }

    fn check_failure(&self) -> io::Result<()> {
        match self.failure {
            Some(kind) => Err(io::Error::new(kind, "previous VCD write failed")),
            None => Ok(()),
        }
    }

    fn write_step(&mut self, time: u64) -> io::Result<()> {
        self.check_failure()?;
        if !self.full {
            self.try_write_step(time)
                .inspect_err(|e| self.failure = Some(e.kind()))?;
        }
        Ok(())
    }

    fn try_write_step(&mut self, time: u64) -> io::Result<()> {
        let mut step = Vec::new();
        writeln!(step, "#{time}")?;
        if self.sections.is_empty() {
            for &id in &self.changed {
                // Only a port whose value changed is listed (§21.7.4.1).
                let signal = &mut self.signals[id];
                let value = signal.value(false);
                if value != signal.last {
                    writeln!(step, "{value} <{id}")?;
                    signal.last = value;
                }
            }
        }
        for section in self.sections.drain(..) {
            writeln!(step, "{section}")?;
            for (id, signal) in self.signals.iter_mut().enumerate() {
                signal.last = signal.value(section == "$dumpportsoff");
                writeln!(step, "{} <{id}", signal.last)?;
            }
            writeln!(step, "$end")?;
        }
        self.changed.clear();
        let size = self.output.bytes + step.len() as u64;
        if self.limit.is_some_and(|limit| size > limit) {
            self.full = true;
            return writeln!(self.output, "$comment dump limit reached $end");
        }
        self.output.write_all(&step)
    }

    /// Commit the final time step, record the closing time in `$vcdclose`
    /// and return the sink only after flushing it.
    pub fn finish(mut self) -> Result<W, Error> {
        let time = self.time.unwrap_or(0);
        self.write_step(time)?;
        writeln!(self.output, "$vcdclose #{time} $end")?;
        self.output.flush()?;
        Ok(self.output.sink)
    }
}
