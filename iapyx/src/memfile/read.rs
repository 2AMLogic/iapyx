//! The reader: the characters of the file and the addresses its words go
//! to (IEEE 1364-2005 §17.2.1; IEEE 1800-2017 §21.4).

use iapyx_value::{Bit, Vec4};

use super::{Base, Diagnostic, Load, Memory, Position, Problem, Severity};

/// What stands at the cursor of the file.
enum Item<'a> {
    /// An `@` and its digits: the address, when a memory can have it, and
    /// where the `@` stands.
    Address {
        digits: &'a str,
        value: Option<i64>,
        position: Position,
    },
    /// The digits of a word, and where the first stands.
    Word { digits: &'a str, position: Position },
    /// A character the format does not have, or an `@` no address follows.
    Bad(Diagnostic),
}

struct Scanner<'a> {
    text: &'a str,
    base: Base,
    at: usize,
    line: usize,
    column: usize,
}

fn report(
    position: Option<Position>,
    severity: Severity,
    problem: Problem,
    message: String,
) -> Diagnostic {
    Diagnostic {
        position,
        severity,
        problem,
        message,
    }
}

/// The bits a digit of the base carries.
const fn bits_per_digit(base: Base) -> u32 {
    match base {
        Base::Binary => 1,
        Base::Hex => 4,
    }
}

