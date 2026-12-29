//! Four-state value change dumps (IEEE 1364-2005 §18.2).
//!
//! Give [`Writer::new`] the header text, declarations and scope selections. Call
//! [`Writer::time`] and [`Writer::change`] as values arrive. Advancing the
//! time commits the previous step, with one final value per changed signal.
//! [`Writer::finish`] commits the last step and checks the sink's flush.
//! This module neither schedules events nor executes system tasks.
//!
//! ```
//! use iapyx::design::Scale;
//! use iapyx::vcd::{Header, Scope, Value, VarKind, Variable, Writer};
//! use iapyx_value::Vec4;
//!
//! let flag = Variable {
//!     scope: vec![Scope::module("top")],
//!     name: "flag",
//!     signal: 0,
//!     kind: VarKind::Reg,
//!     width: 1,
//!     range: None,
//! };
//! let header = Header {
//!     date: "Tue Dec 29 2026",
//!     version: "iapyx $dumpfile(\"dump.vcd\")",
//!     scale: Scale::parse("1ns").unwrap(),
//! };
//! let mut dump = Writer::new(Vec::new(), &header, &[flag], &[])?;
//! dump.change(0, Value::Bits(Vec4::zero(1)))?;
//! dump.time(5)?;
//! dump.change(0, Value::Bits(Vec4::ones(1)))?;
//! assert!(dump.finish()?.ends_with(b"#5\n1!\n"));
//! # Ok::<(), iapyx::vcd::Error>(())
//! ```

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io::{self, Write};

use iapyx_value::{Bit, Vec4};

use crate::design::{Dim, NetType, Scale};

/// The header sections of a dump (§21.7.2.3), shared with the extended
/// writer [`crate::evcd`] (§21.7.4.1). The writers read no clock: the caller
/// supplies every text.
#[derive(Clone, Copy, Debug)]
pub struct Header<'a> {
    /// The text of `$date`.
    pub date: &'a str,
    /// The text of `$version`: the name and version of the simulator, then
    /// the system task that opened the file.
    pub version: &'a str,
    pub scale: Scale,
}

impl Header<'_> {
    // Refuse a bad header before anything reaches the sink.
    pub(crate) fn check(&self) -> Result<(), Error> {
        for (section, text) in [("$date", self.date), ("$version", self.version)] {
            if text.contains("$end") {
                return Err(Error::Text(section));
            }
        }
        if !matches!(self.scale.magnitude, 1 | 10 | 100) {
            return Err(Error::Scale(self.scale.magnitude));
        }
        Ok(())
    }

    pub(crate) fn write(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "$date\n{}\n$end", self.date)?;
        writeln!(out, "$version\n{}\n$end", self.version)?;
        writeln!(
            out,
            "$timescale {}{} $end",
            self.scale.magnitude,
            self.scale.unit.name()
        )
    }
}

/// One component of a variable's path, outermost scope first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Scope<'a> {
    pub name: &'a str,
    pub kind: ScopeKind,
}

impl<'a> Scope<'a> {
    pub fn module(name: &'a str) -> Self {
        Self {
            name,
            kind: ScopeKind::Module,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScopeKind {
    Module,
    Task,
    Function,
    Begin,
    Fork,
}

impl ScopeKind {
    fn keyword(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Task => "task",
            Self::Function => "function",
            Self::Begin => "begin",
            Self::Fork => "fork",
        }
    }
}

/// The type word of a four-state `$var` declaration (§18.2.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    Net(NetType),
    Reg,
    Integer,
    Parameter,
    Time,
    Event,
    Real,
}

impl VarKind {
    fn keyword(self) -> &'static str {
        match self {
            // Four-state VCD has no separate type words for these nets.
            Self::Net(NetType::Uwire | NetType::Interconnect) => "wire",
            Self::Net(net) => net.name(),
            Self::Reg => "reg",
            Self::Integer => "integer",
            Self::Parameter => "parameter",
            Self::Time => "time",
            Self::Event => "event",
            Self::Real => "real",
        }
    }

