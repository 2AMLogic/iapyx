//! Diagnostics: a message at a position in the sources, with every macro
//! expansion on the way there.

use std::fmt;
use std::path::Path;

use crate::source::{Origin, Position, Sources};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        })
    }
}

/// A second position a diagnostic points at, with what it means.
#[derive(Clone, Debug)]
pub struct Note {
    pub position: Position,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub primary: Position,
    pub notes: Vec<Note>,
}

impl Diagnostic {
    /// A diagnostic at an origin. When the origin is inside a macro
    /// expansion, one note per expansion names where the macro was used and
    /// where it was defined, innermost first.
    pub fn at(
        sources: &Sources,
        severity: Severity,
        origin: Origin,
        message: impl Into<String>,
    ) -> Self {
        let primary = sources.origin_position(origin);
        let mut notes = Vec::new();
        for expansion in sources.chain(origin) {
            notes.push(Note {
                position: sources.origin_position(expansion.use_site),
                message: format!("in this expansion of macro `{}'", expansion.name),
            });
            notes.push(Note {
                position: sources.position(expansion.definition),
                message: format!("macro `{}' defined here", expansion.name),
            });
        }
        Diagnostic {
            severity,
            message: message.into(),
            primary,
            notes,
        }
    }

    /// A diagnostic about a file that could not be read. It names the file
    /// alone: there is no text to point at.
    pub fn at_path(severity: Severity, path: &Path, message: impl Into<String>) -> Self {
        Diagnostic {
            severity,
            message: message.into(),
            primary: Position::unreadable(path),
            notes: Vec::new(),
        }
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.primary, self.severity, self.message)?;
        for note in &self.notes {
            write!(f, "\n{}: note: {}", note.position, note.message)?;
        }
        Ok(())
    }
}

/// Collects the diagnostics of one run, in the order they were found.
#[derive(Debug, Default)]
pub struct Diagnostics(Vec<Diagnostic>);

impl Diagnostics {
    pub fn new() -> Self {
        Diagnostics(Vec::new())
    }

    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.0.push(diagnostic);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Diagnostic> + '_ {
        self.0.iter()
    }

    pub fn into_vec(self) -> Vec<Diagnostic> {
        self.0
    }

    pub fn has_errors(&self) -> bool {
        self.0.iter().any(Diagnostic::is_error)
    }
}
