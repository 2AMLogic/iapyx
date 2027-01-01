//! The lexer: source text to tokens and trivia (IEEE 1364-2005 clause 2,
//! and the lexical conventions IEEE 1800 adds in its clause 5).
//!
//! Every byte of the text becomes exactly one token, so lexing is lossless.
//! White space, comments and compiler directives are trivia tokens: the
//! parser keeps them in the tree and skips them. A based number is lexed as
//! up to three tokens, its size, its base and its digits, because the
//! standard lets white space stand between them (§2.5.1).
//!
//! The language decides which words are keywords: [`lex`] reads a text as
//! Verilog-2005, where the words IEEE 1800 reserves are identifiers, and
//! [`lex_in`] reads it as SystemVerilog, where they are keywords and the
//! time literal, the apostrophe, `::`, `++` and `--` are tokens. In
//! SystemVerilog, `` `begin_keywords "1364-2001" `` and `` `end_keywords ``
//! switch the keyword set for a stretch of the text (§22.14).

use alloc::vec::Vec;

use crate::syntax_kind::SyntaxKind::{self, *};
use crate::text::TextRange;
use crate::Language;

/// One token as the lexer produces it: a kind and the range it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawToken {
    pub kind: SyntaxKind,
    pub range: TextRange,
}

/// A lexical error: the range it covers and what is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LexError {
    pub range: TextRange,
    pub message: &'static str,
}

/// What lexing one text produces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lexed {
    pub tokens: Vec<RawToken>,
    pub errors: Vec<LexError>,
}

/// Splits `source` into tokens, trivia included, read as Verilog-2005.
pub fn lex(source: &str) -> Lexed {
    lex_in(source, Language::Verilog2005)
}

/// Splits `source` into tokens, trivia included, read in `language`.
pub fn lex_in(source: &str, language: Language) -> Lexed {
    let mut lexer = Lexer {
        source,
        bytes: source.as_bytes(),
        pos: 0,
        language,
        keywords: Vec::new(),
        tokens: Vec::new(),
        errors: Vec::new(),
    };
    lexer.run();
    Lexed {
        tokens: lexer.tokens,
        errors: lexer.errors,
    }
}

struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    language: Language,
    /// The keyword sets opened by `` `begin_keywords `` and not yet closed
    /// (§22.14), the innermost last.
    keywords: Vec<Language>,
    tokens: Vec<RawToken>,
    errors: Vec<LexError>,
}

