//! The diagnostics of elaboration: what went wrong, where, and whether the
//! language forbids it or iapyx does not read it yet.
//!
//! Both are errors to a user, and both carry the range of the text they are
//! about, so the line and column are the syntax tree's. They are kept apart
//! because they are worked off differently: an error of the language is a
//! defect in the design, and an unsupported construct is a gap in iapyx,
//! which `docs/typing-coverage.md` lists.

use iapyx_syntax::diagnostics::render_all;
use iapyx_syntax::text::{LineIndex, TextRange};
use iapyx_syntax::Diagnostic;

/// A failed request for a runtime value. A probe can discard this error,
/// but a part-select that needs a constant must report it even in a callee.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RuntimeRead {
    error: Diagnostic,
    in_select_bound: bool,
}

/// The diagnostics of one elaboration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diagnostics {
    /// A budget stopped evaluation, even if its diagnostic was already emitted.
    /// An optional constant fold must propagate this failure to its caller.
    pub(crate) evaluation_limited: bool,
    /// The parser already diagnosed an expression this evaluation needed.
    pub(crate) encountered_syntax_error: bool,
    /// Errors caused solely by requesting the value of a runtime expression.
    runtime_value_errors: Vec<RuntimeRead>,
    /// A runtime system call where the language requires a constant,
    /// even if the enclosing expression is only being probed.
    nonconstant_call: bool,
    errors: Vec<Diagnostic>,
    /// The errors that report a name declared twice in one scope, each one
    /// of `errors` as well.
    declared_twice: Vec<Diagnostic>,
    /// The errors that report a read of a parameter port with neither a type
    /// nor a default value, each one of `errors` as well.
    undetermined: Vec<Diagnostic>,
    /// How often such a read was met, a repeated one included.
    undetermined_met: usize,
    unsupported: Vec<Diagnostic>,
    /// The constructs reported by [`Self::unread_value`], each one of
    /// `unsupported` as well.
    unread_values: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reports that the design breaks a rule of the language.
    pub fn error(&mut self, range: TextRange, message: impl Into<String>) {
        self.errors.push(Diagnostic::error(range, message));
    }

    /// Reports a name a constant function declares twice in one scope, at
    /// its later declaration. The error is one of [`Self::errors`], and an
    /// elaborator that declares the scope itself reports it as well: it
    /// tells the error by [`Self::is_declared_twice`].
    pub(super) fn declared_twice_error(&mut self, range: TextRange, message: String) {
        let diagnostic = Diagnostic::error(range, message);
        self.errors.push(diagnostic.clone());
        self.declared_twice.push(diagnostic);
    }

    /// Whether `error` reports a name declared twice in one scope
    /// ([`Self::declared_twice_error`]).
    pub fn is_declared_twice(&self, error: &Diagnostic) -> bool {
        self.declared_twice.contains(error)
    }

    /// Reports a read of a parameter port with neither a type nor a default
    /// value. One read is one error however often it is evaluated.
    pub(super) fn undetermined_read(&mut self, range: TextRange, message: String) {
        self.undetermined_met += 1;
        let diagnostic = Diagnostic::error(range, message);
        if !self.undetermined.contains(&diagnostic) {
            self.errors.push(diagnostic.clone());
            self.undetermined.push(diagnostic);
        }
    }

    /// Whether `error` was reported by [`Self::undetermined_read`].
    pub(super) fn is_undetermined_read(&self, error: &Diagnostic) -> bool {
        self.undetermined.contains(error)
    }

    /// How often such a read has been met so far.
    pub(super) fn undetermined_met(&self) -> usize {
        self.undetermined_met
    }

    pub(super) fn runtime_value_error(&mut self, range: TextRange, message: String) {
        let diagnostic = Diagnostic::error(range, message);
        self.errors.push(diagnostic.clone());
        self.runtime_value_errors.push(RuntimeRead {
            error: diagnostic,
            in_select_bound: false,
        });
    }

    pub(super) fn runtime_reads(&self) -> usize {
        self.runtime_value_errors.len()
    }

    pub(super) fn mark_select_bound_reads(&mut self, start: usize) {
        for read in &mut self.runtime_value_errors[start..] {
            read.in_select_bound = true;
        }
    }

    pub(crate) fn is_select_bound_read(&self, error: &Diagnostic) -> bool {
        self.runtime_value_errors
            .iter()
            .any(|read| read.in_select_bound && read.error == *error)
    }

    /// A required constant inside an optional fold (for example a slice
    /// width) must still fail the fold. Keep this out of the count of
    /// errors that `failed_constant_probe` allows a type check to ignore.
    pub(super) fn nonconstant_call(&mut self, range: TextRange, message: String) {
        self.nonconstant_call = true;
        self.error(range, message);
    }

    /// Whether evaluation needed a value only available at run time.
    pub(crate) fn needs_runtime_value(&self) -> bool {
        !self.runtime_value_errors.is_empty() || self.nonconstant_call
    }

    /// An optional constant fold may fall back to type checking when its
    /// only errors came from reading runtime values.
    pub(super) fn failed_constant_probe(&self) -> bool {
        self.evaluation_limited
            || self.encountered_syntax_error
            || !self.unsupported.is_empty()
            || self.errors.len() != self.runtime_value_errors.len()
    }

    /// Reports a construct iapyx does not read yet, in the words a reader
    /// finds it: ``unsupported(range, "a streaming concatenation")``.
    pub fn unsupported(&mut self, range: TextRange, construct: impl Into<String>) {
        self.unsupported
            .push(Self::not_supported(range, &construct.into()));
    }

    /// Reports a construct whose type is known and whose value iapyx does
    /// not give, met where only the type was read. An operator types its
    /// operands before it reads their values, so the report is not final:
    /// [`Self::reading_value`] withdraws it, and the read of the value says
    /// what is wrong. Typed twice, the construct is reported once.
    pub(super) fn unread_value(&mut self, range: TextRange, construct: &str) {
        let report = Self::not_supported(range, construct);
        if !self.unread_values.contains(&report) {
            self.unsupported.push(report.clone());
            self.unread_values.push(report);
        }
    }

    /// Withdraws the report [`Self::unread_value`] made of a construct whose
    /// value is now read.
    pub(super) fn reading_value(&mut self, range: TextRange, construct: &str) {
        let report = Self::not_supported(range, construct);
        if let Some(known) = self.unread_values.iter().position(|known| *known == report) {
            self.unread_values.remove(known);
            if let Some(known) = self.unsupported.iter().position(|known| *known == report) {
                self.unsupported.remove(known);
            }
        }
    }

    /// Whether `report` was made by [`Self::unread_value`] and no read of the
    /// value followed.
    pub(crate) fn is_unread_value(&self, report: &Diagnostic) -> bool {
        self.unread_values.contains(report)
    }

    /// Move the preliminary reports for an operand into the separate
    /// diagnostics used to read its value. A cast that is actually read
    /// there can then withdraw its report just as in an ordinary read.
    pub(super) fn take_unread_values(&mut self, operand: TextRange) -> Self {
        let unread_values: Vec<_> = self
            .unread_values
            .extract_if(.., |report| operand.contains_range(report.range))
            .collect();
        self.unsupported
            .retain(|report| !unread_values.contains(report));
        Self {
            unsupported: unread_values.clone(),
            unread_values,
            ..Self::new()
        }
    }

    fn not_supported(range: TextRange, construct: &str) -> Diagnostic {
        Diagnostic::error(range, format!("{construct} is not supported yet"))
    }

    pub fn has_errors(&self) -> bool {
        !(self.errors.is_empty() && self.unsupported.is_empty())
    }

    /// How many errors evaluation has encountered, including repeated reads.
    /// A value that was not read yet is none: its type is known, and the
    /// evaluation goes on to read it.
    pub(crate) fn error_count(&self) -> usize {
        self.errors.len()
            + (self.unsupported.len() - self.unread_values.len())
            + (self.undetermined_met - self.undetermined.len())
    }

    pub fn is_empty(&self) -> bool {
        !self.has_errors()
    }

    /// The errors of the language, in the order they were found.
    pub fn errors(&self) -> &[Diagnostic] {
        &self.errors
    }

    /// The constructs iapyx does not read yet, in the order they were found.
    pub fn unsupported_constructs(&self) -> &[Diagnostic] {
        &self.unsupported
    }

    /// Every diagnostic in source order.
    pub fn all(&self) -> Vec<&Diagnostic> {
        let mut every: Vec<&Diagnostic> = self.errors.iter().chain(&self.unsupported).collect();
        every.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
        every
    }

    /// The messages of every diagnostic, in source order.
    pub fn messages(&self) -> Vec<String> {
        self.all()
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect()
    }

    /// Every diagnostic rendered as `file:line:column: error: message`, one
    /// per line, in source order.
    pub fn render(&self, file: &str, source: &str, lines: &LineIndex) -> String {
        let mut ordered: Vec<Diagnostic> = self
            .errors
            .iter()
            .chain(&self.unsupported)
            .cloned()
            .collect();
        ordered.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
        render_all(&ordered, file, source, lines)
    }

    /// Keep only the resolved parameter reads from a diagnostic type check.
    pub(super) fn extend_undetermined(&mut self, other: Diagnostics) {
        for read in other.undetermined {
            self.undetermined_read(read.range, read.message);
        }
    }

    /// Adds every diagnostic of `other` to this list.
    pub fn extend(&mut self, mut other: Diagnostics) {
        self.evaluation_limited |= other.evaluation_limited;
        self.encountered_syntax_error |= other.encountered_syntax_error;
        self.runtime_value_errors
            .append(&mut other.runtime_value_errors);
        self.nonconstant_call |= other.nonconstant_call;
        // Each evaluation fails independently, but two evaluations of the
        // same source read share a diagnostic in the combined list.
        other
            .errors
            .retain(|error| !self.is_undetermined_read(error));
        other
            .undetermined
            .retain(|error| !self.is_undetermined_read(error));
        other.unsupported.retain(|report| {
            !(other.unread_values.contains(report) && self.unread_values.contains(report))
        });
        other
            .unread_values
            .retain(|report| !self.unread_values.contains(report));
        self.errors.append(&mut other.errors);
        self.declared_twice.append(&mut other.declared_twice);
        self.undetermined.append(&mut other.undetermined);
        self.undetermined_met += other.undetermined_met;
        self.unsupported.append(&mut other.unsupported);
        self.unread_values.append(&mut other.unread_values);
    }
}

