//! Reader for the four-state value change dump format: the layout of IEEE
//! 1364-2005 clause 18.2.3, the keyword commands of clause 18.2.4 and the
//! value changes of clause 18.2.5.

use std::collections::HashMap;

use crate::value::{Bit, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeUnit {
    Sec,
    Ms,
    Us,
    Ns,
    Ps,
    Fs,
}

impl TimeUnit {
    pub(crate) fn parse(word: &str) -> Option<TimeUnit> {
        match word {
            "s" => Some(TimeUnit::Sec),
            "ms" => Some(TimeUnit::Ms),
            "us" => Some(TimeUnit::Us),
            "ns" => Some(TimeUnit::Ns),
            "ps" => Some(TimeUnit::Ps),
            "fs" => Some(TimeUnit::Fs),
            _ => None,
        }
    }

    pub fn femtoseconds(self) -> u64 {
        match self {
            TimeUnit::Sec => 1_000_000_000_000_000,
            TimeUnit::Ms => 1_000_000_000_000,
            TimeUnit::Us => 1_000_000_000,
            TimeUnit::Ns => 1_000_000,
            TimeUnit::Ps => 1_000,
            TimeUnit::Fs => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TimeUnit::Sec => "s",
            TimeUnit::Ms => "ms",
            TimeUnit::Us => "us",
            TimeUnit::Ns => "ns",
            TimeUnit::Ps => "ps",
            TimeUnit::Fs => "fs",
        }
    }
}

/// The `$timescale` of a dump: `number` units of `unit` per tick
/// (IEEE 1364-2005, clause 18.2.4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timescale {
    pub number: u64,
    pub unit: TimeUnit,
}

impl Timescale {
    pub fn femtoseconds_per_tick(self) -> u128 {
        u128::from(self.number) * u128::from(self.unit.femtoseconds())
    }

    pub fn display(self) -> String {
        format!("{}{}", self.number, self.unit.name())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    Bits,
    Real,
    Text,
}

/// One `$var` declaration: its hierarchical path, what it holds and its
/// width in bits (IEEE 1364-2005, clause 18.2.4.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    pub path: String,
    pub kind: VarKind,
    pub width: usize,
}

/// Every value change written at one time, in file order.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub time: u64,
    pub changes: Vec<(usize, Value)>,
}

/// A parsed dump: the variables in declaration order and the steps in
/// time order.
#[derive(Clone, Debug, PartialEq)]
pub struct Dump {
    pub timescale: Timescale,
    pub variables: Vec<Variable>,
    pub steps: Vec<Step>,
}

impl Dump {
    pub fn index_of(&self, path: &str) -> Option<usize> {
        self.variables
            .iter()
            .position(|variable| variable.path == path)
    }

    pub fn first_time(&self) -> Option<u64> {
        self.steps.first().map(|step| step.time)
    }

