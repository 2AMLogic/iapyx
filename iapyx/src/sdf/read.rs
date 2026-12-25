//! A recursive-descent reader over characters: what a token is depends on
//! where it stands (an identifier, a number, a condition).

use super::*;

/// Parentheses and unary operators of one condition nest at most this deep.
const MAX_NESTING: usize = 128;

const SECTION_DELAY: &[&str] = &["PATHPULSE", "PATHPULSEPERCENT", "ABSOLUTE", "INCREMENT"];
const DEFINITIONS: &[&str] = &[
    "IOPATH",
    "COND",
    "CONDELSE",
    "PORT",
    "INTERCONNECT",
    "DEVICE",
    "NETDELAY",
];
const CHECKS: &[&str] = &[
    "SETUP",
    "HOLD",
    "SETUPHOLD",
    "RECOVERY",
    "REMOVAL",
    "RECREM",
    "SKEW",
    "WIDTH",
    "PERIOD",
    "NOCHANGE",
];
const CELL_PARTS: &[&str] = &[
    "CELLTYPE",
    "INSTANCE",
    "DELAY",
    "TIMINGCHECK",
    "TIMINGENV",
    "LABEL",
];
const HEADER: [&str; 11] = [
    "SDFVERSION",
    "DESIGN",
    "DATE",
    "VENDOR",
    "PROGRAM",
    "VERSION",
    "DIVIDER",
    "VOLTAGE",
    "PROCESS",
    "TEMPERATURE",
    "TIMESCALE",
];

/// The list being read. A keyword of an enclosing list inside it means a
/// closing parenthesis is missing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    File,
    Cell,
    Delay,
    Definitions,
    Checks,
    /// The definitions of a `LABEL` list, which start with a name of the
    /// file's choosing and not with a keyword.
    Labels,
}

impl Level {
    fn encloses(self, keyword: &str) -> bool {
        let cell = keyword == "CELL";
        let part = CELL_PARTS.contains(&keyword);
        match self {
            Level::File => false,
            Level::Cell => cell,
            Level::Delay | Level::Checks => cell || part,
            Level::Definitions | Level::Labels => cell || part || SECTION_DELAY.contains(&keyword),
        }
    }
}

/// Whether `keyword` starts an entry or a section, where a skip must stop.
fn starts_entry(keyword: &str) -> bool {
    keyword == "CELL"
        || HEADER.contains(&keyword)
        || CELL_PARTS.contains(&keyword)
        || SECTION_DELAY.contains(&keyword)
        || DEFINITIONS.contains(&keyword)
        || CHECKS.contains(&keyword)
}

/// The failure of one entry.
struct Error {
    position: Position,
    message: String,
}

type Parse<T> = Result<T, Error>;

#[derive(Clone, Copy)]
struct Cursor {
    offset: usize,
    line: usize,
    column: usize,
}

