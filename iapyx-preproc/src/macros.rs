//! Text macros: a definition as the `define directive leaves it (IEEE
//! 1364-2005 §19.3.1), cut into the pieces a use substitutes into.

use std::ops::Range;

use crate::source::{Origin, Span};

/// Text with the origin of every run of its bytes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Traced {
    pub text: String,
    /// The end of each run and where it was copied from; the last ends at
    /// `text.len()`.
    pieces: Vec<Piece>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Piece {
    end: u32,
    origin: Origin,
}

impl Traced {
    pub fn push(&mut self, text: &str, origin: Origin) {
        if text.is_empty() {
            return;
        }
        self.text.push_str(text);
        if self
            .pieces
            .last()
            .is_none_or(|piece| piece.origin != origin)
        {
            self.pieces.push(Piece {
                end: self.text.len() as u32,
                origin,
            });
        } else {
            self.pieces.last_mut().expect("a piece").end = self.text.len() as u32;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The runs of `[start..end)` with their origins.
    pub fn runs(&self, range: Range<usize>) -> Vec<(Range<usize>, Origin)> {
        let mut runs = Vec::new();
        let mut start = range.start;
        let mut index = self
            .pieces
            .partition_point(|piece| piece.end as usize <= start);
        let end = range.end.min(self.text.len());
        while start < end {
            let Some(piece) = self.pieces.get(index) else {
                break;
            };
            let stop = (piece.end as usize).min(end);
            runs.push((start..stop, piece.origin));
            start = stop;
            index += 1;
        }
        runs
    }

    /// The origin of the byte at `offset`.
    pub fn origin_at(&self, offset: usize) -> Origin {
        let index = self
            .pieces
            .partition_point(|piece| piece.end as usize <= offset);
        self.pieces
            .get(index)
            .or_else(|| self.pieces.last())
            .map_or(
                Origin {
                    span: Span::new(0, 0, 0),
                    expansion: None,
                },
                |piece| piece.origin,
            )
    }

    /// Marks the runs that came straight from a definition or an actual
    /// argument as produced by expansion `id`. Runs another expansion
    /// produced keep theirs.
    pub fn enter_expansion(&mut self, id: crate::source::ExpansionId) {
        for piece in &mut self.pieces {
            if piece.origin.expansion.is_none() {
                piece.origin.expansion = Some(id);
            }
        }
    }

    /// Drops the horizontal whitespace at the end.
    pub fn trim_end_space(&mut self) {
        let end = self.text.trim_end_matches([' ', '\t']).len();
        let runs = self.runs(0..end);
        let text = std::mem::take(&mut self.text);
        self.pieces.clear();
        for (run, origin) in runs {
            self.push(&text[run], origin);
        }
    }

    /// Drops the whitespace at both ends.
    pub fn trim(&mut self) {
        let start = self.text.len() - self.text.trim_start().len();
        let end = self.text.trim_end().len();
        let runs = self.runs(start..end);
        let text = std::mem::take(&mut self.text);
        self.pieces.clear();
        for (run, origin) in runs {
            self.push(&text[run], origin);
        }
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Param {
    pub name: String,
    /// The default text, when the formal argument has one.
    pub default: Option<Traced>,
}

#[derive(Clone, Debug)]
pub(crate) enum ItemKind {
    /// A formal argument, by position in the parameter list.
    Arg(usize),
    /// Anything else, kept as written: a word, a string, a macro use, an
    /// operator.
    Text(String),
    Space(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub kind: ItemKind,
    pub origin: Origin,
}

#[derive(Clone, Debug)]
pub(crate) struct Macro {
    pub name_span: Span,
    /// `None` for a macro without a parameter list.
    pub params: Option<Vec<Param>>,
    pub body: Vec<Item>,
}

/// Cuts macro text into items. A formal argument is substituted only where
/// it stands as a whole word: not inside a longer identifier, and not inside
/// a string literal, where its name stays as written.
pub(crate) fn tokenize(
    text: &str,
    origin_at: &dyn Fn(usize) -> Origin,
    param: &dyn Fn(&str) -> Option<usize>,
) -> Vec<Item> {
    let bytes = text.as_bytes();
    let mut items = Vec::new();
    let mut pos = 0;
    let mut in_macro_string = false;
    while pos < bytes.len() {
        let start = pos;
        let byte = bytes[pos];
        let item = |kind| Item {
            kind,
            origin: origin_at(start),
        };
        if crate::scan::is_space_or_newline(byte) {
            while matches!(bytes.get(pos), Some(b) if crate::scan::is_space_or_newline(*b)) {
                pos += 1;
            }
            items.push(item(ItemKind::Space(text[start..pos].to_owned())));
        } else if byte == b'`' {
            pos += match bytes.get(pos + 1) {
                Some(b) if crate::scan::is_ident_start(*b) => {
                    1 + crate::scan::identifier_len(&text[pos + 1..])
                }
                Some(b'"') => {
                    in_macro_string = !in_macro_string;
                    2
                }
                Some(b'`') => 2,
                Some(b'\\')
                    if bytes.get(pos + 2) == Some(&b'`') && bytes.get(pos + 3) == Some(&b'"') =>
                {
                    4
                }
                _ => 1,
            };
            items.push(item(ItemKind::Text(text[start..pos].to_owned())));
        } else if byte == b'"' && !in_macro_string {
            pos += crate::scan::string_len(&text[pos..]).0;
            items.push(item(ItemKind::Text(text[start..pos].to_owned())));
        } else if crate::scan::is_ident_start(byte) {
            pos += crate::scan::identifier_len(&text[pos..]);
            items.push(item(match param(&text[start..pos]) {
                Some(index) => ItemKind::Arg(index),
                None => ItemKind::Text(text[start..pos].to_owned()),
            }));
        } else {
            pos += 1;
            while matches!(bytes.get(pos), Some(b) if !crate::scan::is_space_or_newline(*b) && *b != b'`' && *b != b'"' && !crate::scan::is_ident_start(*b))
            {
                pos += 1;
            }
            items.push(item(ItemKind::Text(text[start..pos].to_owned())));
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(offset: usize) -> Origin {
        Origin {
            span: Span::new(0, offset, offset),
            expansion: None,
        }
    }

    #[test]
    fn a_formal_argument_is_substituted_where_it_stands_as_a_whole_word() {
        // Inside a string literal the name stays as written, as Verilator
        // has it and the `" macro string exists to allow; inside a macro
        // string it is substituted. The differential test checks both.
        let items = tokenize(
            "x + x1 + \"x\" + `\"x\" + `M(x) + 8'hFF",
            &origin,
            &|name| (name == "x").then_some(0),
        );
        let kinds: Vec<ItemKind> = items.into_iter().map(|item| item.kind).collect();
        let text = format!("{kinds:?}");
        assert_eq!(text.matches("Arg(0)").count(), 3, "{text}");
        assert!(text.contains("Text(\"\\\"x\\\"\")"), "{text}");
        assert!(text.contains("Text(\"x1\")"));
        assert!(text.contains("Text(\"`M\")"));
        assert!(text.contains("Text(\"8'\")") && text.contains("Text(\"hFF\")"));
    }

    #[test]
    fn traced_text_maps_runs_back() {
        let mut traced = Traced::default();
        traced.push("ab", origin(0));
        traced.push("cd", origin(2));
        traced.push("ef", origin(9));
        let runs: Vec<(Range<usize>, Origin)> = traced.runs(0..6);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].0, 0..2);
        assert_eq!(runs[2].0, 4..6);
        assert_eq!(traced.origin_at(5).span.start, 9);
        traced.push("  ", origin(0));
        let mut trimmed = traced.clone();
        trimmed.trim();
        assert_eq!(trimmed.text, "abcdef");
    }
}