    pub fn last_time(&self) -> Option<u64> {
        self.steps.last().map(|step| step.time)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub message: String,
    pub line: usize,
    pub column: usize,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

struct Reader {
    chars: Vec<char>,
    position: usize,
    line: usize,
    column: usize,
}

impl Reader {
    fn new(text: &str) -> Reader {
        Reader {
            chars: text.chars().collect(),
            position: 0,
            line: 1,
            column: 1,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += 1;
        if character == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(character)
    }

    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> String {
        let mut text = String::new();
        while let Some(character) = self.peek() {
            if !keep(character) {
                break;
            }
            text.push(character);
            self.bump();
        }
        text
    }

    fn token(&mut self) -> Option<String> {
        self.skip_whitespace();
        self.peek()?;
        Some(self.take_while(|character| !character.is_whitespace()))
    }

    fn quoted(&mut self) -> String {
        self.take_while(|character| character != '"')
    }

    fn skip_to_end(&mut self) -> Result<(), Error> {
        while let Some(token) = self.token() {
            if token == "$end" {
                return Ok(());
            }
        }
        Err(self.error("the block has no $end"))
    }

    fn error(&self, message: impl Into<String>) -> Error {
        Error {
            message: message.into(),
            line: self.line,
            column: self.column,
        }
    }
}

/// Drop a range attached to a plain name. Escaped identifiers extend
/// through the whole token, and array word indices (`cpuregs[3]`) stay.
fn reference_name(name: &str) -> &str {
    if name.starts_with('\\') {
        return name;
    }
    match (name.rfind('['), name.ends_with(']')) {
        (Some(open), true) if name[open..].contains(':') => &name[..open],
        _ => name,
    }
}

/// A vector shorter than its declared width is padded on its left: with
/// its leading `x` or `z`, and with `0` otherwise. Icarus Verilog drops
/// leading zeros and collapses a leading run of `x` or `z` to one
/// character (`8'bxxxx_xxxx` is written `bx`, `4'b00x1` as `b0x1`);
/// Verilator writes the full width.
fn pad(mut bits: Vec<Bit>, width: usize) -> Result<Vec<Bit>, String> {
    if bits.len() > width {
        return Err(format!(
            "{width}-bit variable given a {}-bit value",
            bits.len()
        ));
    }
    let filler = match bits.first() {
        Some(Bit::X) => Bit::X,
        Some(Bit::Z) => Bit::Z,
        _ => Bit::Zero,
    };
    let missing = width - bits.len();
    bits.splice(0..0, std::iter::repeat_n(filler, missing));
    Ok(bits)
}

struct Parser {
    timescale: Option<Timescale>,
    scopes: Vec<String>,
    variables: Vec<Variable>,
    codes: HashMap<String, Vec<usize>>,
    paths: Vec<String>,
    steps: Vec<Step>,
    definitions_closed: bool,
}

impl Parser {
    fn new() -> Parser {
        Parser {
            timescale: None,
            scopes: Vec::new(),
            variables: Vec::new(),
            codes: HashMap::new(),
            paths: Vec::new(),
            steps: Vec::new(),
            definitions_closed: false,
        }
    }

    fn declare(&mut self, kind: VarKind, width: usize, code: &str, path: String) {
        let index = self.variables.len();
        self.variables.push(Variable {
            path: path.clone(),
            kind,
            width,
        });
        self.paths.push(path);
        self.codes.entry(code.to_string()).or_default().push(index);
    }

    fn open_step(&mut self, time: u64) {
        if self.steps.last().is_none_or(|step| step.time != time) {
            self.steps.push(Step {
                time,
                changes: Vec::new(),
            });
        }
    }

    fn record(&mut self, reader: &Reader, code: &str, value: Value) -> Result<(), Error> {
        let indices = self.codes.get(code).cloned().ok_or_else(|| {
            reader.error(format!(
                "value change for undeclared identifier code `{code}`"
            ))
        })?;
        let value = match (&value, &self.variables[indices[0]]) {
            (
                Value::Bits(bits),
                Variable {
                    kind: VarKind::Bits,
                    width,
                    ..
                },
            ) => Value::Bits(pad(bits.clone(), *width).map_err(|message| reader.error(message))?),
            _ => value,
        };
        if self.steps.is_empty() {
            self.open_step(0);
        }
        let step = self.steps.last_mut().expect("a step was just opened");
        for index in indices {
            step.changes.push((index, value.clone()));
        }
        Ok(())
    }
}

fn parse_timescale(reader: &mut Reader) -> Result<Timescale, Error> {
    let word = reader
        .token()
        .ok_or_else(|| reader.error("$timescale is empty"))?;
    let (number, unit) = match word.chars().position(char::is_alphabetic) {
        Some(split) => (word[..split].to_string(), word[split..].to_string()),
        None => {
            let unit = reader
                .token()
                .ok_or_else(|| reader.error("$timescale has no unit"))?;
            (word, unit)
        }
    };
    let number = number
        .parse::<u64>()
        .map_err(|_| reader.error(format!("`{number}` is not a timescale number")))?;
    let unit = TimeUnit::parse(&unit)
        .ok_or_else(|| reader.error(format!("`{unit}` is not a time unit")))?;
    Ok(Timescale { number, unit })
}

pub fn parse(text: &str) -> Result<Dump, Error> {
    let mut reader = Reader::new(text);
    let mut parser = Parser::new();
    loop {
        reader.skip_whitespace();
        let Some(first) = reader.peek() else {
            break;
        };
        let token = reader
            .token()
            .expect("a non-whitespace character is pending");
        match first {
            '#' => {
                let digits = token
                    .strip_prefix('#')
                    .filter(|digits| {
                        !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
                    })
                    .ok_or_else(|| reader.error(format!("`{token}` is not a time")))?;
                let time: u64 = digits
                    .parse()
                    .map_err(|_| reader.error(format!("time `{digits}` overflows")))?;
                if parser.steps.last().is_some_and(|step| step.time > time) {
                    return Err(reader.error(format!(
                        "time {time} follows {}",
                        parser.steps.last().map(|step| step.time).unwrap_or(0)
                    )));
                }
                parser.open_step(time);
            }
            '$' => match token.as_str() {
                "$timescale" => {
                    parser.timescale = Some(parse_timescale(&mut reader)?);
                    reader.skip_to_end()?;
                }
                "$scope" => {
                    let _kind = reader
                        .token()
                        .ok_or_else(|| reader.error("$scope has no type"))?;
                    let name = reader
                        .token()
                        .ok_or_else(|| reader.error("$scope has no name"))?;
                    parser.scopes.push(name);
                    reader.skip_to_end()?;
                }
                "$upscope" => {
                    parser
                        .scopes
                        .pop()
                        .ok_or_else(|| reader.error("$upscope with no scope open"))?;
                    reader.skip_to_end()?;
                }
                "$var" => {
                    let kind_word = reader
                        .token()
                        .ok_or_else(|| reader.error("$var has no type"))?;
                    let kind = match kind_word.as_str() {
                        "real" | "realtime" => VarKind::Real,
                        "string" => VarKind::Text,
                        _ => VarKind::Bits,
                    };
                    let width_word = reader
                        .token()
                        .ok_or_else(|| reader.error("$var has no size"))?;
                    let width: usize = width_word
                        .parse()
                        .map_err(|_| reader.error(format!("`{width_word}` is not a size")))?;
                    let code = reader
                        .token()
                        .ok_or_else(|| reader.error("$var has no identifier code"))?;
                    let name = reader
                        .token()
                        .ok_or_else(|| reader.error("$var has no name"))?;
                    let mut path = parser.scopes.clone();
                    path.push(reference_name(&name).to_string());
                    let path = path.join(".");
                    if parser.paths.contains(&path) {
                        return Err(reader.error(format!("variable `{path}` is declared twice")));
                    }
                    parser.declare(kind, width, &code, path);
                    reader.skip_to_end()?;
                }
                "$comment" | "$date" | "$version" => reader.skip_to_end()?,
                "$enddefinitions" => {
                    parser.definitions_closed = true;
                    reader.skip_to_end()?;
                }
                "$end" => {}
                "$dumpvars" | "$dumpall" | "$dumpon" | "$dumpoff" => {
                    if !parser.definitions_closed {
                        return Err(reader.error(format!("{token} before $enddefinitions")));
                    }
                }
                other => return Err(reader.error(format!("unknown keyword `{other}`"))),
            },
            '0' | '1' | 'x' | 'z' => {
                let Some(code) = token.get(1..).filter(|code| !code.is_empty()) else {
                    return Err(reader.error(format!("`{token}` is not a scalar value change")));
                };
                let bit = Bit::parse(first).expect("a four-state character");
                parser.record(&reader, code, Value::Bits(vec![bit]))?;
            }
            'b' => {
                let bits: Option<Vec<Bit>> = token[1..].chars().map(Bit::parse).collect();
                let bits = bits
                    .filter(|bits: &Vec<Bit>| !bits.is_empty())
                    .ok_or_else(|| reader.error(format!("`{token}` is not a vector value")))?;
                let code = reader
                    .token()
                    .ok_or_else(|| reader.error(format!("{token} has no identifier code")))?;
                parser.record(&reader, &code, Value::Bits(bits))?;
            }
            'r' => {
                let real: f64 = token[1..]
                    .parse()
                    .map_err(|_| reader.error(format!("`{token}` is not a real value")))?;
                let code = reader
                    .token()
                    .ok_or_else(|| reader.error(format!("{token} has no identifier code")))?;
                parser.record(&reader, &code, Value::Real(real))?;
            }
            's' => {
                let rest = &token[1..];
                let text = if rest.is_empty() {
                    reader.skip_whitespace();
                    match reader.peek() {
                        Some('"') => {
                            reader.bump();
                            let text = reader.quoted();
                            reader.bump();
                            text
                        }
                        _ => reader
                            .token()
                            .ok_or_else(|| reader.error("`s` has no string"))?,
                    }
                } else if let Some(open) = rest.strip_prefix('"') {
                    match open.rfind('"') {
                        Some(close) if close + 1 == open.len() => open[..close].to_string(),
                        _ => {
                            let tail = reader.quoted();
                            reader.bump();
                            format!("{open}{tail}")
                        }
                    }
                } else {
                    rest.to_string()
                };
                let code = reader
                    .token()
                    .ok_or_else(|| reader.error(format!("{token} has no identifier code")))?;
                parser.record(&reader, &code, Value::Text(text))?;
            }
            _ => return Err(reader.error(format!("`{token}` is not a value change"))),
        }
    }
    let timescale = parser.timescale.ok_or_else(|| Error {
        message: "the dump declares no $timescale".to_string(),
        line: 1,
        column: 1,
    })?;
    Ok(Dump {
        timescale,
        variables: parser.variables,
        steps: parser.steps,
    })
}