impl Cursor {
    fn position(self) -> Position {
        Position {
            line: self.line,
            column: self.column,
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: Cursor,
    /// The end of the last thing consumed, where a missing `)` belongs.
    last: Cursor,
    divider: u8,
    scale: u32,
    diagnostics: Vec<Diagnostic>,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Reads the text of an SDF file. The tables hold every entry that could be
/// read; each one that could not has a diagnostic.
pub fn read(text: &str) -> (SdfFile, Vec<Diagnostic>) {
    let start = Cursor {
        offset: 0,
        line: 1,
        column: 1,
    };
    let mut reader = Reader {
        text,
        at: start,
        last: start,
        divider: b'.',
        scale: Timescale::default().exponent(),
        diagnostics: Vec::new(),
    };
    let file = reader.file();
    (file, reader.diagnostics)
}

impl<'a> Reader<'a> {
    // Characters.

    fn peek(&self) -> Option<u8> {
        self.peek_at(0)
    }

    fn peek_at(&self, ahead: usize) -> Option<u8> {
        self.text.as_bytes().get(self.at.offset + ahead).copied()
    }

    fn bump(&mut self) {
        if let Some(byte) = self.peek() {
            self.at.offset += 1;
            if byte == b'\n' {
                self.at.line += 1;
                self.at.column = 1;
            } else if byte & 0xC0 != 0x80 {
                self.at.column += 1;
            }
        }
    }

    /// Consumes `byte` if it is next, and records it as significant.
    fn eat(&mut self, byte: u8) -> bool {
        self.space();
        if self.peek() == Some(byte) {
            self.bump();
            self.last = self.at;
            true
        } else {
            false
        }
    }

    /// Skips white space and comments.
    fn space(&mut self) {
        loop {
            match (self.peek(), self.peek_at(1)) {
                (Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0C), _) => self.bump(),
                (Some(b'/'), Some(b'/')) => {
                    while !matches!(self.peek(), None | Some(b'\n')) {
                        self.bump();
                    }
                }
                (Some(b'/'), Some(b'*')) => {
                    let open = self.at.position();
                    self.bump();
                    self.bump();
                    loop {
                        match (self.peek(), self.peek_at(1)) {
                            (None, _) => {
                                self.report(open, "comment is not closed");
                                return;
                            }
                            (Some(b'*'), Some(b'/')) => break,
                            _ => self.bump(),
                        }
                    }
                    self.bump();
                    self.bump();
                }
                _ => return,
            }
        }
    }

    /// The run of letters, digits and `_` at the cursor.
    fn word(&mut self) -> &'a str {
        let start = self.at.offset;
        while self.peek().is_some_and(is_word) {
            self.bump();
        }
        if self.at.offset > start {
            self.last = self.at;
        }
        &self.text[start..self.at.offset]
    }

    /// The upper-cased keyword of the `(` at the cursor, without consuming.
    fn keyword_ahead(&mut self) -> String {
        let (at, last, count) = (self.at, self.last, self.diagnostics.len());
        let mut keyword = String::new();
        if self.eat(b'(') {
            self.space();
            keyword = self.word().to_ascii_uppercase();
        }
        (self.at, self.last) = (at, last);
        self.diagnostics.truncate(count);
        keyword
    }

    // Diagnostics and recovery.

    fn report(&mut self, position: Position, message: impl Into<String>) {
        let diagnostic = Diagnostic {
            position,
            message: message.into(),
        };
        // A comment that never closes is met again by every look ahead.
        if self.diagnostics.last() != Some(&diagnostic) {
            self.diagnostics.push(diagnostic);
        }
    }

    /// The failure of the entry being read, at the cursor. Where the file or
    /// another entry starts there, the fault is at the end of what was read.
    fn error<T>(&mut self, message: impl Into<String>) -> Parse<T> {
        self.space();
        let cut_short = self.peek().is_none()
            || (self.peek() == Some(b'(') && {
                let keyword = self.keyword_ahead();
                starts_entry(&keyword)
            });
        let at = if cut_short { self.last } else { self.at };
        Err(Error {
            position: at.position(),
            message: message.into(),
        })
    }

    /// Consumes the `)` that ends an entry opened at `open`.
    fn close(&mut self, what: &str, open: Position) -> Parse<()> {
        if self.eat(b')') {
            return Ok(());
        }
        let missing = self.peek().is_none()
            || (self.peek() == Some(b'(') && {
                let keyword = self.keyword_ahead();
                starts_entry(&keyword)
            });
        let message = format!("missing `)` to close {what} opened at line {}", open.line);
        if missing {
            // The entry itself is complete, so it is kept.
            let position = self.last.position();
            self.report(position, message);
            Ok(())
        } else {
            self.error(format!("expected `)` to close {what}"))
        }
    }

    /// Skips the rest of a construct whose `(` is at `open`: to the matching
    /// `)`, or to where an entry that cannot be part of it starts. `inner`
    /// is the number of entries of any kind it may hold.
    fn skip(&mut self, open: Cursor, mut inner: usize, level: Level, only_cells: bool) {
        (self.at, self.last) = (open, open);
        let mut depth = 0usize;
        loop {
            self.space();
            match self.peek() {
                None => return,
                Some(b'(') => {
                    if depth > 0 {
                        let keyword = self.keyword_ahead();
                        let stops = if only_cells {
                            keyword == "CELL"
                        } else {
                            // A timing check nests `COND` around a port.
                            starts_entry(&keyword) && !(keyword == "COND" && level == Level::Checks)
                        };
                        if stops {
                            match inner.checked_sub(1) {
                                Some(left) if keyword != "CELL" => inner = left,
                                _ => return,
                            }
                        }
                    }
                    depth += 1;
                    self.eat(b'(');
                }
                Some(b')') => {
                    self.eat(b')');
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return;
                    }
                }
                Some(b'"') => {
                    self.bump();
                    while !matches!(self.peek(), None | Some(b'"' | b'\n')) {
                        self.bump();
                    }
                    if self.peek() == Some(b'"') {
                        self.bump();
                    }
                    self.last = self.at;
                }
                Some(byte) => {
                    self.bump();
                    if byte == b'\\' {
                        self.bump();
                    }
                    self.last = self.at;
                }
            }
        }
    }

    /// Reads entries up to the `)` of the enclosing construct. `entry` is
    /// called with the cursor after the keyword.
    fn list(
        &mut self,
        what: &str,
        open: Position,
        level: Level,
        mut entry: impl FnMut(&mut Self, &str, Position) -> Parse<()>,
    ) {
        loop {
            self.space();
            let start = self.at;
            match self.peek() {
                Some(b')') => {
                    self.eat(b')');
                    return;
                }
                Some(b'(') => {}
                None => {
                    let message =
                        format!("missing `)` to close {what} opened at line {}", open.line);
                    self.report(self.last.position(), message);
                    return;
                }
                Some(_) => {
                    self.report(start.position(), format!("expected an entry in {what}"));
                    while !matches!(self.peek(), None | Some(b'(' | b')')) {
                        self.bump();
                        self.space();
                    }
                    self.last = self.at;
                    continue;
                }
            }
            let keyword = self.keyword_ahead();
            // A label may be spelt like a keyword; its value tells them apart.
            if level.encloses(&keyword) && !(level == Level::Labels && self.label_ahead()) {
                let message = format!("missing `)` to close {what} opened at line {}", open.line);
                self.report(self.last.position(), message);
                return;
            }
            self.eat(b'(');
            self.space();
            if level != Level::Labels {
                self.word();
            }
            let failed = entry(self, &keyword, start.position());
            if let Err(error) = failed {
                self.report(error.position, error.message);
                let inner = match keyword.as_str() {
                    "COND" | "CONDELSE" => 1,
                    _ => 0,
                };
                let known = level == Level::Labels || starts_entry(&keyword);
                self.skip(start, inner, level, !known);
            }
        }
    }

    // Words of the format.