    fn dumps_unknown_when_off(self) -> bool {
        !matches!(self, Self::Parameter | Self::Event)
    }
}

/// One name in the dump. Give aliases the same caller-assigned `signal`
/// number, even if their declared ranges run in opposite directions.
/// Aliases must agree on whether `$dumpoff` writes an unknown value.
/// The width of a real is the size field in the file (1 in Icarus).
#[derive(Clone, Debug)]
pub struct Variable<'a> {
    pub scope: Vec<Scope<'a>>,
    pub name: &'a str,
    pub signal: usize,
    pub kind: VarKind,
    pub width: u32,
    pub range: Option<Dim>,
}

impl Variable<'_> {
    // Sorted paths keep a scope's declarations together. Only close and
    // reopen the suffix beyond the common ancestor (§18.2.4).
    fn enter_scope(&self, out: &mut impl Write, previous: &[Scope]) -> Result<(), Error> {
        let mut common = 0;
        for (old, new) in previous.iter().zip(&self.scope) {
            if old.name != new.name {
                break;
            }
            if old.kind != new.kind {
                return Err(Error::Declaration(self.signal));
            }
            common += 1;
        }
        for _ in &previous[common..] {
            writeln!(out, "$upscope $end")?;
        }
        for scope in &self.scope[common..] {
            if !valid_name(scope.name) {
                return Err(Error::Declaration(self.signal));
            }
            writeln!(out, "$scope {} {} $end", scope.kind.keyword(), scope.name)?;
        }
        Ok(())
    }

    fn write(&self, out: &mut impl Write, code: &str) -> io::Result<()> {
        write!(
            out,
            "$var {} {} {code} {}",
            self.kind.keyword(),
            self.width,
            self.name
        )?;
        if let Some(range) = self.range {
            write!(out, " {range}")?;
        }
        writeln!(out, " $end")
    }
}

/// `$dumpvars(levels, scope)` (§18.2.2). One level includes only the
/// named scope, two levels include its children, zero includes all descendants.
#[derive(Clone, Copy, Debug)]
pub struct Selection<'a> {
    pub scope: &'a [&'a str],
    pub levels: usize,
}

impl Selection<'_> {
    fn includes(self, path: &[Scope]) -> bool {
        let depth = self.scope.len();
        path.len() >= depth
            && (self.levels == 0 || path.len() - depth < self.levels)
            && path
                .iter()
                .take(depth)
                .map(|s| s.name)
                .eq(self.scope.iter().copied())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bits(Vec4),
    Real(f64),
}

#[derive(Debug)]
pub enum Error {
    Scale(u8),
    Declaration(usize),
    Undeclared(usize),
    Backwards {
        current: u64,
        next: u64,
    },
    Width {
        signal: usize,
        expected: u32,
        actual: u32,
    },
    Kind(usize),
    /// Header text that would end its own section, named by its keyword.
    Text(&'static str),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scale(n) => write!(f, "invalid VCD timescale magnitude {n}"),
            Self::Declaration(id) => write!(f, "invalid or conflicting declaration of signal {id}"),
            Self::Undeclared(id) => write!(f, "undeclared signal {id}"),
            Self::Backwards { current, next } => write!(f, "time {next} precedes {current}"),
            Self::Width {
                signal,
                expected,
                actual,
            } => write!(f, "signal {signal} expects {expected} bits, got {actual}"),
            Self::Kind(id) => write!(f, "real and bit vector mismatch for signal {id}"),
            Self::Text(section) => write!(f, "$end in the text of {section}"),
            Self::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

// Declarations are retained for validation even when filtered. Only selected
// signals have a slot, shared by every alias, in declaration order.
struct Declaration {
    width: u32,
    kind: VarKind,
    slot: Option<usize>,
}

struct Signal {
    code: String,
    kind: VarKind,
    value: Value,
}

// Printable ASCII from ! to ~, then !!, !" and so on (§18.2.4.4).
fn identifier(mut index: usize) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(char::from(b'!' + (index % 94) as u8));
        if index < 94 {
            return digits.into_iter().rev().collect();
        }
        index = index / 94 - 1;
    }
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty() && name != "$end" && name.bytes().all(|b| b.is_ascii_graphic())
}

