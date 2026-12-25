//! Byte-level scanning of Verilog text: the shapes every file, macro
//! definition and macro argument is cut into.

use std::ops::Range;

/// A character that can start a simple identifier (IEEE 1364-2005 §2.7.1).
pub fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

/// A character that can continue a simple identifier.
pub fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// Whitespace other than a line break.
pub fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0b | 0x0c | b'\r')
}

pub fn is_space_or_newline(byte: u8) -> bool {
    is_space(byte) || byte == b'\n'
}

/// The length of the identifier at the start of `text`.
pub fn identifier_len(text: &str) -> usize {
    text.bytes().take_while(|&byte| is_ident_char(byte)).count()
}

/// The length of the horizontal whitespace at the start of `text`.
pub fn space_len(text: &str) -> usize {
    text.bytes().take_while(|&byte| is_space(byte)).count()
}

/// The run of whitespace of every kind at the start of `text`.
pub fn blank_len(text: &str) -> usize {
    text.bytes()
        .take_while(|&byte| is_space_or_newline(byte))
        .count()
}

/// The run of text up to the first character the preprocessor reads itself:
/// a backtick, a string, or the start of a comment.
pub fn plain_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'`' || byte == b'"' {
            break;
        }
        if byte == b'/' && matches!(bytes.get(index + 1), Some(b'/') | Some(b'*')) {
            break;
        }
        index += 1;
    }
    index
}

/// The rest of an escaped identifier at the start of `text`: up to the white
/// space that ends it (IEEE 1800-2023 §5.6.1) or to a backtick, which the
/// preprocessor reads. Whatever the identifier holds, no string and no
/// comment starts in it.
pub fn escaped_len(text: &str) -> usize {
    text.bytes()
        .take_while(|&byte| byte != b'`' && !is_space_or_newline(byte))
        .count()
}

/// The run of source text at the start of `text`, as `plain_len` measures it,
/// except that an escaped identifier runs on to its white space over a quote
/// and the start of a comment: a keyword spelled inside one is part of its
/// name. `escaped` says the run starts inside one.
pub fn source_len(text: &str, escaped: bool) -> usize {
    if escaped {
        return escaped_len(text);
    }
    let plain = plain_len(text);
    let open = text[..plain]
        .rsplit_once('\\')
        .is_some_and(|(_, after)| !after.bytes().any(is_space_or_newline));
    plain + if open { escaped_len(&text[plain..]) } else { 0 }
}

/// The comment at the start of `text`, if one starts there: `None` for none,
/// `Some((length, terminated))`. An unterminated block comment runs to the
/// end of the text.
pub fn comment_len(text: &str) -> Option<(usize, bool)> {
    let bytes = text.as_bytes();
    match (bytes.first(), bytes.get(1)) {
        (Some(b'/'), Some(b'/')) => {
            let end = text.find('\n').unwrap_or(text.len());
            Some((end, true))
        }
        (Some(b'/'), Some(b'*')) => match text[2..].find("*/") {
            Some(offset) => Some((offset + 4, true)),
            None => Some((text.len(), false)),
        },
        _ => None,
    }
}

/// The block comment at the start of `text` when it is not closed on its own
/// line: `None` for no block comment or for one that closes before the line
/// ends, otherwise its length and whether it closes at all. A directive is
/// read to the end of its line (IEEE 1364-2005 §19), so its arguments end at
/// the first line break inside such a comment, while the comment is still a
/// comment up to its `*/`.
pub fn block_comment_past_line(text: &str) -> Option<(usize, bool)> {
    if !text.starts_with("/*") {
        return None;
    }
    let (length, terminated) = comment_len(text).expect("a block comment");
    let line = text.find('\n').unwrap_or(text.len());
    (!(terminated && length <= line)).then_some((length, terminated))
}

/// The string literal at the start of `text`, which begins with `"`: its
/// length, and whether a closing quote ends it before the line ends.
pub fn string_len(text: &str) -> (usize, bool) {
    let bytes = text.as_bytes();
    let mut index = 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\n' => return (index, false),
            b'\\' => index += continuation_len(&text[index..]).unwrap_or(2),
            b'"' => return (index + 1, true),
            _ => index += 1,
        }
    }
    (bytes.len(), false)
}

/// A backslash ending a line: the length of the continuation, if one starts
/// at the start of `text`.
pub fn continuation_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    match (bytes.first(), bytes.get(1), bytes.get(2)) {
        (Some(b'\\'), Some(b'\r'), Some(b'\n')) => Some(3),
        (Some(b'\\'), Some(b'\n'), _) => Some(2),
        _ => None,
    }
}