fn is_digit(byte: u8) -> bool {
    byte.is_ascii_digit()
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

fn is_value_char(byte: u8, base: u8) -> bool {
    match base.to_ascii_lowercase() {
        b'b' => matches!(byte, b'0' | b'1' | b'x' | b'X' | b'z' | b'Z' | b'?' | b'_'),
        b'o' => {
            byte.is_ascii_digit() && byte <= b'7'
                || matches!(byte, b'x' | b'X' | b'z' | b'Z' | b'?' | b'_')
        }
        b'h' => byte.is_ascii_hexdigit() || matches!(byte, b'x' | b'X' | b'z' | b'Z' | b'?' | b'_'),
        _ => is_digit(byte) || matches!(byte, b'_' | b'x' | b'X' | b'z' | b'Z' | b'?'),
    }
}

impl<'a> Lexer<'a> {
    fn run(&mut self) {
        while self.pos < self.bytes.len() {
            let start = self.pos;
            self.token();
            debug_assert!(self.pos > start, "lexer made no progress");
        }
    }

    fn peek(&self) -> u8 {
        self.bytes[self.pos]
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn starts_with(&self, text: &[u8]) -> bool {
        self.bytes[self.pos..].starts_with(text)
    }

    fn push(&mut self, kind: SyntaxKind, start: usize) {
        self.tokens.push(RawToken {
            kind,
            range: TextRange::at(start, self.pos - start),
        });
    }

    fn error(&mut self, start: usize, message: &'static str) {
        self.errors.push(LexError {
            range: TextRange::at(start, self.pos - start),
            message,
        });
    }

    fn token(&mut self) {
        let start = self.pos;
        let byte = self.peek();
        match byte {
            b' ' | b'\t' | b'\x0b' | b'\x0c' | b'\r' => self.whitespace(),
            b'\n' => {
                self.pos += 1;
                self.push(NEWLINE, start);
            }
            b'/' if self.starts_with(b"//") => self.line_comment(),
            b'/' if self.starts_with(b"/*") => self.block_comment(),
            b'/' => self.punct(),
            b'"' => self.string(),
            b'\\' if matches!(self.peek_at(1), Some(b'\n' | b'\r')) => self.continuation(),
            b'\\' => self.escaped_ident(),
            b'`' => self.backtick(),
            b'$' => self.dollar(),
            b'\'' => self.base(),
            b'0'..=b'9' => self.number(),
            byte if is_ident_start(byte) => self.ident(),
            _ => self.punct(),
        }
    }

    fn whitespace(&mut self) {
        let start = self.pos;
        while matches!(
            self.bytes.get(self.pos),
            Some(b' ' | b'\t' | b'\x0b' | b'\x0c' | b'\r')
        ) {
            self.pos += 1;
        }
        self.push(WHITESPACE, start);
        self.value_after_base(start);
    }

    /// A based number whose digits stand apart from its base (§2.5.1): the
    /// white space before the digits has just been read, and the digits
    /// follow if the base admits them.
    fn value_after_base(&mut self, whitespace_start: usize) {
        let Some(base) = self.open_base(whitespace_start) else {
            return;
        };
        let start = self.pos;
        while matches!(self.bytes.get(self.pos), Some(&byte) if is_value_char(byte, base)) {
            self.pos += 1;
        }
        if self.pos > start {
            self.push(BASED_DIGITS, start);
        }
    }

    /// The base of a based number that ended just before the white space
    /// that starts at `whitespace_start`, when no digits followed it.
    fn open_base(&self, whitespace_start: usize) -> Option<u8> {
        let before = self.tokens.last()?;
        if before.kind != WHITESPACE || before.range.start.as_usize() != whitespace_start {
            return None;
        }
        let base_token = self.tokens.get(self.tokens.len().checked_sub(2)?)?;
        if base_token.kind != BASE {
            return None;
        }
        Some(self.bytes[base_token.range.end.as_usize() - 1])
    }

    fn continuation(&mut self) {
        let start = self.pos;
        self.pos += 1;
        if self.peek_at(0) == Some(b'\r') && self.peek_at(1) == Some(b'\n') {
            self.pos += 2;
        } else {
            self.pos += 1;
        }
        self.push(WHITESPACE, start);
    }

    fn escaped_ident(&mut self) {
        let start = self.pos;
        self.pos += 1;
        while let Some(&byte) = self.bytes.get(self.pos) {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c') {
                break;
            }
            self.pos += 1;
        }
        self.push(ESCAPED_IDENT, start);
    }

    fn line_comment(&mut self) {
        let start = self.pos;
        while let Some(&byte) = self.bytes.get(self.pos) {
            if byte == b'\n' {
                break;
            }
            self.pos += 1;
        }
        self.push(COMMENT, start);
    }

    fn block_comment(&mut self) {
        let start = self.pos;
        self.pos += 2;
        loop {
            if self.starts_with(b"*/") {
                self.pos += 2;
                self.push(COMMENT, start);
                return;
            }
            match self.bytes.get(self.pos) {
                Some(_) => self.pos += 1,
                None => {
                    self.push(COMMENT, start);
                    self.error(start, "unterminated block comment");
                    return;
                }
            }
        }
    }

    fn string(&mut self) {
        let start = self.pos;
        self.pos += 1;
        loop {
            match self.bytes.get(self.pos) {
                None | Some(b'\n') => {
                    self.push(STRING, start);
                    self.error(start, "unterminated string literal");
                    return;
                }
                Some(b'\\') if self.peek_at(1) == Some(b'\r') && self.peek_at(2) == Some(b'\n') => {
                    self.pos += 3;
                }
                Some(b'\\') => {
                    // A backslash can be the last byte of the file.
                    self.pos = (self.pos + 2).min(self.bytes.len());
                }
                Some(b'"') => {
                    self.pos += 1;
                    self.push(STRING, start);
                    return;
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    fn dollar(&mut self) {
        let start = self.pos;
        self.pos += 1;
        if self
            .bytes
            .get(self.pos)
            .is_some_and(|&byte| is_ident_char(byte))
        {
            while matches!(self.bytes.get(self.pos), Some(&byte) if is_ident_char(byte)) {
                self.pos += 1;
            }
            self.push(SYSTEM_IDENT, start);
        } else {
            self.push(DOLLAR, start);
        }
    }

    fn backtick(&mut self) {
        let start = self.pos;
        self.pos += 1;
        if !self
            .bytes
            .get(self.pos)
            .is_some_and(|&byte| is_ident_start(byte))
        {
            self.push(TICK, start);
            return;
        }
        while matches!(self.bytes.get(self.pos), Some(&byte) if is_ident_char(byte)) {
            self.pos += 1;
        }
        let name = &self.source[start + 1..self.pos];
        // A fixed number of operands ends the directive even when another
        // token follows on the same line (IEEE 1364 §19, IEEE 1800 §22).
        match name {
            "resetall"
            | "celldefine"
            | "endcelldefine"
            | "nounconnected_drive"
            | "delay_mode_path"
            | "delay_mode_unit"
            | "delay_mode_zero"
            | "delay_mode_distributed"
            | "else"
            | "endif"
            | "undefineall" => {}
            "end_keywords" => {
                self.keywords.pop();
            }
            "begin_keywords" => self.begin_keywords(),
            "default_nettype" | "unconnected_drive" => self.directive_word(),
            "default_decay_time" => {
                if !self.directive_number() {
                    self.directive_word();
                }
            }
            "default_trireg_strength" => {
                self.directive_number();
            }
            "timescale" => self.timescale(),
            "define" | "include" | "ifdef" | "ifndef" | "elsif" | "undef" | "line" | "pragma" => {
                self.directive_line(name == "define");
            }
            _ => {
                self.push(MACRO_CALL, start);
                return;
            }
        }
        self.push(DIRECTIVE, start);
    }

    /// The keyword set a `` `begin_keywords "standard" `` directive opens
    /// (§22.14): the keywords of IEEE 1364 for a 1364 standard, of IEEE
    /// 1800 for any other. The keywords of 1364-2005 stand for every
    /// generation of 1364 the directive may name.
    fn begin_keywords(&mut self) {
        let Some(quote) = self.operand_start() else {
            return;
        };
        let Some(version) = self.source[quote..].strip_prefix('"') else {
            return;
        };
        let Some((standard, _)) = version.split_once('"') else {
            return;
        };
        if standard.contains('\n') {
            return;
        }
        self.pos = quote + standard.len() + 2;
        if self.language.is_systemverilog() {
            self.keywords.push(if standard.trim().starts_with("1364") {
                Language::Verilog2005
            } else {
                Language::SystemVerilog
            });
        }
    }

    /// The keyword set in effect: the language of the text, or the one the
    /// innermost `` `begin_keywords `` opened.
    fn keyword_language(&self) -> Language {
        self.keywords.last().copied().unwrap_or(self.language)
    }

    /// The rest of a directive's line, with the line continuations a
    /// `define` body may carry (§19.3.1).
    fn directive_line(&mut self, continued: bool) {
        while let Some(&byte) = self.bytes.get(self.pos) {
            match byte {
                b'\n' => return,
                b'\\' if continued && self.peek_at(1) == Some(b'\n') => self.pos += 2,
                b'\\'
                    if continued
                        && self.peek_at(1) == Some(b'\r')
                        && self.peek_at(2) == Some(b'\n') =>
                {
                    self.pos += 3
                }
                // Outside a `define` body a block comment ends the directive's
                // arguments: the comment is lexed on its own as trivia (so it
                // may span lines and an unterminated one is reported) and the
                // text after its `*/` is source, not part of the directive.
                b'/' if !continued && self.peek_at(1) == Some(b'*') => return,
                // In a `define` body a comment is replaced by a space and the
                // body goes on after it, so the token covers the whole comment.
                b'/' if self.peek_at(1) == Some(b'*') => {
                    let start = self.pos;
                    self.pos += 2;
                    while !self.starts_with(b"*/") && self.pos < self.bytes.len() {
                        self.pos += 1;
                    }
                    if self.starts_with(b"*/") {
                        self.pos += 2;
                    } else {
                        self.error(start, "unterminated block comment");
                    }
                }
                _ => self.pos += 1,
            }
        }
    }

    /// White space and single-line block comments before an operand belong
    /// to the directive (§3.2) only if the operand follows. Leave a trailing
    /// comment to the ordinary lexer, including an unterminated one.
    fn operand_start(&self) -> Option<usize> {
        let mut pos = self.pos;
        loop {
            match self.bytes.get(pos)? {
                b'\n' => return None,
                byte if byte.is_ascii_whitespace() || *byte == 0x0b => pos += 1,
                b'/' if self.bytes.get(pos + 1) == Some(&b'/') => return None,
                b'/' if self.bytes.get(pos + 1) == Some(&b'*') => {
                    let (comment, _) = self.source[pos + 2..].split_once("*/")?;
                    if comment.contains('\n') {
                        return None;
                    }
                    pos += comment.len() + 4;
                }
                _ => return Some(pos),
            }
        }
    }

    fn directive_word(&mut self) {
        let Some(start) = self.operand_start() else {
            return;
        };
        if !is_ident_start(self.bytes[start]) {
            return;
        }
        self.pos = start + 1;
        while matches!(self.bytes.get(self.pos), Some(&byte) if is_ident_char(byte)) {
            self.pos += 1;
        }
    }

    fn directive_number(&mut self) -> bool {
        let Some(start) = self.operand_start() else {
            return false;
        };
        if !is_digit(self.bytes[start]) {
            return false;
        }
        self.pos = start + 1;
        while matches!(self.bytes.get(self.pos), Some(&byte) if is_digit(byte) || byte == b'_') {
            self.pos += 1;
        }
        true
    }

    /// Magnitude and unit, slash, magnitude and precision unit. The
    /// preprocessor checks the values and their relative precision.
    fn timescale(&mut self) {
        if !self.directive_number() {
            return;
        }
        self.directive_word();
        if let Some(slash) = self.operand_start().filter(|&at| self.bytes[at] == b'/') {
            self.pos = slash + 1;
            if self.directive_number() {
                self.directive_word();
            }
        }
    }

    fn base(&mut self) {
        let start = self.pos;
        if matches!(
            self.peek_at(1),
            Some(b'0' | b'1' | b'x' | b'X' | b'z' | b'Z')
        ) && !self
            .bytes
            .get(self.pos + 2)
            .is_some_and(|&byte| is_ident_char(byte))
        {
            self.pos += 2;
            self.push(UNBASED, start);
            return;
        }
        let signed = matches!(self.peek_at(1), Some(b's' | b'S'));
        let base = self.peek_at(if signed { 2 } else { 1 });
        match base {
            Some(b'd' | b'D' | b'b' | b'B' | b'o' | b'O' | b'h' | b'H') => {
                self.pos += if signed { 3 } else { 2 };
                self.push(BASE, start);
                let digits = self.pos;
                while matches!(self.bytes.get(self.pos), Some(&byte) if is_value_char(byte, base.unwrap_or(b'd')))
                {
                    self.pos += 1;
                }
                if self.pos > digits {
                    self.push(BASED_DIGITS, digits);
                }
            }
            _ if self.language.is_systemverilog() => {
                self.pos += 1;
                self.push(APOSTROPHE, start);
            }
            _ => {
                self.pos += 1;
                self.push(UNKNOWN, start);
                self.error(start, "expected a number base after `'`");
            }
        }
    }

    fn number(&mut self) {
        let start = self.pos;
        while matches!(self.bytes.get(self.pos), Some(&byte) if is_digit(byte) || byte == b'_') {
            self.pos += 1;
        }
        let real = match (self.bytes.get(self.pos), self.bytes.get(self.pos + 1)) {
            (Some(b'.'), Some(byte)) if is_digit(*byte) => true,
            (Some(b'e' | b'E'), Some(byte)) if is_digit(*byte) => true,
            (Some(b'e' | b'E'), Some(b'+' | b'-')) => {
                matches!(self.bytes.get(self.pos + 2), Some(byte) if is_digit(*byte))
            }
            _ => false,
        };
        let mut exponent = false;
        if real {
            if self.bytes.get(self.pos) == Some(&b'.') {
                self.pos += 1;
                while matches!(self.bytes.get(self.pos), Some(&byte) if is_digit(byte) || byte == b'_')
                {
                    self.pos += 1;
                }
            }
            if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
                exponent = true;
                self.pos += 1;
                if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                while matches!(self.bytes.get(self.pos), Some(&byte) if is_digit(byte) || byte == b'_')
                {
                    self.pos += 1;
                }
            }
            self.push(REAL_NUMBER, start);
        } else {
            self.push(INT_NUMBER, start);
        }
        // A time literal (IEEE 1800 §5.8) is a number and its unit, which
        // stands directly after it: `1ns`, `2.1ms`. The number is an integer
        // or a fixed-point number (IEEE 1800-2017 A.8.4), so after an
        // exponent the letters are a name: `#1e3ns = 1;` waits `1e3` and
        // assigns to `ns`.
        if self.language.is_systemverilog() && !exponent {
            if let Some(len) = self.time_unit() {
                let unit = self.pos;
                self.pos += len;
                self.push(TIME_UNIT, unit);
            }
        }
    }

    /// The length of the time unit at the position, when a unit stands
    /// there and no identifier continues it: `1ns` is a time literal and
    /// `1step` is a number and a name.
    fn time_unit(&self) -> Option<usize> {
        const UNITS: [&[u8]; 6] = [b"fs", b"ps", b"ns", b"us", b"ms", b"s"];
        UNITS
            .iter()
            .copied()
            .find(|unit| {
                self.starts_with(unit)
                    && !self
                        .bytes
                        .get(self.pos + unit.len())
                        .is_some_and(|&byte| is_ident_char(byte))
            })
            .map(|unit| unit.len())
    }

    fn ident(&mut self) {
        let start = self.pos;
        self.pos += 1;
        while matches!(self.bytes.get(self.pos), Some(&byte) if is_ident_char(byte)) {
            self.pos += 1;
        }
        let text = &self.source[start..self.pos];
        let kind = SyntaxKind::from_keyword_in(text, self.keyword_language()).unwrap_or(IDENT);
        self.push(kind, start);
    }

    fn punct(&mut self) {
        use SyntaxKind::*;
        let start = self.pos;
        let byte = self.peek();
        let (kind, len): (SyntaxKind, usize) = match byte {
            b'(' => (LPAREN, 1),
            b')' => (RPAREN, 1),
            b'{' => (LBRACE, 1),
            b'}' => (RBRACE, 1),
            b'[' => (LBRACKET, 1),
            b']' => (RBRACKET, 1),
            b';' => (SEMI, 1),
            b':' if self.language.is_systemverilog() && self.peek_at(1) == Some(b':') => {
                (COLON2, 2)
            }
            b':' => (COLON, 1),
            b',' => (COMMA, 1),
            b'.' => (DOT, 1),
            b'?' => (QUESTION, 1),
            b'@' => (AT, 1),
            b'#' => (HASH, 1),
            b'/' if self.peek_at(1) == Some(b'=') => (SLASH_EQ, 2),
            b'/' => (SLASH, 1),
            b'%' if self.peek_at(1) == Some(b'=') => (PERCENT_EQ, 2),
            b'%' => (PERCENT, 1),
            b'+' if self.peek_at(1) == Some(b':') => (PLUS_COLON, 2),
            b'+' if self.language.is_systemverilog() && self.peek_at(1) == Some(b'+') => (PLUS2, 2),
            b'+' if self.starts_with(b"+=>") => (PLUS, 1),
            b'+' if self.peek_at(1) == Some(b'=') => (PLUS_EQ, 2),
            b'+' => (PLUS, 1),
            b'-' if self.peek_at(1) == Some(b':') => (DASH_COLON, 2),
            b'-' if self.peek_at(1) == Some(b'>') => (ARROW, 2),
            b'-' if self.starts_with(b"-=>") => (DASH, 1),
            b'-' if self.language.is_systemverilog() && self.peek_at(1) == Some(b'-') => (DASH2, 2),
            b'-' if self.peek_at(1) == Some(b'=') => (DASH_EQ, 2),
            b'-' => (DASH, 1),
            b'*' if self.peek_at(1) == Some(b'*') => (POW, 2),
            b'*' if self.peek_at(1) == Some(b'>') => (STAR_GT, 2),
            b'*' if self.peek_at(1) == Some(b'=') => (STAR_EQ, 2),
            b'*' => (STAR, 1),
            b'=' if self.peek_at(1) == Some(b'>') => (EQ_GT, 2),
            b'=' if self.starts_with(b"==?") => (EQ_QUESTION, 3),
            b'=' if self.starts_with(b"===") => (EQ3, 3),
            b'=' if self.starts_with(b"==") => (EQ2, 2),
            b'=' => (EQ, 1),
            b'!' if self.starts_with(b"!=?") => (NE_QUESTION, 3),
            b'!' if self.starts_with(b"!==") => (NE3, 3),
            b'!' if self.starts_with(b"!=") => (NE, 2),
            b'!' => (BANG, 1),
            b'<' if self.language.is_systemverilog() && self.starts_with(b"<->") => (EQUIV, 3),
            b'<' if self.starts_with(b"<<<=") => (ASHL_EQ, 4),
            b'<' if self.starts_with(b"<<=") => (SHL_EQ, 3),
            b'<' if self.starts_with(b"<<<") => (ASHL, 3),
            b'<' if self.starts_with(b"<<") => (SHL, 2),
            b'<' if self.peek_at(1) == Some(b'=') => (LE, 2),
            b'<' => (LT, 1),
            b'>' if self.starts_with(b">>>=") => (ASHR_EQ, 4),
            b'>' if self.starts_with(b">>=") => (SHR_EQ, 3),
            b'>' if self.starts_with(b">>>") => (ASHR, 3),
            b'>' if self.starts_with(b">>") => (SHR, 2),
            b'>' if self.peek_at(1) == Some(b'=') => (GE, 2),
            b'>' => (GT, 1),
            b'&' if self.starts_with(b"&&&") => (AND3, 3),
            b'&' if self.peek_at(1) == Some(b'&') => (AND2, 2),
            b'&' if self.peek_at(1) == Some(b'=') => (AMP_EQ, 2),
            b'&' => (AMP, 1),
            b'|' if self.peek_at(1) == Some(b'|') => (OR2, 2),
            b'|' if self.peek_at(1) == Some(b'=') => (PIPE_EQ, 2),
            b'|' => (PIPE, 1),
            b'^' if self.peek_at(1) == Some(b'~') => (CARET_TILDE, 2),
            b'^' if self.peek_at(1) == Some(b'=') => (CARET_EQ, 2),
            b'^' => (CARET, 1),
            b'~' if self.peek_at(1) == Some(b'&') => (TILDE_AMP, 2),
            b'~' if self.peek_at(1) == Some(b'|') => (TILDE_PIPE, 2),
            b'~' if self.peek_at(1) == Some(b'^') => (TILDE_CARET, 2),
            b'~' => (TILDE, 1),
            _ => {
                self.pos += char_len(self.source, self.pos);
                self.push(UNKNOWN, start);
                self.error(start, "a character no token starts with");
                return;
            }
        };
        self.pos += len;
        self.push(kind, start);
    }
}

/// The length in bytes of the character at `pos`, at least one.
fn char_len(source: &str, pos: usize) -> usize {
    source[pos..].chars().next().map_or(1, char::len_utf8)
}