/// A streaming writer. Use a buffered sink for files. As with
/// [`std::io::Write::write_all`], discard partial output after an I/O error.
/// An error writing a step also prevents `finish` from reporting success.
#[must_use = "call finish to write the last step and flush the sink"]
pub struct Writer<W> {
    output: W,
    declarations: HashMap<usize, Declaration>,
    signals: Vec<Signal>,
    changed: BTreeSet<usize>,
    time: Option<u64>,
    enabled: bool,
    checkpoint: Option<&'static str>,
    failure: Option<io::ErrorKind>,
}

impl<W: Write> Writer<W> {
    /// Write the header. An empty selection includes everything. Otherwise
    /// take the union of the selections and keep ancestors for their paths.
    /// Scope paths are sorted, preserving input order within each scope.
    /// Before the first change a bit is `x` and a real is zero.
    pub fn new(
        output: W,
        header: &Header,
        variables: &[Variable],
        selections: &[Selection],
    ) -> Result<Self, Error> {
        header.check()?;
        let mut writer = Self {
            output,
            declarations: HashMap::new(),
            signals: Vec::new(),
            changed: BTreeSet::new(),
            time: None,
            enabled: true,
            checkpoint: Some("$dumpvars"),
            failure: None,
        };
        header.write(&mut writer.output)?;
        writer.declare(variables, selections)?;
        writeln!(writer.output, "$enddefinitions $end")?;
        Ok(writer)
    }

    fn declare(&mut self, variables: &[Variable], selections: &[Selection]) -> Result<(), Error> {
        let mut ordered: Vec<_> = variables.iter().collect();
        ordered.sort_by(|a, b| a.scope.cmp(&b.scope));
        let mut current: &[Scope] = &[];
        let mut names = HashSet::new();
        for var in ordered {
            let id = var.signal;
            let real = var.kind == VarKind::Real;
            let decl = self.declarations.entry(id).or_insert(Declaration {
                width: var.width,
                kind: var.kind,
                slot: None,
            });
            if var.width == 0
                || var.width != decl.width
                || real != (decl.kind == VarKind::Real)
                || var.kind.dumps_unknown_when_off() != decl.kind.dumps_unknown_when_off()
                || var
                    .range
                    .is_some_and(|dim| real || dim.size() != u128::from(var.width))
            {
                return Err(Error::Declaration(id));
            }
            if !selections.is_empty() && !selections.iter().any(|s| s.includes(&var.scope)) {
                continue;
            }

            if current != var.scope {
                var.enter_scope(&mut self.output, current)?;
                names.clear();
                current = &var.scope;
            }
            if !valid_name(var.name) || !names.insert(var.name) {
                return Err(Error::Declaration(id));
            }

            let slot = *decl.slot.get_or_insert_with(|| {
                let index = self.signals.len();
                self.signals.push(Signal {
                    code: identifier(index),
                    kind: var.kind,
                    value: if real {
                        Value::Real(0.0)
                    } else {
                        Value::Bits(Vec4::unknown(var.width))
                    },
                });
                index
            });
            var.write(&mut self.output, &self.signals[slot].code)?;
        }
        for _ in current {
            writeln!(self.output, "$upscope $end")?;
        }
        Ok(())
    }

    /// Start or continue a step, in ticks of the declared scale. Explicit
    /// times include empty steps such as the time of the end of a run.
    pub fn time(&mut self, next: u64) -> Result<(), Error> {
        if let Some(current) = self.time {
            if next < current {
                return Err(Error::Backwards { current, next });
            }
            if next == current {
                return Ok(());
            }
            self.write_step(current)
                .inspect_err(|e| self.failure = Some(e.kind()))?;
        }
        self.time = Some(next);
        Ok(())
    }