#[cfg(test)]
mod tests {
    use iapyx_syntax::text::{LineIndex, TextRange};

    use super::Diagnostics;

    #[test]
    fn errors_and_unsupported_are_kept_apart_and_rendered_in_order() {
        let mut diagnostics = Diagnostics::new();
        assert!(diagnostics.is_empty());
        diagnostics.error(TextRange::at(8, 3), "a rule of the language");
        diagnostics.unsupported(TextRange::at(2, 4), "a tagged union expression");
        assert_eq!(diagnostics.errors().len(), 1);
        assert_eq!(diagnostics.unsupported_constructs().len(), 1);
        assert_eq!(
            diagnostics.unsupported_constructs()[0].message,
            "a tagged union expression is not supported yet"
        );
        assert_eq!(
            diagnostics.messages(),
            [
                "a tagged union expression is not supported yet",
                "a rule of the language"
            ]
        );
        let source = "ab tagged cd efg";
        let lines = LineIndex::new(source);
        assert_eq!(
            diagnostics.render("f.v", source, &lines),
            "f.v:1:3: error: a tagged union expression is not supported yet\n\
             f.v:1:9: error: a rule of the language\n"
        );
        let mut more = Diagnostics::new();
        more.error(TextRange::at(0, 1), "first");
        diagnostics.extend(more);
        assert_eq!(diagnostics.all().len(), 3);
    }