/// A number literal at the start of a text (IEEE 1364-2005 §2.5): how far
/// it extends, and the boundaries its value is read from.
pub(crate) struct NumberSpan {
    /// The end of the width digits, which is 0 when the literal has none.
    pub(crate) width_end: usize,
    /// The end of the literal.
    pub(crate) end: usize,
    /// What follows the width digits.
    pub(crate) kind: NumberKind,
}

/// How a number literal continues after its width digits.
pub(crate) enum NumberKind {
    /// A decimal integer, or a real number when `real` is set.
    Plain { real: bool },
    /// A based literal such as `8'shFF`: its base, whether an `s` marks it
    /// signed, and the range of its digits.
    Based {
        signed: bool,
        base: u32,
        digits: Range<usize>,
    },
    /// A `'` that no radix letter follows: the literal ends after the `'`
    /// and its `s`, and has no value.
    BadRadix,
}

/// The number literal at the start of `text`, which begins with a digit or
/// a `'`: its width digits, then a based literal's `'`, optional `s`, radix
/// letter and digits, or a real number's fraction and exponent.
pub(crate) fn number_span(text: &str) -> NumberSpan {
    let bytes = text.as_bytes();
    let mut pos = 0;
    while matches!(bytes.get(pos), Some(b) if b.is_ascii_digit() || *b == b'_') {
        pos += 1;
    }
    let width_end = pos;
    let kind = if bytes.get(pos) == Some(&b'\'') {
        pos += 1;
        let signed = matches!(bytes.get(pos), Some(b's') | Some(b'S'));
        if signed {
            pos += 1;
        }
        let radix = match bytes.get(pos) {
            Some(b'd') | Some(b'D') => 10,
            Some(b'b') | Some(b'B') => 2,
            Some(b'o') | Some(b'O') => 8,
            Some(b'h') | Some(b'H') => 16,
            _ => {
                return NumberSpan {
                    width_end,
                    end: pos,
                    kind: NumberKind::BadRadix,
                }
            }
        };
        pos += 1;
        let digits_start = pos;
        while matches!(bytes.get(pos), Some(b) if b.is_ascii_alphanumeric() || *b == b'_' || *b == b'?')
        {
            pos += 1;
        }
        NumberKind::Based {
            signed,
            base: radix,
            digits: digits_start..pos,
        }
    } else {
        let mut real = false;
        if bytes.get(pos) == Some(&b'.') && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit) {
            real = true;
            pos += 1;
            while matches!(bytes.get(pos), Some(b) if b.is_ascii_digit() || *b == b'_') {
                pos += 1;
            }
        }
        if matches!(bytes.get(pos), Some(b'e') | Some(b'E')) {
            real = true;
            pos += 1;
            if matches!(bytes.get(pos), Some(b'+') | Some(b'-')) {
                pos += 1;
            }
            while matches!(bytes.get(pos), Some(b) if b.is_ascii_digit()) {
                pos += 1;
            }
        }
        NumberKind::Plain { real }
    };
    NumberSpan {
        width_end,
        end: pos,
        kind,
    }
}

pub fn count_newlines(text: &str) -> u32 {
    text.bytes().filter(|&byte| byte == b'\n').count() as u32
}

/// A reader over one text, tracking the line breaks it consumes so the
/// caller can put them back.
pub struct Cursor<'a> {
    pub text: &'a str,
    pub pos: usize,
    /// Line breaks consumed inside comments and continuations.
    pub lines: u32,
    /// Where the first block comment it skipped that never closes starts.
    pub unclosed: Option<usize>,
}

impl<'a> Cursor<'a> {
    pub fn new(text: &'a str, pos: usize) -> Self {
        Cursor {
            text,
            pos,
            lines: 0,
            unclosed: None,
        }
    }

