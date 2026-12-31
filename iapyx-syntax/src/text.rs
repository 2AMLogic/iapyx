//! Offsets and ranges into source text, and the line and column of an
//! offset.

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
/// A byte offset into a source text.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TextSize(u32);

impl TextSize {
    pub const fn new(offset: u32) -> Self {
        Self(offset)
    }

    pub const fn of(offset: usize) -> Self {
        Self(offset as u32)
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

impl fmt::Debug for TextSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<u32> for TextSize {
    fn from(offset: u32) -> Self {
        Self(offset)
    }
}

impl core::ops::Add for TextSize {
    type Output = TextSize;

    fn add(self, other: TextSize) -> TextSize {
        TextSize(self.0 + other.0)
    }
}

impl core::ops::Sub for TextSize {
    type Output = TextSize;

    fn sub(self, other: TextSize) -> TextSize {
        TextSize(self.0 - other.0)
    }
}

/// A half-open byte range `[start, end)` into a source text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextRange {
    pub start: TextSize,
    pub end: TextSize,
}

impl TextRange {
    pub const fn new(start: TextSize, end: TextSize) -> Self {
        Self { start, end }
    }

    pub const fn empty(offset: TextSize) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    pub const fn at(offset: usize, len: usize) -> Self {
        Self::new(TextSize::of(offset), TextSize::of(offset + len))
    }

    pub const fn len(&self) -> usize {
        (self.end.0 - self.start.0) as usize
    }

    pub const fn is_empty(&self) -> bool {
        self.start.0 == self.end.0
    }

    pub const fn contains(&self, offset: TextSize) -> bool {
        self.start.0 <= offset.0 && offset.0 < self.end.0
    }

    /// Whether `other` starts no earlier and ends no later than this range.
    /// Unlike [`contains`](Self::contains) the bounds are inclusive: a range
    /// contains itself, and an empty range at either of its bounds.
    pub const fn contains_range(&self, other: TextRange) -> bool {
        self.start.0 <= other.start.0 && other.end.0 <= self.end.0
    }

    pub fn cover(&self, other: TextRange) -> TextRange {
        TextRange::new(self.start.min(other.start), self.end.max(other.end))
    }

    pub const fn as_usize(&self) -> (usize, usize) {
        (self.start.as_usize(), self.end.as_usize())
    }
}

impl fmt::Debug for TextRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.start.0, self.end.0)
    }
}

/// A position in a file: a one-based line and column, by character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub line: u32,
    pub column: u32,
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// The lines of one source text, so an offset becomes a line and column.
#[derive(Clone, Debug)]
pub struct LineIndex {
    /// The byte offset at which each line starts; the first is `0`.
    line_starts: Vec<TextSize>,
    length: TextSize,
}

impl LineIndex {
    pub fn new(source: &str) -> Self {
        let mut line_starts = vec![TextSize::new(0)];
        for (index, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(TextSize::of(index + 1));
            }
        }
        Self {
            line_starts,
            length: TextSize::of(source.len()),
        }
    }

    /// The zero-based index of the line an offset is on.
    pub fn line(&self, offset: TextSize) -> usize {
        let line = self
            .line_starts
            .partition_point(|&start| start <= offset)
            .saturating_sub(1);
        line.min(self.line_starts.len() - 1)
    }

    /// The one-based line and character column of an offset.
    pub fn span(&self, source: &str, offset: TextSize) -> Span {
        let offset = if offset > self.length {
            self.length
        } else {
            offset
        };
        let line = self.line(offset);
        let start = self.line_starts[line].as_usize();
        let column = source[start..offset.as_usize()].chars().count() + 1;
        Span {
            line: line as u32 + 1,
            column: column as u32,
        }
    }

    /// The byte offset at which a one-based line starts, or `None` past the end.
    pub fn line_start(&self, line: u32) -> Option<TextSize> {
        let index = (line as usize).checked_sub(1)?;
        self.line_starts.get(index).copied()
    }
}

/// The text of a byte range, which is valid UTF-8 because every token ends
/// on a character boundary.
pub fn slice(source: &str, range: TextRange) -> &str {
    let (start, end) = range.as_usize();
    let text = source.get(start..end);
    debug_assert!(
        text.is_some(),
        "token range {start}..{end} is not a slice of the {}-byte source",
        source.len()
    );
    text.unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::{TextRange, TextSize};

    #[test]
    fn a_range_contains_the_ranges_within_its_inclusive_bounds() {
        let range = TextRange::at(2, 3);
        for inner in [range, TextRange::at(2, 0), TextRange::at(5, 0)] {
            assert!(range.contains_range(inner), "{inner:?}");
        }
        for outer in [TextRange::at(1, 2), TextRange::at(4, 2)] {
            assert!(!range.contains_range(outer), "{outer:?}");
        }
        // The end is no offset of the range, though an empty range there is in it.
        assert!(!range.contains(TextSize::new(5)));
    }
}
