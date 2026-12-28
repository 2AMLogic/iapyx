//! Reads Standard Delay Format (SDF 3.0) files into typed tables.
//!
//! [`read`] takes the text of a file and returns an [`SdfFile`] with one
//! [`Diagnostic`] per construct that is malformed or unknown. The reader
//! skips such a construct at a balanced parenthesis and goes on, so one bad
//! entry does not hide the entries after it. [`SdfFile::to_sdf`] prints the
//! tables back as SDF.
//!
//! Nothing here matches an entry to a specify path or a timing check; that
//! is the work of [`annotate`], which takes these tables and an elaborated
//! design. The tables keep what it needs: every `min:typ:max` member and
//! value slot that the file leaves empty stays empty, the values of a path
//! keep their count and grouping, conditions keep their text, and every
//! entry keeps the line it starts on.
//!
//! The coverage of each SDF construct is in `docs/gate-level.md`, section
//! "SDF reader coverage". The rules follow Open Verilog International,
//! *Standard Delay Format Specification, Version 3.0*, May 1995. Two
//! constructs that edition lacks are read too: `NETDELAY`, from OVI SDF
//! version 2.1 (February 1994), and `LABEL`, from the unapproved IEEE P1497
//! draft V0.10 (June 2000), which also has `NETDELAY`. Both are read whatever
//! `SDFVERSION` says.

pub mod annotate;
mod read;
mod write;

pub use annotate::{
    annotate, Annotation, CheckTiming, Corner, Counts, Interconnect, LabelValue, PathTiming,
    PortRef, Transition, Transitions, Warning,
};
pub use read::read;

/// A time in femtoseconds, already scaled by the file's `TIMESCALE`.
pub type Femtoseconds = i64;

/// A percentage in units of 10⁻¹⁵ percent: `25.0` is `25 * 10^15`.
/// `PATHPULSEPERCENT` values are not scaled by `TIMESCALE`.
pub type Percent = i64;

/// Where an entry or a diagnostic starts. Lines and columns count from 1,
/// and a column counts characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// One construct the reader could not take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub position: Position,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Position { line, column } = self.position;
        write!(f, "{line}:{column}: {}", self.message)
    }
}

/// A whole SDF file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SdfFile {
    pub header: Header,
    pub cells: Vec<Cell>,
}

impl SdfFile {
    /// Sets every [`Position`] to zero, so that two tables can be compared
    /// apart from where their entries stood.
    pub fn clear_positions(&mut self) {
        for cell in &mut self.cells {
            cell.position = Position::default();
            for delay in &mut cell.delays {
                delay.position = Position::default();
            }
            for check in &mut cell.checks {
                check.position = Position::default();
            }
            for label in &mut cell.labels {
                label.position = Position::default();
            }
        }
    }
}

/// The header entries. The text of `voltage` and `temperature` is a number
/// or a triple as written, without white space; neither changes how the rest
/// of the file is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub sdf_version: Option<String>,
    pub design: Option<String>,
    pub date: Option<String>,
    pub vendor: Option<String>,
    pub program: Option<String>,
    pub program_version: Option<String>,
    /// `DIVIDER`, `.` or `/`; a file without one uses `.`.
    pub divider: Option<char>,
    pub voltage: Option<String>,
    pub process: Option<String>,
    pub temperature: Option<String>,
    /// `TIMESCALE`; a file without one uses 1 ns.
    pub timescale: Option<Timescale>,
}

/// The unit of every time value of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timescale {
    /// 1, 10 or 100.
    pub magnitude: u16,
    pub unit: TimeUnit,
}

impl Default for Timescale {
    fn default() -> Self {
        Self {
            magnitude: 1,
            unit: TimeUnit::Ns,
        }
    }
}

impl Timescale {
    /// The power of ten that takes a value of the file to femtoseconds.
    fn exponent(self) -> u32 {
        let unit = match self.unit {
            TimeUnit::Ps => 3,
            TimeUnit::Ns => 6,
            TimeUnit::Us => 9,
        };
        unit + match self.magnitude {
            100 => 2,
            10 => 1,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeUnit {
    Us,
    Ns,
    Ps,
}

/// A `CELL` entry. `delays`, `checks` and `labels` are each in file order;
/// their positions order one against another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub position: Position,
    pub cell_type: String,
    pub instance: Instance,
    pub delays: Vec<DelayEntry>,
    pub checks: Vec<TimingCheck>,
    pub labels: Vec<Label>,
}

/// One definition of a `LABEL` section: a value for a named variable of the
/// timing model, such as a specparam.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub position: Position,
    pub mode: DelayMode,
    /// The name with the escape characters removed.
    pub name: String,
    /// One to twelve values, in [`Femtoseconds`].
    pub values: Vec<DelayValue>,
}

/// The `INSTANCE` of a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Instance {
    /// No path: the level the file is applied at.
    Here,
    /// `*`: every instance of the cell type.
    Wildcard,
    Path(Path),
}

/// A hierarchical name, split at the file's divider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path(pub Vec<Segment>);

