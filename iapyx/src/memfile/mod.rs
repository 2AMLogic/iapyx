//! Reads and writes the memory files of `$readmemb`, `$readmemh`,
//! `$writememb` and `$writememh` (IEEE 1364-2005 §17.2; IEEE 1800-2017
//! §21.4 and §21.5).
//!
//! [`read`] takes the text of a file, the memory it is loaded into and the
//! optional start and finish addresses of the call, and returns the writes
//! the task makes, in order, with one diagnostic for each rule the file or
//! the call breaks. A diagnostic that is a warning leaves the words already
//! read where they are; one that is an error ends the load where it stands.
//! [`write()`] takes the words of a memory and returns the text
//! `$writememb` or `$writememh` writes for them, which [`read`] loads back
//! into the same words.
//!
//! The functions are pure and hold no state between calls, so a batched run
//! reads one file into every lane (`docs/batching.md`, §2). Nothing executes
//! a task, no path is resolved, and the memory is an unpacked array of
//! integral elements. Where the standard settles nothing, and where the two
//! references part, `docs/memory-files.md` records it.

mod read;
mod write;

pub use read::read;
pub use write::write;

use iapyx_value::Vec4;

/// The base of the digits in a memory file: that of `$readmemb` and
/// `$writememb`, or of `$readmemh` and `$writememh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Binary,
    Hex,
}

impl From<Base> for crate::format::Base {
    fn from(base: Base) -> Self {
        match base {
            Base::Binary => Self::Binary,
            Base::Hex => Self::Hex,
        }
    }
}

/// The memory a file is loaded into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    /// The declared range of addresses, as the declaration writes it: the
    /// left index and the right index.
    pub range: (i64, i64),
    /// The width of an element, in bits.
    pub width: u32,
    /// Whether an element holds two states only, as `bit`, `byte`,
    /// `shortint`, `int` and `longint` do. A file's `x` and `z` digits then
    /// read as 0 (IEEE 1800-2017 §21.4.2).
    pub two_state: bool,
}

impl Memory {
    /// The lowest address of the memory, whichever index of the range is
    /// the lower.
    #[must_use]
    pub fn low(&self) -> i64 {
        self.range.0.min(self.range.1)
    }

    /// The highest address of the memory.
    #[must_use]
    pub fn high(&self) -> i64 {
        self.range.0.max(self.range.1)
    }
}

/// Where a diagnostic points in a file. Lines and columns count from 1, and
/// a column counts characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// How seriously a rule is broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The load goes on, or ended because the file or the range did.
    Warning,
    /// The load ends at the diagnostic; the words before it stay written.
    Error,
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Severity::Warning => "warning",
            Severity::Error => "error",
        })
    }
}

/// A rule of the file format or of the addresses that is broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A word with more digits than an element has bits. The high digits
    /// are dropped. IEEE 1800-2017 §21.4 gives no rule for it.
    WideWord,
    /// A character that is not white space, a comment, `@` or a digit of
    /// the base.
    NotADigit,
    /// An `@` that no hexadecimal address follows at once (IEEE 1800-2017
    /// §21.4).
    NoAddress,
    /// A `/*` comment the file does not close. The comment ends with the
    /// file.
    OpenComment,
    /// An address of the file outside the range the call asks for, or
    /// outside the memory when the call asks for none (IEEE 1800-2017
    /// §21.4).
    AddressOutOfRange,
    /// A start address of the call that is not one of the memory's.
    StartOutOfRange,
    /// A finish address of the call that is not one of the memory's.
    FinishOutOfRange,
    /// A file with no `@` address and fewer words than the range holds.
    /// The words it does not supply keep their value (IEEE 1800-2017 §21.4).
    TooFewWords,
    /// More words than the range holds. The words past its end are not
    /// loaded.
    TooManyWords,
}

/// One broken rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Where in the file the rule is broken; `None` for a rule of the call.
    pub position: Option<Position>,
    pub severity: Severity,
    pub problem: Problem,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(Position { line, column }) = self.position {
            write!(f, "{line}:{column}: ")?;
        }
        write!(f, "{}: {}", self.severity, self.message)
    }
}

/// What a load writes, in the order the task writes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Load {
    /// An address and the value written there. A later write to the same
    /// address replaces an earlier one.
    pub writes: Vec<(i64, Vec4)>,
    pub diagnostics: Vec<Diagnostic>,
}
