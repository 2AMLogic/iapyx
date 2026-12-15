//! Diagnostics: what went wrong, where, and how it is reported.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::text::{LineIndex, TextRange};

/// How serious a diagnostic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// One problem the lexer or the parser found: a message and the range of
/// the text it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub range: TextRange,
    pub message: String,
}

impl Diagnostic {
    pub fn error(range: TextRange, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            range,
            message: message.into(),
        }
    }

    pub fn warning(range: TextRange, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            range,
            message: message.into(),
        }
    }

    /// The diagnostic as a compiler prints it: `file:line:column: error:
    /// message`, with a one-based line and a character column.
    pub fn render(&self, file: &str, source: &str, lines: &LineIndex) -> String {
        let span = lines.span(source, self.range.start);
        format!(
            "{file}:{}: {}: {}",
            span,
            self.severity.as_str(),
            self.message
        )
    }

    /// The diagnostic with the source line under it and a caret at the
    /// column, the way a terminal shows it.
    pub fn render_with_caret(&self, file: &str, source: &str, lines: &LineIndex) -> String {
        let span = lines.span(source, self.range.start);
        let mut out = self.render(file, source, lines);
        if let Some(start) = lines.line_start(span.line) {
            let rest = &source[start.as_usize()..];
            let line_end = rest.find('\n').unwrap_or(rest.len());
            let text = &rest[..line_end].trim_end_matches('\r');
            let (from, to) = self.range.as_usize();
            // The caret counts characters, as the column does.
            let width = source
                .get(from..to)
                .map_or(self.range.len(), |token| token.chars().count())
                .max(1);
            let column = span.column as usize;
            let end_column = (column + width - 1).min(text.chars().count().max(column));
            out.push('\n');
            out.push_str(text);
            out.push('\n');
            for _ in 1..column {
                out.push(' ');
            }
            for _ in column..=end_column {
                out.push('^');
            }
        }
        out
    }
}

/// Every diagnostic of one file, rendered one per line, sorted by position.
pub fn render_all(
    diagnostics: &[Diagnostic],
    file: &str,
    source: &str,
    lines: &LineIndex,
) -> String {
    let mut ordered: Vec<&Diagnostic> = diagnostics.iter().collect();
    ordered.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
    let mut out = String::new();
    for diagnostic in ordered {
        out.push_str(&diagnostic.render(file, source, lines));
        out.push('\n');
    }
    out
}