    pub fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    pub fn peek_at(&self, ahead: usize) -> Option<u8> {
        self.text.as_bytes().get(self.pos + ahead).copied()
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    /// At a line break, the end of the text, or a block comment that is not
    /// closed on this line: a directive ends at any of them.
    pub fn at_line_end(&self) -> bool {
        matches!(self.peek(), None | Some(b'\n')) || self.comment_past_line().is_some()
    }

    /// The block comment at the cursor when it is not closed on its line, as
    /// `block_comment_past_line`. Safe at any byte offset, which is where
    /// `to_line_end` stops on its way through a multi-byte character.
    fn comment_past_line(&self) -> Option<(usize, bool)> {
        if !matches!((self.peek(), self.peek_at(1)), (Some(b'/'), Some(b'*'))) {
            return None;
        }
        block_comment_past_line(&self.text[self.pos..])
    }

    pub fn starts_with(&self, prefix: &str) -> bool {
        self.text[self.pos..].starts_with(prefix)
    }

    pub fn bump(&mut self) -> Option<u8> {
        let byte = self.peek();
        if byte.is_some() {
            self.pos += 1;
        }
        byte
    }

    pub fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    pub fn eat_str(&mut self, token: &str) -> bool {
        if self.starts_with(token) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }

    /// Skips horizontal whitespace.
    pub fn skip_space(&mut self) {
        self.pos += space_len(&self.text[self.pos..]);
    }

    /// Skips whitespace, comments and line continuations, stopping before a
    /// line break or a block comment that is not closed on this line.
    pub fn skip_blank(&mut self) {
        self.skip_blank_if(|rest| block_comment_past_line(rest).is_none());
    }

    /// Skips whitespace, comments and line continuations, stopping before a
    /// line break: a block comment is skipped whole, whatever lines it
    /// spans, as the text of a `define and a macro use read one.
    pub fn skip_blank_whole_comments(&mut self) {
        self.skip_blank_if(|_| true);
    }

    fn skip_blank_if(&mut self, comment_skipped: impl Fn(&str) -> bool) {
        loop {
            let rest = &self.text[self.pos..];
            if rest.starts_with('\n') {
                return;
            }
            if let Some(length) = continuation_len(rest) {
                self.pos += length;
                self.lines += 1;
            } else if rest.starts_with("//") || rest.starts_with("/*") {
                if !comment_skipped(rest) {
                    return;
                }
                let (length, terminated) = comment_len(rest).expect("a comment");
                if !terminated {
                    self.unclosed.get_or_insert(self.pos);
                }
                self.lines += count_newlines(&rest[..length]);
                self.pos += length;
            } else if rest.starts_with([' ', '\t', '\r', '\u{0b}', '\u{0c}']) {
                self.pos += 1;
            } else {
                return;
            }
        }
    }

    /// Skips the comment at the cursor, counting its line breaks, and
    /// remembers a block comment that never closes.
    pub fn skip_comment(&mut self) {
        let rest = &self.text[self.pos..];
        let (length, terminated) = comment_len(rest).expect("a comment");
        if !terminated {
            self.unclosed.get_or_insert(self.pos);
        }
        self.lines += count_newlines(&rest[..length]);
        self.pos += length;
    }

    /// Skips the block comment at the cursor when it is not closed on its
    /// line, counting its line breaks and remembering one that never
    /// closes. Returns whether the comment is closed, and so true when no
    /// such comment stands here.
    pub fn skip_comment_past_line(&mut self) -> bool {
        let Some((length, terminated)) = self.comment_past_line() else {
            return true;
        };
        if !terminated {
            self.unclosed.get_or_insert(self.pos);
        }
        self.lines += count_newlines(&self.text[self.pos..self.pos + length]);
        self.pos += length;
        terminated
    }

    /// Skips whitespace of every kind, comments and continuations.
    pub fn skip_blank_lines(&mut self) {
        loop {
            self.skip_blank_whole_comments();
            if self.eat(b'\n') {
                self.lines += 1;
            } else {
                return;
            }
        }
    }

    pub fn identifier(&mut self) -> Option<&'a str> {
        let rest = &self.text[self.pos..];
        if !rest
            .as_bytes()
            .first()
            .is_some_and(|&byte| is_ident_start(byte))
        {
            return None;
        }
        let length = identifier_len(rest);
        self.pos += length;
        Some(&rest[..length])
    }

    /// A run of decimal digits and underscores.
    pub fn number(&mut self) -> Option<&'a str> {
        let rest = &self.text[self.pos..];
        let length = rest
            .bytes()
            .take_while(|&byte| byte.is_ascii_digit() || byte == b'_')
            .count();
        if length == 0
            || !rest
                .as_bytes()
                .first()
                .is_some_and(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        self.pos += length;
        Some(&rest[..length])
    }

