//! Source files and the map from preprocessed text back to them.
//!
//! Every byte of the text the preprocessor emits is copied from somewhere:
//! a source file, or text a macro expansion produced, which was itself copied
//! from a macro definition and from the macro's actual arguments. The map
//! records that origin for each run of output bytes, so a position in the
//! preprocessed text resolves to the file, line and column it came from, and
//! through every macro expansion on the way (IEEE 1364-2005 §19.3.1).

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type FileId = u32;
pub type ExpansionId = u32;

/// A byte range in one source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(file: FileId, start: usize, end: usize) -> Self {
        Span {
            file,
            start: start as u32,
            end: end as u32,
        }
    }
}

/// Where a run of preprocessed text was copied from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The text it was copied from.
    pub span: Span,
    /// The macro expansion that produced it, if any.
    pub expansion: Option<ExpansionId>,
}

/// One use of a text macro.
#[derive(Clone, Debug)]
pub struct Expansion {
    pub name: String,
    /// The whole use: the name and its actual arguments.
    pub use_site: Origin,
    /// The name in the `define directive.
    pub definition: Span,
    /// The expansion the use was written in, if the use is inside a macro
    /// definition.
    pub parent: Option<ExpansionId>,
}

/// A file as the preprocessor loaded it, with what it reports itself as.
#[derive(Debug)]
pub struct SourceFile {
    path: PathBuf,
    name: String,
    text: Arc<str>,
    line_starts: Vec<u32>,
    overrides: Vec<Override>,
}

#[derive(Clone, Debug)]
struct Override {
    from: u32,
    line: u32,
    file: Option<String>,
}

impl SourceFile {
    pub fn new(path: PathBuf, text: String) -> Self {
        let text: Arc<str> = Arc::from(text.as_str());
        let mut line_starts = vec![0];
        for (index, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(index as u32 + 1);
            }
        }
        SourceFile {
            name: path.to_string_lossy().into_owned(),
            path,
            text,
            line_starts,
            overrides: Vec::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The path as text, as diagnostics name the file.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &Arc<str> {
        &self.text
    }

    /// The one-based line holding a byte offset.
    pub fn line_of(&self, offset: usize) -> u32 {
        let index = self
            .line_starts
            .partition_point(|&start| start as usize <= offset);
        index as u32
    }

    /// The one-based line and character column of a byte offset.
    pub fn line_column(&self, offset: usize) -> (u32, u32) {
        let line = self.line_of(offset);
        let start = self.line_starts[line as usize - 1] as usize;
        // An offset inside a multi-byte character reports that character.
        let mut end = offset.min(self.text.len());
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        let column = self.text[start..end].chars().count() + 1;
        (line, column as u32)
    }

    /// The text of a one-based line, without its line break.
    pub fn line_text(&self, line: u32) -> &str {
        let index = line as usize;
        if index == 0 || index > self.line_starts.len() {
            return "";
        }
        let start = self.line_starts[index - 1] as usize;
        let end = self
            .line_starts
            .get(index)
            .map_or(self.text.len(), |&value| value as usize);
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }

    /// Records a `line directive: from `from` on, the next line reports
    /// itself as `line`, in the file named `file` when one is given.
    pub fn add_override(&mut self, from: usize, line: u32, file: Option<String>) {
        let last = self.overrides.last();
        if last.is_some_and(|last| last.from as usize == from) {
            return;
        }
        self.overrides.push(Override {
            from: from as u32,
            line,
            file,
        });
    }

    /// The line number and file name a byte offset reports, as a diagnostic
    /// prints them: physical, unless a `line directive changed them.
    pub fn reported(&self, offset: usize) -> (u32, &str) {
        let index = self
            .overrides
            .partition_point(|rule| rule.from as usize <= offset);
        match index.checked_sub(1).map(|i| &self.overrides[i]) {
            None => (self.line_of(offset), self.name.as_str()),
            Some(rule) => {
                let shift = self.line_of(offset) as i64 - self.line_of(rule.from as usize) as i64;
                let line = (rule.line as i64 + shift).max(0) as u32;
                (line, rule.file.as_deref().unwrap_or(self.name.as_str()))
            }
        }
    }
}

/// The files and expansions a preprocessed text was made from.
#[derive(Default, Debug)]
pub struct Sources {
    files: Vec<SourceFile>,
    expansions: Vec<Expansion>,
}

impl Sources {
    pub fn add_file(&mut self, path: PathBuf, text: String) -> FileId {
        let id = self.files.len() as FileId;
        self.files.push(SourceFile::new(path, text));
        id
    }

    pub fn file(&self, id: FileId) -> &SourceFile {
        &self.files[id as usize]
    }

    pub fn file_mut(&mut self, id: FileId) -> &mut SourceFile {
        &mut self.files[id as usize]
    }

    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }

