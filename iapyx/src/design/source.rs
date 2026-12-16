//! Where the parts of a design came from: a location in the text that was
//! parsed, and the way back from there to the original files, through
//! `` `include `` directives and macro expansions (IEEE 1364-2005 §19.3.1).

use std::fmt;
use std::sync::Arc;

use iapyx_preproc::SourceMap;
use iapyx_syntax::text::LineIndex;
use iapyx_syntax::TextSize;

/// A byte range in one unit of parsed text.
///
/// The units are the [`SourceUnit`]s of a design, in the order they were
/// added. A unit's text is what the parser read, so an offset is the offset
/// of a token in the parse, which is an offset in an original file only
/// when the unit is that file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Loc {
    pub unit: u32,
    pub start: u32,
    pub end: u32,
}

impl Loc {
    pub fn new(unit: u32, start: usize, end: usize) -> Self {
        Loc {
            unit,
            start: start as u32,
            end: end as u32,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// Whether `other` lies whole inside this location.
    pub fn contains(&self, other: Loc) -> bool {
        self.unit == other.unit && self.start <= other.start && other.end <= self.end
    }
}

/// A place in the original sources: the file, and a one-based line and
/// column by character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    /// The file as a diagnostic names it: the path the text was loaded
    /// from, unless a `` `line `` directive renamed it.
    pub file: String,
    pub line: u32,
    pub column: u32,
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.column)
    }
}

/// One macro expansion a location sits in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expansion {
    /// The macro's name, without its backtick.
    pub name: String,
    /// Where the macro was used.
    pub use_site: Position,
    /// The macro's name in its `` `define ``.
    pub definition: Position,
}

/// Where a location sits: its position, the line of the original file it
/// is on, and the macro expansions around it, innermost first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub position: Position,
    /// The text of the physical line the location starts on, without its
    /// line break.
    pub line: String,
    pub expansions: Vec<Expansion>,
}

/// One unit of text that was parsed: a file, or the preprocessed text of a
/// compilation unit with the preprocessor's map back to its files.
#[derive(Clone, Debug)]
pub struct SourceUnit {
    name: String,
    text: Arc<str>,
    lines: LineIndex,
    map: Option<Arc<SourceMap>>,
}

impl SourceUnit {
    /// A file parsed as it is, so every position is the file's own.
    pub fn file(name: impl Into<String>, text: Arc<str>) -> Self {
        SourceUnit {
            name: name.into(),
            lines: LineIndex::new(&text),
            text,
            map: None,
        }
    }

    /// The preprocessed text of a compilation unit and the map that
    /// resolves its offsets.
    pub fn preprocessed(text: Arc<str>, map: Arc<SourceMap>) -> Self {
        let name = map
            .sources()
            .files()
            .first()
            .map_or_else(String::new, |file| file.name().to_owned());
        SourceUnit {
            name,
            lines: LineIndex::new(&text),
            text,
            map: Some(map),
        }
    }

    /// How the unit is named: its file, or the first file of a
    /// compilation unit.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The text that was parsed.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The length of the text that was parsed.
    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Where an offset of the parsed text came from.
    pub fn place(&self, offset: usize) -> Option<Place> {
        if offset > self.text.len() {
            return None;
        }
        let offset = self.floor_char(offset);
        if let Some(map) = self.map.as_deref() {
            return self.place_in(map, offset);
        }
        let span = self.lines.span(&self.text, TextSize::of(offset));
        let start = self.lines.line_start(span.line)?;
        Some(Place {
            position: Position {
                file: self.name.clone(),
                line: span.line,
                column: span.column,
            },
            line: line_text(&self.text, start.as_usize()),
            expansions: Vec::new(),
        })
    }

    /// Where an offset of preprocessed text came from, with every macro
    /// expansion around it.
    fn place_in(&self, map: &SourceMap, offset: usize) -> Option<Place> {
        let location = map.locate(offset)?;
        let span = location.position.span?;
        let file = map.file(span.file);
        let physical = file.line_of(span.start as usize);
        Some(Place {
            position: Position {
                file: location.position.name.clone(),
                line: location.position.line,
                column: location.position.column,
            },
            line: file.line_text(physical).to_owned(),
            expansions: location
                .chain
                .iter()
                .map(|expansion| {
                    let use_site = map.sources().position(expansion.use_site.span);
                    let definition = map.sources().position(expansion.definition);
                    Expansion {
                        name: expansion.name.clone(),
                        use_site: place_of(use_site),
                        definition: place_of(definition),
                    }
                })
                .collect(),
        })
    }