    /// Set the current value, implicitly at time zero before the first
    /// `time` call. Unselected signals are checked but consume no slot.
    pub fn change(&mut self, signal: usize, value: Value) -> Result<(), Error> {
        let decl = self
            .declarations
            .get(&signal)
            .ok_or(Error::Undeclared(signal))?;
        if (decl.kind == VarKind::Real) != matches!(value, Value::Real(_)) {
            return Err(Error::Kind(signal));
        }
        if let Value::Bits(bits) = &value {
            if bits.width() != decl.width {
                return Err(Error::Width {
                    signal,
                    expected: decl.width,
                    actual: bits.width(),
                });
            }
        }
        if let Some(slot) = decl.slot {
            self.time.get_or_insert(0);
            self.signals[slot].value = value;
            if self.enabled && self.checkpoint.is_none() {
                self.changed.insert(slot);
            }
        }
        Ok(())
    }

    /// Emit an unknown checkpoint and suspend ordinary changes. Events and
    /// parameters keep their last dumped values, as in Icarus Verilog 13.0.
    pub fn dump_off(&mut self) {
        if self.enabled {
            self.time.get_or_insert(0);
            self.enabled = false;
            self.checkpoint = Some("$dumpoff");
        }
    }

    /// Resume with all current values, including updates while disabled.
    pub fn dump_on(&mut self) {
        if !self.enabled {
            self.enabled = true;
            self.checkpoint = Some("$dumpon");
        }
    }

    /// Request a checkpoint of all values while dumping is enabled. Before
    /// a step starts, this schedules the initial checkpoint at time zero.
    pub fn dump_all(&mut self) {
        if self.enabled {
            self.time.get_or_insert(0);
            self.checkpoint.get_or_insert("$dumpall");
        }
    }

    fn write_step(&mut self, time: u64) -> io::Result<()> {
        // The sink may already hold a prefix of this step. Replaying it
        // after an error could silently produce a malformed dump.
        if let Some(kind) = self.failure {
            return Err(io::Error::new(kind, "previous VCD write failed"));
        }
        writeln!(self.output, "#{time}")?;
        if let Some(command) = self.checkpoint {
            writeln!(self.output, "{command}")?;
            for signal in &self.signals {
                if self.enabled || signal.kind.dumps_unknown_when_off() {
                    signal.write(&mut self.output, self.enabled)?;
                }
            }
            writeln!(self.output, "$end")?;
            self.checkpoint = None;
        } else {
            for &slot in &self.changed {
                self.signals[slot].write(&mut self.output, true)?;
            }
        }
        self.changed.clear();
        Ok(())
    }

    /// Commit the final time step and return the sink only after flushing it.
    pub fn finish(mut self) -> Result<W, Error> {
        self.write_step(self.time.unwrap_or(0))?;
        self.output.flush()?;
        Ok(self.output)
    }
}

impl Signal {
    // Four-state value changes (§18.2.5). At $dumpoff a real has no x
    // digit. Use the rNaN spelling emitted by Icarus Verilog 13.0.
    fn write(&self, out: &mut impl Write, enabled: bool) -> io::Result<()> {
        let code = &self.code;
        match &self.value {
            Value::Real(value) => {
                let real = if enabled { *value } else { f64::NAN };
                writeln!(out, "r{real} {code}")
            }
            Value::Bits(bits) if bits.width() == 1 => {
                let digit = if enabled { bits.bit(0).as_char() } else { 'x' };
                writeln!(out, "{digit}{code}")
            }
            Value::Bits(_) if !enabled => writeln!(out, "bx {code}"),
            Value::Bits(bits) => writeln!(out, "b{} {code}", compressed(bits)),
        }
    }
}

// A short vector extends on the left with x or z if it starts with that
// digit, otherwise with 0 (§18.2.5). Drop a digit only if the next one
// would restore it. Thus 0001 becomes 1, but 000x needs 0x and 1111 stays.
fn compressed(bits: &Vec4) -> String {
    let mut high = bits.width() - 1;
    while high > 0 {
        let extension = match bits.bit(high - 1) {
            Bit::Zero | Bit::One => Bit::Zero,
            other => other,
        };
        if bits.bit(high) != extension {
            break;
        }
        high -= 1;
    }
    (0..=high).rev().map(|i| bits.bit(i).as_char()).collect()
}