    pub fn add_expansion(&mut self, expansion: Expansion) -> ExpansionId {
        let id = self.expansions.len() as ExpansionId;
        self.expansions.push(expansion);
        id
    }

    pub fn expansion(&self, id: ExpansionId) -> &Expansion {
        &self.expansions[id as usize]
    }

    pub fn expansions(&self) -> &[Expansion] {
        &self.expansions
    }

    /// The position of a span's first byte.
    pub fn position(&self, span: Span) -> Position {
        let file = &self.files[span.file as usize];
        let offset = (span.start as usize).min(file.text.len());
        let (line, name) = file.reported(offset);
        let (_, column) = file.line_column(offset);
        Position {
            name: name.to_owned(),
            path: file.path.clone(),
            line,
            column,
            span: Some(span),
        }
    }

    /// The position of an origin: where its text sits.
    pub fn origin_position(&self, origin: Origin) -> Position {
        self.position(origin.span)
    }

    /// The expansions around an origin, innermost first.
    pub fn chain(&self, origin: Origin) -> impl Iterator<Item = &Expansion> {
        Chain {
            sources: self,
            next: origin.expansion,
        }
    }
}

struct Chain<'a> {
    sources: &'a Sources,
    next: Option<ExpansionId>,
}

impl<'a> Iterator for Chain<'a> {
    type Item = &'a Expansion;

    fn next(&mut self) -> Option<Self::Item> {
        let id = self.next?;
        let expansion = self.sources.expansion(id);
        self.next = expansion.parent;
        Some(expansion)
    }
}

/// A place in a source file, as a diagnostic names it: the file alone when
/// it could not be read, as it then has no text to point at.
#[derive(Clone, Debug)]
pub struct Position {
    /// The file name as it is reported: the path it was loaded from, unless
    /// a `line directive renamed it.
    pub name: String,
    /// The path the text was loaded from, or that could not be read.
    pub path: PathBuf,
    /// The line and column of the span's first byte; both zero for a file
    /// that could not be read.
    pub line: u32,
    pub column: u32,
    /// The text the line and column point at: `None` for a file that could
    /// not be read.
    pub span: Option<Span>,
}

impl Position {
    /// The position of a file that could not be read: the file alone.
    pub(crate) fn unreadable(path: &Path) -> Self {
        Position {
            name: path.to_string_lossy().into_owned(),
            path: path.to_path_buf(),
            line: 0,
            column: 0,
            span: None,
        }
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.span {
            Some(_) => write!(f, "{}:{}:{}", self.name, self.line, self.column),
            None => f.write_str(&self.name),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    start: u32,
    origin: Origin,
}

/// Maps the preprocessed text back to the sources it came from.
#[derive(Debug)]
pub struct SourceMap {
    sources: Sources,
    segments: Vec<Segment>,
    len: usize,
}

impl SourceMap {
    /// An empty map, for a preprocessed text of no bytes.
    pub fn empty() -> Self {
        SourceMap {
            sources: Sources::default(),
            segments: Vec::new(),
            len: 0,
        }
    }

    pub(crate) fn finish(sources: Sources, segments: Vec<(usize, Origin)>, len: usize) -> Self {
        let segments = segments
            .into_iter()
            .map(|(start, origin)| Segment {
                start: start as u32,
                origin,
            })
            .collect();
        SourceMap {
            sources,
            segments,
            len,
        }
    }

    pub fn sources(&self) -> &Sources {
        &self.sources
    }

    pub fn file(&self, id: FileId) -> &SourceFile {
        self.sources.file(id)
    }

    pub fn expansion(&self, id: ExpansionId) -> &Expansion {
        self.sources.expansion(id)
    }

    /// The origin of the byte at `offset`, if the text has one.
    pub fn origin(&self, offset: usize) -> Option<Origin> {
        if offset >= self.len {
            return None;
        }
        let index = self
            .segments
            .partition_point(|s| s.start as usize <= offset);
        self.segments
            .get(index.checked_sub(1)?)
            .map(|segment| segment.origin)
    }

    /// The byte at `offset`, as a span of its source.
    pub fn byte_span(&self, offset: usize) -> Option<(Origin, Span)> {
        let index = self
            .segments
            .partition_point(|s| s.start as usize <= offset);
        let segment = self.segments.get(index.checked_sub(1)?)?;
        let mut span = segment.origin.span;
        let shift = (offset - segment.start as usize).min((span.end - span.start) as usize);
        span.start += shift as u32;
        span.end = span.start;
        Some((segment.origin, span))
    }

    /// The position an origin's text sits at.
    pub fn position_at(&self, origin: Origin) -> Position {
        self.sources.origin_position(origin)
    }

    /// The position of the byte at `offset` in the preprocessed text.
    pub fn position(&self, offset: usize) -> Option<Position> {
        let (_, span) = self.byte_span(offset)?;
        Some(self.sources.position(span))
    }

    /// The position of an offset and the macro expansions it sits in,
    /// innermost first.
    pub fn locate(&self, offset: usize) -> Option<Location<'_>> {
        let (origin, span) = self.byte_span(offset)?;
        Some(Location {
            position: self.sources.position(span),
            chain: self.sources.chain(origin).collect(),
        })
    }

    /// A diagnostic at `offset` of the preprocessed text: for a parser that
    /// finds an error there and needs to name the macro use and the macro
    /// definition it came from.
    pub fn diagnostic(
        &self,
        severity: crate::diagnostic::Severity,
        offset: usize,
        message: impl Into<String>,
    ) -> Option<crate::diagnostic::Diagnostic> {
        let (mut origin, span) = self.byte_span(offset)?;
        origin.span = span;
        Some(crate::diagnostic::Diagnostic::at(
            &self.sources,
            severity,
            origin,
            message,
        ))
    }

    /// Every run of output bytes with one origin, in order.
    pub fn segments(&self) -> impl Iterator<Item = (std::ops::Range<usize>, Origin)> + '_ {
        let len = self.len;
        self.segments
            .iter()
            .enumerate()
            .map(move |(index, segment)| {
                let start = segment.start as usize;
                let end = self
                    .segments
                    .get(index + 1)
                    .map_or(len, |next| next.start as usize);
                (start..end, segment.origin)
            })
    }