    /// The offset itself, or the start of the character it falls inside.
    fn floor_char(&self, offset: usize) -> usize {
        let mut end = offset.min(self.text.len());
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        end
    }
}

/// The position of the preprocessor's, without its span.
fn place_of(position: iapyx_preproc::Position) -> Position {
    Position {
        file: position.name,
        line: position.line,
        column: position.column,
    }
}

/// The text of the physical line that starts at `start`, without its line
/// break.
fn line_text(text: &str, start: usize) -> String {
    let rest = &text[start..];
    let end = rest.find('\n').unwrap_or(rest.len());
    rest[..end].trim_end_matches('\r').to_owned()
}

/// Every unit of text a design was parsed from.
#[derive(Debug, Default)]
pub struct Sources {
    units: Vec<SourceUnit>,
}

impl Sources {
    pub fn new() -> Self {
        Sources::default()
    }

    /// Adds a unit and returns its index, which is the unit of every
    /// [`Loc`] in it.
    pub fn add(&mut self, unit: SourceUnit) -> u32 {
        let index = self.units.len() as u32;
        self.units.push(unit);
        index
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn units(&self) -> &[SourceUnit] {
        &self.units
    }

    pub fn unit(&self, index: u32) -> Option<&SourceUnit> {
        self.units.get(index as usize)
    }

    /// The parsed text a location covers.
    pub fn text(&self, loc: Loc) -> Option<&str> {
        let unit = self.unit(loc.unit)?;
        let (start, end) = (loc.start as usize, loc.end as usize);
        let text = unit.text();
        (start <= end && end <= text.len()).then(|| &text[start..end])
    }

    /// Where a location starts in the original sources.
    pub fn place(&self, loc: Loc) -> Option<Place> {
        (loc.end >= loc.start).then(|| self.unit(loc.unit)?.place(loc.start as usize))?
    }

    /// The file, line and column a location starts at.
    pub fn position(&self, loc: Loc) -> Option<Position> {
        self.place(loc).map(|place| place.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(text: &str) -> SourceUnit {
        SourceUnit::file("top.v", Arc::from(text))
    }

    #[test]
    fn a_plain_file_is_its_own_map() {
        let mut sources = Sources::new();
        let index = sources.add(unit("wire w;\nreg r;\n"));
        let loc = Loc::new(index, 12, 13);
        let place = sources.place(loc).unwrap();
        assert_eq!(place.position.to_string(), "top.v:2:5");
        assert_eq!(place.line, "reg r;");
        assert!(place.expansions.is_empty());
        assert_eq!(sources.text(loc), Some("r"));
    }

    #[test]
    fn the_column_counts_characters() {
        let sources = Sources {
            units: vec![unit("wire é;\n")],
        };
        let loc = Loc::new(0, 5, 9);
        assert_eq!(sources.position(loc).unwrap().to_string(), "top.v:1:6");
    }

    #[test]
    fn a_location_outside_the_text_has_no_place() {
        let sources = Sources {
            units: vec![unit("wire w;")],
        };
        assert!(sources.place(Loc::new(0, 0, 0)).is_some());
        assert!(sources.place(Loc::new(0, 9, 9)).is_none());
        assert!(sources.place(Loc::new(0, 5, 4)).is_none());
        assert!(sources.place(Loc::new(1, 0, 0)).is_none());
        assert!(sources.text(Loc::new(0, 5, 4)).is_none());
    }

    #[test]
    fn a_location_contains_only_locations_of_its_unit() {
        let whole = Loc::new(0, 3, 9);
        assert!(whole.contains(Loc::new(0, 3, 4)));
        assert!(whole.contains(whole));
        assert!(!whole.contains(Loc::new(0, 2, 4)));
        assert!(!whole.contains(Loc::new(1, 4, 5)));
        assert!(Loc::new(0, 4, 4).is_empty());
    }
}