impl<'a> Scanner<'a> {
    fn new(text: &'a str, base: Base) -> Scanner<'a> {
        Scanner {
            text,
            base,
            at: 0,
            line: 1,
            column: 1,
        }
    }

    fn position(&self) -> Position {
        Position {
            line: self.line,
            column: self.column,
        }
    }

    /// The character at the cursor and the one after it.
    fn pair(&self) -> (Option<char>, Option<char>) {
        let mut chars = self.text[self.at..].chars();
        (chars.next(), chars.next())
    }

    fn bump(&mut self) {
        if let Some(c) = self.pair().0 {
            self.at += c.len_utf8();
            if c == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
    }

    fn digit(&self, c: char) -> bool {
        match self.base {
            Base::Binary => matches!(c, '0' | '1' | 'x' | 'X' | 'z' | 'Z' | '_'),
            Base::Hex => c.is_ascii_hexdigit() || matches!(c, 'x' | 'X' | 'z' | 'Z' | '_'),
        }
    }

    /// Skips white space and comments. `false` when the file ends inside a
    /// comment, which is reported.
    fn space(&mut self, diagnostics: &mut Vec<Diagnostic>) -> bool {
        loop {
            match self.pair() {
                (Some(' ' | '\t' | '\n' | '\r' | '\u{0C}'), _) => self.bump(),
                (Some('/'), Some('/')) => {
                    while !matches!(self.pair().0, None | Some('\n')) {
                        self.bump();
                    }
                }
                (Some('/'), Some('*')) => {
                    let open = self.position();
                    self.bump();
                    self.bump();
                    if !self.close_comment() {
                        diagnostics.push(report(
                            Some(open),
                            Severity::Warning,
                            Problem::OpenComment,
                            "the comment is not closed, so it ends with the file".to_owned(),
                        ));
                        return false;
                    }
                }
                _ => return true,
            }
        }
    }

    /// Consumes a block comment up to its `*/`, which the cursor then
    /// passes. `false` at the end of the file.
    fn close_comment(&mut self) -> bool {
        loop {
            match self.pair() {
                (None, _) => return false,
                (Some('*'), Some('/')) => break,
                _ => self.bump(),
            }
        }
        self.bump();
        self.bump();
        true
    }

    /// The next address, word or bad character, or `None` at the end of
    /// the file.
    fn next(&mut self, diagnostics: &mut Vec<Diagnostic>) -> Option<Item<'a>> {
        if !self.space(diagnostics) {
            return None;
        }
        let c = self.pair().0?;
        let position = self.position();
        if c == '@' {
            self.bump();
            let from = self.at;
            while self.pair().0.is_some_and(|c| c.is_ascii_hexdigit()) {
                self.bump();
            }
            let digits = &self.text[from..self.at];
            if digits.is_empty() || self.pair().0 == Some('_') {
                self.bump();
                return Some(Item::Bad(report(
                    Some(position),
                    Severity::Error,
                    Problem::NoAddress,
                    "`@` is not followed at once by a hexadecimal address".to_owned(),
                )));
            }
            let value = digits.chars().try_fold(0u128, |value, c| {
                value
                    .checked_mul(16)
                    .and_then(|value| value.checked_add(u128::from(c.to_digit(16)?)))
            });
            return Some(Item::Address {
                digits,
                value: value.and_then(|value| i64::try_from(value).ok()),
                position,
            });
        }
        if self.digit(c) {
            let from = self.at;
            while self.pair().0.is_some_and(|c| self.digit(c)) {
                self.bump();
            }
            return Some(Item::Word {
                digits: &self.text[from..self.at],
                position,
            });
        }
        self.bump();
        let name = match self.base {
            Base::Binary => "binary",
            Base::Hex => "hexadecimal",
        };
        Some(Item::Bad(report(
            Some(position),
            Severity::Error,
            Problem::NotADigit,
            format!("`{c}` is not a {name} digit, white space, a comment or `@`"),
        )))
    }
}

/// The bits of one digit, most significant first.
fn push_digit(base: Base, c: char, two_state: bool, bits: &mut Vec<Bit>) {
    let unknown = |bit: Bit| if two_state { Bit::Zero } else { bit };
    match base {
        Base::Binary => bits.push(match c {
            '0' => Bit::Zero,
            '1' => Bit::One,
            'x' | 'X' => unknown(Bit::X),
            _ => unknown(Bit::Z),
        }),
        Base::Hex => {
            let nibble = match c {
                '0'..='9' => c as u8 - b'0',
                'a'..='f' => c as u8 - b'a' + 10,
                'A'..='F' => c as u8 - b'A' + 10,
                _ => {
                    let bit = unknown(if c == 'x' || c == 'X' { Bit::X } else { Bit::Z });
                    bits.extend(std::iter::repeat_n(bit, 4));
                    return;
                }
            };
            bits.extend(
                (0..4)
                    .rev()
                    .map(|shift| Bit::from_bool(nibble >> shift & 1 == 1)),
            );
        }
    }
}

/// The value of a word at the width of an element, and whether the word had
/// more digits than the element takes: a shorter word is extended with
/// zeros, and the digits above the last the width fills are dropped. The
/// high bits of the last digit go too when the width ends inside it.
fn value(digits: &str, base: Base, width: u32, two_state: bool) -> (Vec4, bool) {
    let count = digits.chars().filter(|&c| c != '_').count();
    let takes = width.div_ceil(bits_per_digit(base)) as usize;
    let mut bits = Vec::with_capacity(count.min(takes) * 4);
    for c in digits
        .chars()
        .filter(|&c| c != '_')
        .skip(count.saturating_sub(takes))
    {
        push_digit(base, c, two_state, &mut bits);
    }
    bits.drain(..bits.len().saturating_sub(width as usize));
    if bits.len() < width as usize {
        let zeros = width as usize - bits.len();
        bits.splice(0..0, std::iter::repeat_n(Bit::Zero, zeros));
    }
    (Vec4::from_bits(&bits), count > takes)
}

/// Reads the text of a memory file as `$readmemb` or `$readmemh` reads it,
/// the base deciding which: the writes the task makes, in order, and one
/// diagnostic per broken rule (IEEE 1364-2005 §17.2.1; IEEE 1800-2017 §21.4).
///
/// The words go to the addresses from `start`, or from the lowest address of
/// the memory, up to `finish`, or to its highest address; a `start` above
/// `finish` loads downward, and an `@` address moves the next word without
/// changing the direction. The range of the call is the one an `@` address
/// has to lie in.
///
/// A warning leaves the words read where they are and a load that ran out of
/// file or room as it is; an error ends the load where it stands, the words
/// before it written:
///
/// - A word with more digits than the element takes keeps its low digits
///   (a warning; the standard gives no rule).
/// - A file with no `@` address and fewer words than the range has addresses
///   warns, and the addresses it does not reach keep their value.
/// - A word past the end of the range is not loaded, with a warning.
/// - A `/*` comment the file does not close ends with the file (a warning).
/// - An `@` address outside the range of the call, a character that is no
///   digit, white space or comment, and an `@` no hexadecimal address follows
///   are errors (IEEE 1800-2017 §21.4).
/// - A `start` or `finish` that is not one of the memory's addresses is an
///   error that keeps the whole file from loading.
pub fn read(
    text: &str,
    memory: &Memory,
    base: Base,
    start: Option<i64>,
    finish: Option<i64>,
) -> Load {
    let mut load = Load::default();
    let (low, high) = (memory.low(), memory.high());
    for (problem, which, address) in [
        (Problem::StartOutOfRange, "start", start),
        (Problem::FinishOutOfRange, "finish", finish),
    ] {
        if let Some(address) = address {
            if !(low..=high).contains(&address) {
                load.diagnostics.push(report(
                    None,
                    Severity::Error,
                    problem,
                    format!(
                        "the {which} address {address} is not one of the memory's, {low} to {high}"
                    ),
                ));
                return load;
            }
        }
    }
    let first = start.unwrap_or(low);
    let last = finish.unwrap_or(high);
    let down = first > last;
    let (floor, ceiling) = if down { (last, first) } else { (first, last) };
    let mut scanner = Scanner::new(text, base);
    // Where the next word goes; `None` once the range is full.
    let mut address = Some(first);
    let (mut words, mut addressed, mut ended) = (0usize, false, false);
    while let Some(item) = scanner.next(&mut load.diagnostics) {
        match item {
            Item::Address {
                digits,
                value,
                position,
            } => {
                addressed = true;
                match value {
                    Some(at) if (floor..=ceiling).contains(&at) => address = Some(at),
                    _ => {
                        load.diagnostics.push(report(
                            Some(position),
                            Severity::Error,
                            Problem::AddressOutOfRange,
                            format!("the address @{digits} is outside the range {first} to {last}"),
                        ));
                        ended = true;
                        break;
                    }
                }
            }
            Item::Word { digits, position } => {
                let Some(at) = address else {
                    load.diagnostics.push(report(
                        Some(position),
                        Severity::Warning,
                        Problem::TooManyWords,
                        format!("the range {first} to {last} is full; this word and the rest are not loaded"),
                    ));
                    ended = true;
                    break;
                };
                let (value, wide) = value(digits, base, memory.width, memory.two_state);
                if wide {
                    load.diagnostics.push(report(
                        Some(position),
                        Severity::Warning,
                        Problem::WideWord,
                        format!(
                            "the word has more digits than the {} bits of an element; the high digits are dropped",
                            memory.width
                        ),
                    ));
                }
                load.writes.push((at, value));
                words += 1;
                address = if at == last {
                    None
                } else {
                    Some(if down { at - 1 } else { at + 1 })
                };
            }
            Item::Bad(diagnostic) => {
                load.diagnostics.push(diagnostic);
                ended = true;
                break;
            }
        }
    }
    if !ended && !addressed {
        let room = i128::from(ceiling) - i128::from(floor) + 1;
        if (words as u128) < room as u128 {
            load.diagnostics.push(report(
                Some(scanner.position()),
                Severity::Warning,
                Problem::TooFewWords,
                format!(
                    "the file has {words} words for the {room} addresses of the range {first} to {last}; the rest keep their value"
                ),
            ));
        }
    }
    load
}