    /// The invariants the map promises: segments start at zero, are in
    /// order, end at the text's length, and name files and expansions that
    /// exist, with spans inside their file.
    pub fn check(&self) -> Result<(), String> {
        let mut start = 0;
        if self.len == 0 {
            return Ok(());
        }
        if self.segments.first().map(|s| s.start) != Some(0) {
            return Err("the first segment does not start at zero".into());
        }
        for (index, segment) in self.segments.iter().enumerate() {
            if (segment.start as usize) < start || (segment.start as usize) >= self.len {
                return Err(format!("segment {index} starts out of order"));
            }
            start = segment.start as usize;
            let file = self.sources.files.get(segment.origin.span.file as usize);
            let Some(file) = file else {
                return Err(format!("segment {index} names a missing file"));
            };
            if segment.origin.span.start > segment.origin.span.end
                || segment.origin.span.end as usize > file.text.len()
            {
                return Err(format!("segment {index} has a span outside its file"));
            }
            if let Some(expansion) = segment.origin.expansion {
                if expansion as usize >= self.sources.expansions.len() {
                    return Err(format!("segment {index} names a missing expansion"));
                }
            }
        }
        Ok(())
    }
}

/// A position in the preprocessed text with the expansions around it.
#[derive(Debug)]
pub struct Location<'a> {
    pub position: Position,
    pub chain: Vec<&'a Expansion>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> SourceFile {
        SourceFile::new(PathBuf::from("a.v"), text.to_owned())
    }

    #[test]
    fn lines_and_columns_are_one_based_and_count_characters() {
        let file = file("ab\nlé\n");
        assert_eq!(file.line_of(0), 1);
        assert_eq!(file.line_of(3), 2);
        assert_eq!(file.line_column(0), (1, 1));
        assert_eq!(file.line_column(4), (2, 2));
        assert_eq!(file.line_column(6), (2, 3));
        assert_eq!(file.line_column(7), (3, 1));
        assert_eq!(file.line_text(2), "lé");
    }

    #[test]
    fn an_offset_inside_a_character_reports_that_character() {
        let file = file("w \u{3c0}x\n");
        assert_eq!(file.line_column(2), (1, 3));
        assert_eq!(file.line_column(3), (1, 3));
        assert_eq!(file.line_column(4), (1, 4));
    }

    #[test]
    fn a_line_directive_renames_the_lines_that_follow_it() {
        let mut file = file("`line 100 \"b.v\" 0\na\nb\n");
        file.add_override(18, 100, Some("b.v".to_owned()));
        assert_eq!(file.reported(5), (1, "a.v"));
        assert_eq!(file.reported(18), (100, "b.v"));
        assert_eq!(file.reported(20), (101, "b.v"));
    }

    #[test]
    fn the_map_resolves_every_byte_and_checks_itself() {
        let mut sources = Sources::default();
        let a = sources.add_file(PathBuf::from("a.v"), "xyz".to_owned());
        let map = SourceMap::finish(
            sources,
            vec![(
                0,
                Origin {
                    span: Span::new(a, 0, 2),
                    expansion: None,
                },
            )],
            3,
        );
        assert_eq!(map.origin(0), map.origin(1));
        assert_eq!(map.origin(2).map(|o| o.span.end), Some(2));
        assert_eq!(map.origin(3), None);
        assert_eq!(
            map.position(2).map(|p| p.to_string()),
            Some("a.v:1:3".into())
        );
        assert!(map.check().is_ok());
    }
}