    /// A string literal that closes on its line, without its quotes.
    pub fn string(&mut self) -> Option<&'a str> {
        let rest = &self.text[self.pos..];
        if rest.as_bytes().first() != Some(&b'"') {
            return None;
        }
        let (length, true) = string_len(rest) else {
            return None;
        };
        self.pos += length;
        Some(&rest[1..length - 1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_and_strings_are_measured() {
        assert_eq!(comment_len("// x\ny"), Some((4, true)));
        assert_eq!(comment_len("/* x */ y"), Some((7, true)));
        assert_eq!(comment_len("/* x"), Some((4, false)));
        assert_eq!(comment_len("/ x"), None);
        assert_eq!(string_len("\"a\\\"b\" c"), (6, true));
        assert_eq!(string_len("\"a\n"), (2, false));
        assert_eq!(continuation_len("\\\r\nx"), Some(3));
        assert_eq!(continuation_len("\\nx"), None);
    }

    #[test]
    fn plain_runs_stop_where_the_preprocessor_reads() {
        assert_eq!(plain_len("wire [7:0] x; // c"), 14);
        assert_eq!(plain_len("a`b"), 1);
        assert_eq!(plain_len("a\"b\""), 1);
        assert_eq!(plain_len("a/b"), 3);
    }

    #[test]
    fn an_escaped_identifier_runs_to_the_next_white_space() {
        assert_eq!(escaped_len("x`FOO y"), 1);
        assert_eq!(escaped_len("a//b ;"), 4);
        assert_eq!(source_len("wire [7:0] x; // c", false), 14);
        assert_eq!(source_len("wire \\a//b ; endmodule\n", false), 10);
        assert_eq!(source_len("wire \\a\"module ;", false), 14);
        assert_eq!(source_len("wire \\x.module ;", false), 16);
        assert_eq!(source_len("a \\b ; endmodule", false), 16);
        assert_eq!(source_len("a \\b // c", false), 5);
        assert_eq!(source_len("a \\b\"s\" // c", false), 7);
        assert_eq!(source_len("\\", false), 1);
        assert_eq!(source_len("\"a b\" ;", true), 2);
        assert_eq!(source_len("x`FOO y", true), 1);
    }

    #[test]
    fn the_cursor_skips_blank_text_but_not_line_breaks() {
        let mut cursor = Cursor::new("  /* a */ b // c\nx", 0);
        cursor.skip_blank();
        assert_eq!(cursor.peek(), Some(b'b'));
        cursor.bump();
        cursor.skip_blank();
        assert!(cursor.at_line_end());
        assert_eq!(cursor.lines, 0);
        let mut cursor = Cursor::new("a \\\n b", 1);
        cursor.skip_blank();
        assert_eq!(cursor.pos, 5);
        assert_eq!(cursor.lines, 1);
    }

    #[test]
    fn a_block_comment_that_runs_past_the_line_ends_the_line_for_a_directive() {
        assert_eq!(block_comment_past_line("/* a */ b"), None);
        assert_eq!(block_comment_past_line("// a\n"), None);
        assert_eq!(block_comment_past_line("b /* a\n"), None);
        assert_eq!(block_comment_past_line("/* a\nb */ c"), Some((9, true)));
        assert_eq!(block_comment_past_line("/* a\n"), Some((5, false)));

        let mut cursor = Cursor::new("  /* a\n   b */ c // d\ne", 0);
        cursor.skip_blank();
        assert_eq!(cursor.pos, 2);
        assert!(cursor.at_line_end());
        assert!(cursor.skip_comment_past_line());
        assert_eq!(cursor.peek(), Some(b' '));
        assert_eq!(cursor.lines, 1);
        assert!(!cursor.at_line_end());
        assert_eq!(cursor.unclosed, None);

        let mut cursor = Cursor::new("  /* a", 0);
        cursor.skip_blank();
        assert!(cursor.at_line_end());
        assert!(!cursor.skip_comment_past_line());
        assert!(cursor.at_end());

        let mut cursor = Cursor::new("  /* a\n   b */ c", 0);
        cursor.skip_blank_whole_comments();
        assert_eq!(cursor.peek(), Some(b'c'));
        assert_eq!(cursor.lines, 1);
        let mut cursor = Cursor::new("  /* a", 0);
        cursor.skip_blank_whole_comments();
        assert!(cursor.at_end());
        assert_eq!(cursor.unclosed, Some(2));

        let mut cursor = Cursor::new("/* a\nb */ x", 0);
        cursor.skip_comment();
        assert_eq!(cursor.peek(), Some(b' '));
        assert_eq!(cursor.lines, 1);
        let mut cursor = Cursor::new("/* a", 0);
        cursor.skip_comment();
        assert_eq!(cursor.unclosed, Some(0));

        let mut cursor = Cursor::new("wire \u{3c0} /* a\nb */ x;\n", 0);
        while !cursor.at_line_end() {
            cursor.pos += 1;
        }
        assert!(cursor.starts_with("/*"), "{}", &cursor.text[cursor.pos..]);
    }
}