    #[test]
    fn the_report_of_an_unread_value_is_withdrawn_when_it_is_read() {
        let (first, second) = (TextRange::at(2, 4), TextRange::at(8, 3));
        let mut diagnostics = Diagnostics::new();
        diagnostics.unread_value(first, "a cast");
        diagnostics.unread_value(first, "a cast");
        let mut more = Diagnostics::new();
        more.unread_value(first, "a cast");
        more.unread_value(second, "a cast");
        diagnostics.extend(more);
        assert_eq!(diagnostics.unsupported_constructs().len(), 2);
        assert!(diagnostics.has_errors());
        assert_eq!(diagnostics.error_count(), 0);
        diagnostics.reading_value(first, "a cast");
        let [left] = diagnostics.unsupported_constructs() else {
            panic!("{diagnostics:?}");
        };
        assert_eq!(left.range, second);
        assert!(diagnostics.is_unread_value(left));
        // A final report is not withdrawn.
        diagnostics.unsupported(first, "a cast");
        diagnostics.reading_value(first, "a cast");
        assert_eq!(diagnostics.unsupported_constructs().len(), 2);
        assert_eq!(diagnostics.error_count(), 1);
    }

    #[test]
    fn a_name_declared_twice_is_told_apart_among_the_errors() {
        let mut diagnostics = Diagnostics::new();
        diagnostics.error(TextRange::at(4, 1), "a rule of the language");
        diagnostics.declared_twice_error(TextRange::at(9, 1), "`a` is declared twice".to_owned());
        let mut more = Diagnostics::new();
        more.declared_twice_error(TextRange::at(2, 1), "`b` is declared twice".to_owned());
        diagnostics.extend(more);
        let declared: Vec<_> = diagnostics
            .errors()
            .iter()
            .filter(|error| diagnostics.is_declared_twice(error))
            .map(|error| error.message.as_str())
            .collect();
        assert_eq!(declared, ["`a` is declared twice", "`b` is declared twice"]);
        assert_eq!(diagnostics.messages().len(), 3);
    }
}