/// One level of a path, or a port name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// The name with the escape characters removed. An escaped `[` or
    /// divider is part of this name; an unescaped one is not.
    pub name: String,
    pub select: Option<Select>,
}

/// An unescaped bit specification at the end of an identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Select {
    Bit(u64),
    Range(u64, u64),
}

/// A port with an optional edge identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortSpec {
    pub edge: Option<Edge>,
    pub port: Path,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Posedge,
    Negedge,
    ZeroOne,
    OneZero,
    ZeroZ,
    ZOne,
    OneZ,
    ZZero,
}

impl Edge {
    const ALL: [(&'static str, Edge); 8] = [
        ("posedge", Edge::Posedge),
        ("negedge", Edge::Negedge),
        ("01", Edge::ZeroOne),
        ("10", Edge::OneZero),
        ("0z", Edge::ZeroZ),
        ("z1", Edge::ZOne),
        ("1z", Edge::OneZ),
        ("z0", Edge::ZZero),
    ];
}

/// A number, a triple or an empty pair of parentheses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// `()`: the annotator changes nothing.
    Empty,
    Single(i64),
    /// `min:typ:max`; at least one member is present.
    Triple([Option<i64>; 3]),
}

/// One `delval`: a delay alone, with a shared pulse limit, or with a
/// rejection limit and an error limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelayValue {
    Delay(Value),
    /// `((delay) (limit))`: the second value is both limits.
    Pulse(Value, Value),
    /// `((delay) (r-limit) (e-limit))`.
    RejectError(Value, Value, Value),
}

/// An entry of a `DELAY` section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelayEntry {
    pub position: Position,
    pub kind: DelayKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DelayKind {
    /// `PATHPULSE`; the limits are times in [`Femtoseconds`].
    PathPulse(PathPulse),
    /// `PATHPULSEPERCENT`; the limits are [`Percent`] of the path delay.
    PathPulsePercent(PathPulse),
    /// A definition inside `ABSOLUTE` or `INCREMENT`.
    Define { mode: DelayMode, delay: DelayDef },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathPulse {
    /// Input and output port; `None` means every path of the cell.
    pub path: Option<(Path, Path)>,
    pub reject: Value,
    /// Absent when the entry gives one value, which then sets both limits.
    pub error: Option<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelayMode {
    Absolute,
    Increment,
}

/// A `del_def`. Each list of delay values holds one to twelve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DelayDef {
    Iopath {
        condition: PathCondition,
        input: PortSpec,
        output: Path,
        /// The `RETAIN` lists. They are read and have no effect: the
        /// annotator ignores them (IEEE 1364-2001 §16.2.1, Table 62).
        ignored_retain: Vec<Vec<DelayValue>>,
        values: Vec<DelayValue>,
    },
    Port {
        port: Path,
        values: Vec<DelayValue>,
    },
    Interconnect {
        source: Path,
        load: Path,
        values: Vec<DelayValue>,
    },
    /// The delay of every path over a net. `net` names the net or a port on
    /// it; the file does not say which.
    NetDelay {
        net: Path,
        values: Vec<DelayValue>,
    },
    Device {
        port: Option<Path>,
        values: Vec<DelayValue>,
    },
}

/// What guards an `IOPATH`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathCondition {
    None,
    Cond(Condition),
    CondElse,
}

/// The condition of a `COND`, `SCOND` or `CCOND`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Condition {
    /// The optional condition label.
    pub label: Option<String>,
    /// The expression exactly as written, for matching by text.
    pub text: String,
}

/// A `port_tchk`: a port of a timing check with its own `COND`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckPort {
    pub condition: Option<Condition>,
    pub port: PortSpec,
}

/// An entry of a `TIMINGCHECK` section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimingCheck {
    pub position: Position,
    pub kind: CheckKind,
}

/// The ten timing checks of SDF 3.0. Limits are in [`Femtoseconds`]; the
/// ports are in the order the file gives them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckKind {
    Setup {
        data: CheckPort,
        reference: CheckPort,
        limit: Value,
    },
    Hold {
        data: CheckPort,
        reference: CheckPort,
        limit: Value,
    },
    SetupHold {
        data: CheckPort,
        reference: CheckPort,
        setup: Value,
        hold: Value,
        stamp: Option<Condition>,
        check: Option<Condition>,
    },
    Recovery {
        control: CheckPort,
        reference: CheckPort,
        limit: Value,
    },
    Removal {
        control: CheckPort,
        reference: CheckPort,
        limit: Value,
    },
    Recrem {
        control: CheckPort,
        reference: CheckPort,
        recovery: Value,
        removal: Value,
        stamp: Option<Condition>,
        check: Option<Condition>,
    },
    Skew {
        stamp: CheckPort,
        check: CheckPort,
        limit: Value,
    },
    Width {
        port: CheckPort,
        limit: Value,
    },
    Period {
        port: CheckPort,
        limit: Value,
    },
    NoChange {
        control: CheckPort,
        data: CheckPort,
        setup: Value,
        hold: Value,
    },
}