    fn quoted(&mut self) -> Parse<String> {
        self.space();
        if self.peek() != Some(b'"') {
            return self.error("expected a quoted string");
        }
        self.bump();
        let start = self.at.offset;
        while !matches!(self.peek(), None | Some(b'"' | b'\n')) {
            self.bump();
        }
        if self.peek() != Some(b'"') {
            return self.error("string is not closed");
        }
        let text = self.text[start..self.at.offset].to_string();
        self.eat(b'"');
        Ok(text)
    }

    /// A number as `digits * 10^exponent`.
    fn number(&mut self) -> Parse<(i128, i64)> {
        self.space();
        let start = self.at;
        let negative = self.peek() == Some(b'-');
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.bump();
        }
        let mut digits: i128 = 0;
        let mut exponent: i64 = 0;
        // Zeros not yet multiplied in, so that trailing ones cost nothing.
        let mut zeros: i64 = 0;
        let mut count = 0usize;
        let mut fraction = false;
        let mut too_long = false;
        loop {
            match self.peek() {
                Some(byte @ b'0'..=b'9') => {
                    count += 1;
                    if fraction {
                        exponent -= 1;
                    }
                    if byte == b'0' {
                        zeros += 1;
                    } else {
                        if digits != 0 {
                            for _ in 0..=zeros.min(40) {
                                match digits.checked_mul(10) {
                                    Some(more) => digits = more,
                                    None => too_long = true,
                                }
                            }
                        }
                        digits = digits.saturating_add(i128::from(byte - b'0'));
                        zeros = 0;
                    }
                }
                Some(b'.') if !fraction => fraction = true,
                _ => break,
            }
            self.bump();
        }
        let mut bad = count == 0;
        if !bad && matches!(self.peek(), Some(b'e' | b'E')) {
            self.bump();
            let down = self.peek() == Some(b'-');
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.bump();
            }
            let mut power: i64 = 0;
            bad = !self.peek().is_some_and(|b| b.is_ascii_digit());
            while let Some(byte @ b'0'..=b'9') = self.peek() {
                power = (power * 10 + i64::from(byte - b'0')).min(1_000_000);
                self.bump();
            }
            exponent += if down { -power } else { power };
        }
        if bad || self.peek().is_some_and(|b| is_word(b) || b == b'.') {
            (self.at, self.last) = (start, start);
            return self.error("expected a number");
        }
        self.last = self.at;
        if too_long {
            (self.at, self.last) = (start, start);
            return self.error("number has too many digits");
        }
        if digits == 0 {
            return Ok((0, 0));
        }
        Ok((if negative { -digits } else { digits }, exponent + zeros))
    }

    /// A number times `10^scale`, exactly.
    fn scaled(&mut self, scale: u32) -> Parse<i64> {
        self.space();
        let start = self.at.position();
        let (digits, exponent) = self.number()?;
        let exponent = exponent.saturating_add(i64::from(scale));
        let fail = |message: &str| {
            Err(Error {
                position: start,
                message: message.to_string(),
            })
        };
        if digits == 0 {
            return Ok(0);
        }
        // The digits end in no zero, so a negative power is never exact.
        if exponent < 0 {
            return fail("value has more decimal places than can be held exactly");
        }
        u32::try_from(exponent)
            .ok()
            .and_then(|power| 10i128.checked_pow(power))
            .and_then(|factor| digits.checked_mul(factor))
            .and_then(|value| i64::try_from(value).ok())
            .map_or_else(|| fail("value does not fit"), Ok)
    }

    /// The inside of a `value` or `rvalue`, after its `(`.
    fn value_body(&mut self, scale: u32, signed: bool) -> Parse<Value> {
        self.space();
        if self.peek() == Some(b')') {
            return Ok(Value::Empty);
        }
        let mut members = [None; 3];
        let mut colons = 0;
        loop {
            self.space();
            if !matches!(self.peek(), Some(b':' | b')')) {
                let start = self.at.position();
                let value = self.scaled(scale)?;
                if value < 0 && !signed {
                    return Err(Error {
                        position: start,
                        message: "value must not be negative".to_string(),
                    });
                }
                members[colons] = Some(value);
            }
            if colons < 2 && self.eat(b':') {
                colons += 1;
            } else {
                break;
            }
        }
        match (colons, members) {
            (0, [Some(value), ..]) => Ok(Value::Single(value)),
            (2, members) if members.iter().any(Option::is_some) => Ok(Value::Triple(members)),
            _ => self.error("expected a number or a `min:typ:max` triple"),
        }
    }

    fn value(&mut self, scale: u32, signed: bool) -> Parse<Value> {
        if !self.eat(b'(') {
            return self.error("expected `(` to open a value");
        }
        let value = self.value_body(scale, signed)?;
        if !self.eat(b')') {
            return self.error("expected `)` to close a value");
        }
        Ok(value)
    }

    fn limit(&mut self) -> Parse<Value> {
        self.value(self.scale, false)
    }

    fn signed_limit(&mut self) -> Parse<Value> {
        self.value(self.scale, true)
    }

    fn delay_value(&mut self) -> Parse<DelayValue> {
        if !self.eat(b'(') {
            return self.error("expected `(` to open a delay value");
        }
        self.space();
        if self.peek() != Some(b'(') {
            let value = self.value_body(self.scale, true)?;
            if !self.eat(b')') {
                return self.error("expected `)` to close a delay value");
            }
            return Ok(DelayValue::Delay(value));
        }
        let delay = self.signed_limit()?;
        let reject = self.signed_limit()?;
        self.space();
        let result = if self.peek() == Some(b'(') {
            DelayValue::RejectError(delay, reject, self.signed_limit()?)
        } else {
            DelayValue::Pulse(delay, reject)
        };
        if !self.eat(b')') {
            return self.error("expected `)` to close a delay value");
        }
        Ok(result)
    }

    /// Whether a `(` that is not the start of another entry comes next.
    fn value_follows(&mut self) -> bool {
        self.space();
        self.peek() == Some(b'(') && !starts_entry(&self.keyword_ahead())
    }

    /// Whether a `(` that can only open a delay value comes next.
    fn value_opens(&mut self) -> bool {
        let (at, last, count) = (self.at, self.last, self.diagnostics.len());
        self.space();
        let opens = self.eat(b'(') && {
            self.space();
            matches!(
                self.peek(),
                Some(b'0'..=b'9' | b'+' | b'-' | b'.' | b':' | b'(' | b')')
            )
        };
        (self.at, self.last) = (at, last);
        self.diagnostics.truncate(count);
        opens
    }

    /// Whether the `(` at the cursor opens a `LABEL` definition: a name and
    /// then a value.
    fn label_ahead(&mut self) -> bool {
        let (at, last, count) = (self.at, self.last, self.diagnostics.len());
        let label = self.eat(b'(') && {
            self.space();
            self.label_name().is_ok() && self.value_opens()
        };
        (self.at, self.last) = (at, last);
        self.diagnostics.truncate(count);
        label
    }

    fn delay_values(&mut self) -> Parse<Vec<DelayValue>> {
        self.values_while(|reader| reader.value_follows() && reader.keyword_ahead() != "RETAIN")
    }

    /// One to twelve delay values, as long as `more` says another comes.
    fn values_while(&mut self, more: fn(&mut Self) -> bool) -> Parse<Vec<DelayValue>> {
        let mut values = Vec::new();
        while more(self) {
            if values.len() == 12 {
                return self.error("more than twelve delay values");
            }
            values.push(self.delay_value()?);
        }
        if values.is_empty() {
            return self.error("expected a delay value");
        }
        Ok(values)
    }

    /// The name of a `LABEL` definition: one identifier, without a divider or
    /// a bit specification. IEEE P1497 §3.2.5 lets `$` stand unescaped.
    fn label_name(&mut self) -> Parse<String> {
        let name = self.identifier(|byte| is_word(byte) || byte == b'$')?;
        self.last = self.at;
        match self.peek() {
            None | Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0C | b'(' | b')') => Ok(name),
            Some(b'/') if matches!(self.peek_at(1), Some(b'/' | b'*')) => Ok(name),
            _ => self.error("character in a label name must be escaped with `\\`"),
        }
    }

    /// A run of `plain` and escaped characters, with the escapes removed.
    fn identifier(&mut self, plain: fn(u8) -> bool) -> Parse<String> {
        let mut name = String::new();
        loop {
            match self.peek() {
                Some(byte) if plain(byte) => name.push(char::from(byte)),
                Some(b'\\') => {
                    self.bump();
                    match self.peek() {
                        Some(byte) if byte.is_ascii_graphic() => name.push(char::from(byte)),
                        _ => return self.error("`\\` must be followed by a printing character"),
                    }
                }
                _ => break,
            }
            self.bump();
        }
        if name.is_empty() {
            return self.error("expected an identifier");
        }
        Ok(name)
    }

    /// One identifier of a path, with an optional bit specification.
    fn segment(&mut self) -> Parse<Segment> {
        let name = self.identifier(is_word)?;
        let mut select = None;
        if self.peek() == Some(b'[') {
            self.bump();
            let first = self.index()?;
            select = Some(if self.peek() == Some(b':') {
                self.bump();
                Select::Range(first, self.index()?)
            } else {
                Select::Bit(first)
            });
            if self.peek() != Some(b']') {
                return self.error("expected `]`");
            }
            self.bump();
        }
        self.last = self.at;
        Ok(Segment { name, select })
    }

    fn index(&mut self) -> Parse<u64> {
        if self.peek() == Some(b'+') {
            self.bump();
        }
        let digits = self.word();
        digits
            .parse()
            .or_else(|_| self.error("expected a bit number"))
    }

    fn path(&mut self) -> Parse<Path> {
        self.space();
        let mut segments = vec![self.segment()?];
        while self.peek() == Some(self.divider)
            && !(self.divider == b'/' && matches!(self.peek_at(1), Some(b'/' | b'*')))
        {
            self.bump();
            segments.push(self.segment()?);
        }
        match self.peek() {
            None | Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0C | b'(' | b')') => Ok(Path(segments)),
            Some(b'/') if matches!(self.peek_at(1), Some(b'/' | b'*')) => Ok(Path(segments)),
            _ => self.error("character in an identifier must be escaped with `\\`"),
        }
    }

    fn port_spec(&mut self) -> Parse<PortSpec> {
        if !self.eat(b'(') {
            let port = self.path()?;
            return Ok(PortSpec { edge: None, port });
        }
        self.space();
        let start = self.at;
        let word = self.word();
        let Some(&(_, edge)) = Edge::ALL
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(word))
        else {
            self.at = start;
            return self.error("expected an edge identifier");
        };
        let port = self.path()?;
        if !self.eat(b')') {
            return self.error("expected `)` after the port of an edge");
        }
        Ok(PortSpec {
            edge: Some(edge),
            port,
        })
    }

    // Conditions.

    /// The optional label and the expression of a condition.
    fn condition(&mut self) -> Parse<Condition> {
        self.space();
        let label = match self.peek() {
            Some(b'"') => Some(self.quoted()?),
            _ => None,
        };
        self.space();
        let start = self.at.offset;
        self.expression(0)?;
        Ok(Condition {
            label,
            text: self.text[start..self.last.offset].to_string(),
        })
    }

    fn expression(&mut self, depth: usize) -> Parse<()> {
        if depth > MAX_NESTING {
            return self.error("condition is nested too deeply");
        }
        self.operand(depth)?;
        while self.binary_operator() {
            self.operand(depth)?;
        }
        if self.eat(b'?') {
            self.expression(depth + 1)?;
            if !self.eat(b':') {
                return self.error("expected `:` of a conditional expression");
            }
            self.expression(depth + 1)?;
        }
        Ok(())
    }

    fn binary_operator(&mut self) -> bool {
        // Longer operators come before their prefixes.
        const OPERATORS: [&str; 22] = [
            "===", "!==", "==", "!=", "&&", "||", "<=", ">=", "<<", ">>", "^~", "~^", "+", "-",
            "*", "/", "%", "<", ">", "&", "|", "^",
        ];
        self.space();
        let rest = &self.text.as_bytes()[self.at.offset..];
        match OPERATORS.iter().find(|op| rest.starts_with(op.as_bytes())) {
            Some(op) => {
                for _ in 0..op.len() {
                    self.bump();
                }
                self.last = self.at;
                true
            }
            None => false,
        }
    }

    /// Consumes the count of `{count {..}}`.
    fn multiplier(&mut self) -> bool {
        self.space();
        let (at, last) = (self.at, self.last);
        let count = self.word();
        self.space();
        if count.starts_with(|c: char| c.is_ascii_digit()) && self.peek() == Some(b'{') {
            return true;
        }
        (self.at, self.last) = (at, last);
        false
    }

    fn operand(&mut self, depth: usize) -> Parse<()> {
        if depth > MAX_NESTING {
            return self.error("condition is nested too deeply");
        }
        self.space();
        match self.peek() {
            Some(b'(') => {
                // `(IOPATH` ends a condition; it is never part of one.
                if self.keyword_ahead() == "IOPATH" {
                    return self.error("expected a condition");
                }
                self.eat(b'(');
                self.expression(depth + 1)?;
                if !self.eat(b')') {
                    return self.error("expected `)` in a condition");
                }
                Ok(())
            }
            Some(b'{') => {
                self.eat(b'{');
                loop {
                    if !self.multiplier() {
                        self.expression(depth + 1)?;
                    }
                    self.space();
                    // `{n {a, b}}` replicates a concatenation.
                    if self.peek() == Some(b'{') {
                        self.operand(depth + 1)?;
                    }
                    if !self.eat(b',') {
                        break;
                    }
                }
                if !self.eat(b'}') {
                    return self.error("expected `}` in a condition");
                }
                Ok(())
            }
            Some(b'+' | b'-' | b'!' | b'~' | b'&' | b'|' | b'^') => {
                let first = self.peek();
                self.bump();
                // `~&`, `~|`, `~^` and `^~`.
                if matches!(
                    (first, self.peek()),
                    (Some(b'~'), Some(b'&' | b'|' | b'^')) | (Some(b'^'), Some(b'~'))
                ) {
                    self.bump();
                }
                self.last = self.at;
                self.operand(depth + 1)
            }
            // `1'b0`, `'B1`, `0` and `1`.
            Some(b'0'..=b'9' | b'\'') => {
                let size = self.word();
                if self.peek() != Some(b'\'') {
                    return match size {
                        "0" | "1" => Ok(()),
                        _ => self.error("expected a scalar constant"),
                    };
                }
                self.bump();
                let value = self.word();
                if matches!(size, "" | "1") && matches!(value, "b0" | "b1" | "B0" | "B1") {
                    Ok(())
                } else {
                    self.error("expected a scalar constant")
                }
            }
            Some(byte) if is_word(byte) || byte == b'\\' => {
                self.segment()?;
                Ok(())
            }
            _ => self.error("expected a condition"),
        }
    }

    // The file.

    fn file(&mut self) -> SdfFile {
        let mut file = SdfFile::default();
        self.space();
        let open = self.at.position();
        if !(self.eat(b'(') && {
            self.space();
            self.word().eq_ignore_ascii_case("DELAYFILE")
        }) {
            self.report(open, "expected `(DELAYFILE`");
            return file;
        }
        // A bad `DIVIDER` or `TIMESCALE` leaves names or values unknown.
        let mut unusable = false;
        let mut seen_cell = false;
        let mut next_header = 0;
        loop {
            self.list("DELAYFILE", open, Level::File, |reader, keyword, at| {
                if keyword == "CELL" {
                    seen_cell = true;
                    if let Some(cell) = reader.cell(at)? {
                        file.cells.push(cell);
                    }
                    return Ok(());
                }
                let Some(index) = HEADER.iter().position(|name| *name == keyword) else {
                    return reader.error(format!("unknown keyword `{keyword}` in DELAYFILE"));
                };
                if seen_cell {
                    return reader.error(format!("{keyword} must precede the first CELL"));
                }
                if index < next_header {
                    reader.report(at, format!("{keyword} is repeated or out of order"));
                }
                next_header = next_header.max(index + 1);
                let result = reader.header(&mut file.header, keyword, at);
                if result.is_err() && matches!(keyword, "DIVIDER" | "TIMESCALE") {
                    unusable = true;
                }
                result
            });
            self.space();
            if self.peek().is_none() {
                break;
            }
            // Most often one `)` too many: go on with what follows.
            let position = self.at.position();
            self.report(position, "text after the end of DELAYFILE");
            while !matches!(self.peek(), None | Some(b'(')) {
                self.bump();
                self.space();
            }
            if self.peek().is_none() {
                break;
            }
        }
        if file.header.sdf_version.is_none() {
            self.report(open, "no SDFVERSION entry");
        }
        if !seen_cell {
            self.report(open, "DELAYFILE has no CELL");
        }
        if unusable {
            self.report(
                open,
                "no CELL is kept: the DIVIDER or TIMESCALE entry could not be read",
            );
            file.cells.clear();
        }
        file
    }

    fn header(&mut self, header: &mut Header, keyword: &str, open: Position) -> Parse<()> {
        match keyword {
            "SDFVERSION" => header.sdf_version = Some(self.quoted()?),
            "DESIGN" => header.design = Some(self.quoted()?),
            "DATE" => header.date = Some(self.quoted()?),
            "VENDOR" => header.vendor = Some(self.quoted()?),
            "PROGRAM" => header.program = Some(self.quoted()?),
            "VERSION" => header.program_version = Some(self.quoted()?),
            "PROCESS" => header.process = Some(self.quoted()?),
            "VOLTAGE" => header.voltage = Some(self.header_numbers()?),
            "TEMPERATURE" => header.temperature = Some(self.header_numbers()?),
            "DIVIDER" => {
                self.space();
                match self.peek() {
                    Some(byte @ (b'.' | b'/')) => {
                        self.bump();
                        self.last = self.at;
                        self.divider = byte;
                        header.divider = Some(char::from(byte));
                    }
                    _ => return self.error("DIVIDER must be `.` or `/`"),
                }
            }
            _ => {
                self.space();
                let start = self.at;
                while self.peek().is_some_and(|b| is_word(b) || b == b'.') {
                    self.bump();
                }
                let number = &self.text[start.offset..self.at.offset];
                let split = number
                    .find(|c: char| c.is_ascii_alphabetic())
                    .unwrap_or(number.len());
                let (number, mut unit) = number.split_at(split);
                self.last = self.at;
                if unit.is_empty() {
                    self.space();
                    unit = self.word();
                }
                let magnitude = match number {
                    "1" | "1.0" => Some(1),
                    "10" | "10.0" => Some(10),
                    "100" | "100.0" => Some(100),
                    _ => None,
                };
                let unit = match unit.to_ascii_lowercase().as_str() {
                    "us" => Some(TimeUnit::Us),
                    "ns" => Some(TimeUnit::Ns),
                    "ps" => Some(TimeUnit::Ps),
                    _ => None,
                };
                let (Some(magnitude), Some(unit)) = (magnitude, unit) else {
                    self.at = start;
                    return self.error("TIMESCALE must be 1, 10 or 100 of us, ns or ps");
                };
                let timescale = Timescale { magnitude, unit };
                self.scale = timescale.exponent();
                header.timescale = Some(timescale);
            }
        }
        self.close(keyword, open)
    }

    /// A number or a triple that is not in parentheses, as written.
    fn header_numbers(&mut self) -> Parse<String> {
        let mut text = String::new();
        let mut colons = 0;
        let mut numbers = 0;
        loop {
            self.space();
            if !matches!(self.peek(), None | Some(b':' | b')' | b'(')) {
                let start = self.at.offset;
                self.number()?;
                text.push_str(&self.text[start..self.at.offset]);
                numbers += 1;
            }
            if colons < 2 && self.eat(b':') {
                text.push(':');
                colons += 1;
            } else {
                break;
            }
        }
        if numbers == 0 || colons == 1 {
            return self.error("expected a number or a triple");
        }
        Ok(text)
    }

    fn cell(&mut self, open: Position) -> Parse<Option<Cell>> {
        let mut cell_type = None;
        let mut instance = None;
        // Set by a second or unreadable CELLTYPE or INSTANCE: applying the
        // one that was read would be a guess.
        let mut ambiguous = false;
        let mut delays = Vec::new();
        let mut checks = Vec::new();
        let mut labels = Vec::new();
        self.list("CELL", open, Level::Cell, |reader, keyword, at| {
            match keyword {
                "CELLTYPE" => {
                    if cell_type.is_some() {
                        ambiguous = true;
                        return reader.error("CELL has a second CELLTYPE");
                    }
                    let name = reader.quoted()?;
                    reader.close("CELLTYPE", at)?;
                    cell_type = Some(name);
                    Ok(())
                }
                "INSTANCE" => {
                    if instance.is_some() {
                        ambiguous = true;
                        return reader.error("CELL has a second INSTANCE");
                    }
                    reader.space();
                    let found = match reader.peek() {
                        Some(b')') => Instance::Here,
                        Some(b'*') => {
                            reader.eat(b'*');
                            Instance::Wildcard
                        }
                        Some(b'(') | None => Instance::Here,
                        Some(_) => Instance::Path(reader.path()?),
                    };
                    reader.close("INSTANCE", at)?;
                    instance = Some(found);
                    Ok(())
                }
                "DELAY" => {
                    reader.list("DELAY", at, Level::Delay, |reader, keyword, at| {
                        reader.delay_type(&mut delays, keyword, at)
                    });
                    Ok(())
                }
                "TIMINGCHECK" => {
                    reader.list("TIMINGCHECK", at, Level::Checks, |reader, keyword, at| {
                        let kind = reader.check(keyword)?;
                        reader.close(keyword, at)?;
                        checks.push(TimingCheck { position: at, kind });
                        Ok(())
                    });
                    Ok(())
                }
                "LABEL" => {
                    reader.list("LABEL", at, Level::Delay, |reader, keyword, at| {
                        reader.label_type(&mut labels, keyword, at)
                    });
                    Ok(())
                }
                // Constraints for forward annotation, skipped whole.
                "TIMINGENV" => {
                    let mut depth = 1usize;
                    while depth > 0 {
                        reader.space();
                        match reader.peek() {
                            None => return reader.error("TIMINGENV is not closed"),
                            // None of these can stand in a constraint.
                            Some(b'(')
                                if matches!(
                                    reader.keyword_ahead().as_str(),
                                    "CELL" | "DELAY" | "TIMINGCHECK" | "TIMINGENV"
                                ) =>
                            {
                                let position = reader.last.position();
                                reader.report(
                                    position,
                                    format!(
                                        "missing `)` to close TIMINGENV opened at line {}",
                                        at.line
                                    ),
                                );
                                break;
                            }
                            Some(b'(') => depth += 1,
                            Some(b')') => depth -= 1,
                            Some(b'"') => {
                                reader.quoted()?;
                                continue;
                            }
                            Some(b'\\') => reader.bump(),
                            Some(_) => {}
                        }
                        reader.bump();
                        reader.last = reader.at;
                    }
                    Ok(())
                }
                _ => reader.error(unknown(keyword, "CELL")),
            }
        });
        match (cell_type, instance) {
            (Some(cell_type), Some(instance)) if !ambiguous => Ok(Some(Cell {
                position: open,
                cell_type,
                instance,
                delays,
                checks,
                labels,
            })),
            _ => {
                self.report(
                    open,
                    "CELL is not kept: it needs one readable CELLTYPE and one INSTANCE",
                );
                Ok(None)
            }
        }
    }

    fn delay_type(
        &mut self,
        delays: &mut Vec<DelayEntry>,
        keyword: &str,
        open: Position,
    ) -> Parse<()> {
        let mode = match keyword {
            "ABSOLUTE" => DelayMode::Absolute,
            "INCREMENT" => DelayMode::Increment,
            "PATHPULSE" | "PATHPULSEPERCENT" => {
                let percent = keyword == "PATHPULSEPERCENT";
                let pulse = self.path_pulse(percent)?;
                self.close(keyword, open)?;
                let kind = if percent {
                    DelayKind::PathPulsePercent(pulse)
                } else {
                    DelayKind::PathPulse(pulse)
                };
                delays.push(DelayEntry {
                    position: open,
                    kind,
                });
                return Ok(());
            }
            _ => return self.error(unknown(keyword, "DELAY")),
        };
        self.list(keyword, open, Level::Definitions, |reader, keyword, at| {
            let delay = reader.definition(keyword)?;
            reader.close(keyword, at)?;
            delays.push(DelayEntry {
                position: at,
                kind: DelayKind::Define { mode, delay },
            });
            Ok(())
        });
        Ok(())
    }

    /// An `ABSOLUTE` or `INCREMENT` list of a `LABEL` section.
    fn label_type(&mut self, labels: &mut Vec<Label>, keyword: &str, open: Position) -> Parse<()> {
        let mode = match keyword {
            "ABSOLUTE" => DelayMode::Absolute,
            "INCREMENT" => DelayMode::Increment,
            _ => return self.error(unknown(keyword, "LABEL")),
        };
        self.list(keyword, open, Level::Labels, |reader, _, at| {
            let name = reader.label_name()?;
            // The next definition also starts with `(`, so only what can
            // be a value is taken as one.
            let values = reader.values_while(Self::value_opens)?;
            let what = format!("label `{name}`");
            reader.space();
            if reader.label_ahead() {
                let message = format!("missing `)` to close {what} opened at line {}", at.line);
                reader.report(reader.last.position(), message);
            } else {
                reader.close(&what, at)?;
            }
            labels.push(Label {
                position: at,
                mode,
                name,
                values,
            });
            Ok(())
        });
        Ok(())
    }

    fn path_pulse(&mut self, percent: bool) -> Parse<PathPulse> {
        self.space();
        let path = match self.peek() {
            Some(b'(') => None,
            _ => Some((self.path()?, self.path()?)),
        };
        // Percentages are held in units of 10^-15 and take no TIMESCALE.
        let scale = if percent { 15 } else { self.scale };
        let limit = |reader: &mut Self| {
            let start = reader.at.position();
            let value = reader.value(scale, false)?;
            let members = match value {
                Value::Empty => [None; 3],
                Value::Single(value) => [Some(value), None, None],
                Value::Triple(members) => members,
            };
            if percent && members.iter().flatten().any(|v| *v > 100 * 10i64.pow(15)) {
                return Err(Error {
                    position: start,
                    message: "percentage is above 100".to_string(),
                });
            }
            Ok(value)
        };
        self.space();
        let reject = limit(self)?;
        let error = if self.value_follows() {
            Some(limit(self)?)
        } else {
            None
        };
        Ok(PathPulse {
            path,
            reject,
            error,
        })
    }

    fn definition(&mut self, keyword: &str) -> Parse<DelayDef> {
        Ok(match keyword {
            "IOPATH" => self.iopath(PathCondition::None)?,
            "COND" | "CONDELSE" => {
                let condition = if keyword == "COND" {
                    PathCondition::Cond(self.condition()?)
                } else {
                    PathCondition::CondElse
                };
                self.space();
                let open = self.at.position();
                if self.keyword_ahead() != "IOPATH" {
                    return self.error(format!("expected `(IOPATH` in {keyword}"));
                }
                self.eat(b'(');
                self.space();
                self.word();
                let delay = self.iopath(condition)?;
                self.close("IOPATH", open)?;
                delay
            }
            "PORT" => DelayDef::Port {
                port: self.path()?,
                values: self.delay_values()?,
            },
            "INTERCONNECT" => DelayDef::Interconnect {
                source: self.path()?,
                load: self.path()?,
                values: self.delay_values()?,
            },
            "NETDELAY" => DelayDef::NetDelay {
                net: self.path()?,
                values: self.delay_values()?,
            },
            "DEVICE" => {
                self.space();
                let port = match self.peek() {
                    Some(b'(') => None,
                    _ => Some(self.path()?),
                };
                DelayDef::Device {
                    port,
                    values: self.delay_values()?,
                }
            }
            _ => return self.error(unknown(keyword, "ABSOLUTE or INCREMENT")),
        })
    }

    fn iopath(&mut self, condition: PathCondition) -> Parse<DelayDef> {
        let input = self.port_spec()?;
        let output = self.path()?;
        let mut ignored_retain = Vec::new();
        while self.value_follows() && self.keyword_ahead() == "RETAIN" {
            self.eat(b'(');
            self.space();
            self.word();
            ignored_retain.push(self.delay_values()?);
            if !self.eat(b')') {
                return self.error("expected `)` to close RETAIN");
            }
        }
        Ok(DelayDef::Iopath {
            condition,
            input,
            output,
            ignored_retain,
            values: self.delay_values()?,
        })
    }

    fn check_port(&mut self) -> Parse<CheckPort> {
        self.space();
        if self.keyword_ahead() != "COND" {
            return Ok(CheckPort {
                condition: None,
                port: self.port_spec()?,
            });
        }
        self.eat(b'(');
        self.space();
        self.word();
        let condition = self.condition()?;
        let port = self.port_spec()?;
        if !self.eat(b')') {
            return self.error("expected `)` to close COND");
        }
        Ok(CheckPort {
            condition: Some(condition),
            port,
        })
    }

    /// The `SCOND` or `CCOND` named `keyword`, if it is next.
    fn event_condition(&mut self, keyword: &str) -> Parse<Option<Condition>> {
        self.space();
        if self.keyword_ahead() != keyword {
            return Ok(None);
        }
        self.eat(b'(');
        self.space();
        self.word();
        let condition = self.condition()?;
        if !self.eat(b')') {
            return self.error(format!("expected `)` to close {keyword}"));
        }
        Ok(Some(condition))
    }

    fn check(&mut self, keyword: &str) -> Parse<CheckKind> {
        if !CHECKS.contains(&keyword) {
            return self.error(unknown(keyword, "TIMINGCHECK"));
        }
        let first = self.check_port()?;
        if keyword == "WIDTH" || keyword == "PERIOD" {
            let limit = self.limit()?;
            return Ok(if keyword == "WIDTH" {
                CheckKind::Width { port: first, limit }
            } else {
                CheckKind::Period { port: first, limit }
            });
        }
        let second = self.check_port()?;
        Ok(match keyword {
            "SETUP" => CheckKind::Setup {
                data: first,
                reference: second,
                limit: self.limit()?,
            },
            "HOLD" => CheckKind::Hold {
                data: first,
                reference: second,
                limit: self.limit()?,
            },
            "RECOVERY" => CheckKind::Recovery {
                control: first,
                reference: second,
                limit: self.limit()?,
            },
            "REMOVAL" => CheckKind::Removal {
                control: first,
                reference: second,
                limit: self.limit()?,
            },
            "SKEW" => CheckKind::Skew {
                stamp: first,
                check: second,
                limit: self.signed_limit()?,
            },
            "NOCHANGE" => CheckKind::NoChange {
                control: first,
                data: second,
                setup: self.signed_limit()?,
                hold: self.signed_limit()?,
            },
            "SETUPHOLD" => CheckKind::SetupHold {
                data: first,
                reference: second,
                setup: self.signed_limit()?,
                hold: self.signed_limit()?,
                stamp: self.event_condition("SCOND")?,
                check: self.event_condition("CCOND")?,
            },
            _ => CheckKind::Recrem {
                control: first,
                reference: second,
                recovery: self.signed_limit()?,
                removal: self.signed_limit()?,
                stamp: self.event_condition("SCOND")?,
                check: self.event_condition("CCOND")?,
            },
        })
    }
}

/// The message for a keyword that has no place in `section`.
fn unknown(keyword: &str, section: &str) -> String {
    format!("unknown keyword `{keyword}` in {section}")
}
