//! The constant expression of an `elsif` directive, an extension of this
//! crate: IEEE 1800-2017 §22.6 gives `elsif` a text macro identifier alone.
//! Integer and real arithmetic, comparisons, the bitwise and logical
//! operators, string equality, and a plain name, which is true when a text
//! macro of that name is defined.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i128),
    Real(f64),
    Str(String),
}

impl Value {
    fn truth(&self) -> Result<bool, String> {
        match self {
            Value::Int(value) => Ok(*value != 0),
            Value::Real(value) => Ok(*value != 0.0),
            Value::Str(_) => Err("a string is not a condition".into()),
        }
    }

    fn is_real(&self) -> bool {
        matches!(self, Value::Real(_))
    }

    fn as_real(&self) -> Result<f64, String> {
        match self {
            Value::Int(value) => Ok(*value as f64),
            Value::Real(value) => Ok(*value),
            Value::Str(_) => Err("a string is not a number".into()),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(value) => write!(f, "{value}"),
            Value::Real(value) => write!(f, "{value}"),
            Value::Str(value) => write!(f, "{value:?}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Value(Value),
    Ident(String),
    Op(&'static str),
    Left,
    Right,
}

const OPERATORS: &[&str] = &[
    ">>>", "<<<", "&&", "||", "==", "!=", "<=", ">=", "<<", ">>", "~&", "~|", "~^", "^~", "!", "~",
    "+", "-", "*", "/", "%", "&", "|", "^", "<", ">",
];

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn digits(text: &str, base: u32) -> i128 {
    text.chars().filter(|&c| c != '_').fold(0i128, |value, c| {
        let digit = c.to_digit(16).filter(|&d| d < base).unwrap_or(0) as i128;
        value.wrapping_mul(base as i128).wrapping_add(digit)
    })
}

fn based(width: Option<u32>, signed: bool, base: u32, text: &str) -> Result<Value, String> {
    let mut value = digits(text, base);
    if let Some(width) = width {
        if width == 0 || width > 128 {
            return Err(format!("a literal may not be {width} bits wide"));
        }
        if width < 128 {
            value &= (1i128 << width) - 1;
            if signed && value >> (width - 1) & 1 == 1 {
                value -= 1i128 << width;
            }
        }
    }
    Ok(Value::Int(value))
}

fn number(text: &str, pos: &mut usize) -> Result<Value, String> {
    let start = *pos;
    let span = crate::scan::number_span(&text[start..]);
    *pos = start + span.end;
    let literal = &text[start..*pos];
    match span.kind {
        crate::scan::NumberKind::Plain { real } => {
            let digits = literal.replace('_', "");
            if real {
                digits
                    .parse::<f64>()
                    .map(Value::Real)
                    .map_err(|_| format!("bad real literal `{digits}`"))
            } else {
                digits
                    .parse::<i128>()
                    .map(Value::Int)
                    .map_err(|_| format!("integer literal `{digits}` is too large"))
            }
        }
        crate::scan::NumberKind::Based {
            signed,
            base,
            digits,
        } => {
            let width = if span.width_end > 0 {
                Some(
                    text[start..start + span.width_end]
                        .replace('_', "")
                        .parse::<u32>()
                        .map_err(|_| "a literal is too wide".to_string())?,
                )
            } else {
                None
            };
            based(width, signed, base, &literal[digits])
                .map_err(|_| format!("bad based literal `{literal}`"))
        }
        crate::scan::NumberKind::BadRadix => Err(format!("bad based literal `{literal}`")),
    }
}

fn tokenize(text: &str) -> Result<Vec<Token>, String> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let rest = &text[pos..];
        let byte = bytes[pos];
        if byte.is_ascii_whitespace() {
            pos += 1;
        } else if byte == b'"' {
            let (length, terminated) = crate::scan::string_len(rest);
            if !terminated {
                return Err("unterminated string".into());
            }
            tokens.push(Token::Value(Value::Str(unescape(&rest[1..length - 1]))));
            pos += length;
        } else if byte.is_ascii_digit() || byte == b'\'' {
            tokens.push(Token::Value(number(text, &mut pos)?));
        } else if crate::scan::is_ident_start(byte) {
            let length = crate::scan::identifier_len(rest);
            tokens.push(Token::Ident(rest[..length].to_owned()));
            pos += length;
        } else if byte == b'(' {
            tokens.push(Token::Left);
            pos += 1;
        } else if byte == b')' {
            tokens.push(Token::Right);
            pos += 1;
        } else if let Some(op) = OPERATORS.iter().find(|op| rest.starts_with(**op)) {
            tokens.push(Token::Op(op));
            pos += op.len();
        } else {
            return Err(format!(
                "unexpected `{}`",
                rest.chars().next().unwrap_or('?')
            ));
        }
    }
    Ok(tokens)
}

const UNARY: &[&str] = &["!", "~", "+", "-", "~&", "~|", "~^", "^~"];

struct Parser<'a> {
    tokens: Vec<Token>,
    pos: usize,
    defined: &'a dyn Fn(&str) -> bool,
    depth: usize,
}

/// The deepest nesting of parentheses and prefix operators accepted, so a
/// hostile expression is an error rather than a stack overflow.
const MAX_DEPTH: usize = 64;

type Level = fn(&mut Parser) -> Result<Value, String>;

impl<'a> Parser<'a> {
    fn peek_op(&self) -> Option<&'static str> {
        match self.tokens.get(self.pos) {
            Some(Token::Op(op)) => Some(op),
            _ => None,
        }
    }

    fn next(&mut self) -> Result<Token, String> {
        let token = self
            .tokens
            .get(self.pos)
            .cloned()
            .ok_or("the expression ends early")?;
        self.pos += 1;
        Ok(token)
    }

    fn levels(&mut self, ops: &[&'static str], next: Level) -> Result<Value, String> {
        let mut left = next(self)?;
        while let Some(op) = self.peek_op() {
            if !ops.contains(&op) {
                return Ok(left);
            }
            self.pos += 1;
            left = apply(op, left, next(self)?)?;
        }
        Ok(left)
    }

    fn nested(&mut self, parse: fn(&mut Self) -> Result<Value, String>) -> Result<Value, String> {
        if self.depth >= MAX_DEPTH {
            return Err(format!(
                "the expression nests deeper than {MAX_DEPTH} levels"
            ));
        }
        self.depth += 1;
        let value = parse(self);
        self.depth -= 1;
        value
    }

    fn unary(&mut self) -> Result<Value, String> {
        let Some(op) = self.peek_op().filter(|op| UNARY.contains(op)) else {
            return self.primary();
        };
        self.pos += 1;
        let value = self.nested(Self::unary)?;
        let Value::Int(bits) = value else {
            return match (op, value) {
                ("!", value) => Ok(Value::Int((value.as_real()? == 0.0) as i128)),
                ("+", value) => Ok(value),
                ("-", Value::Real(v)) => Ok(Value::Real(-v)),
                _ => Err(format!("`{op}` needs an integer")),
            };
        };
        Ok(Value::Int(match op {
            "!" => (bits == 0) as i128,
            "~" => !bits,
            "+" => bits,
            "-" => bits.wrapping_neg(),
            "~&" => (bits == -1) as i128,
            "~|" => (bits == 0) as i128,
            _ => (bits.count_ones() & 1 == 0) as i128,
        }))
    }

    fn primary(&mut self) -> Result<Value, String> {
        match self.next()? {
            Token::Value(value) => Ok(value),
            Token::Ident(name) => Ok(Value::Int((self.defined)(&name) as i128)),
            Token::Left => {
                let value = self.nested(Self::expression)?;
                match self.next() {
                    Ok(Token::Right) => Ok(value),
                    _ => Err("missing `)`".into()),
                }
            }
            token => Err(format!("unexpected {token:?}")),
        }
    }

    fn expression(&mut self) -> Result<Value, String> {
        self.levels(&["||"], |p| {
            p.levels(&["&&"], |p| {
                p.levels(&["|"], |p| {
                    p.levels(&["^", "~^", "^~"], |p| {
                        p.levels(&["&"], |p| {
                            p.levels(&["==", "!="], |p| {
                                p.levels(&["<", "<=", ">", ">="], |p| {
                                    p.levels(&["<<", ">>", ">>>", "<<<"], |p| {
                                        p.levels(&["+", "-"], |p| {
                                            p.levels(&["*", "/", "%"], |p| p.unary())
                                        })
                                    })
                                })
                            })
                        })
                    })
                })
            })
        })
    }
}

fn shift(value: i128, amount: i128, op: &str) -> i128 {
    let amount = amount.clamp(0, 127) as u32;
    match op {
        "<<" => value.checked_shl(amount).unwrap_or(0),
        "<<<" => value.wrapping_shl(amount),
        // `>>` fills with zeros and `>>>` with the sign (IEEE 1364-2005
        // §5.1.12; IEEE 1800-2017 §11.4.10).
        ">>" => ((value as u128) >> amount) as i128,
        _ => value.checked_shr(amount).unwrap_or(0),
    }
}

fn apply(op: &str, left: Value, right: Value) -> Result<Value, String> {
    if let (Value::Str(l), Value::Str(r)) = (&left, &right) {
        return match op {
            "==" => Ok(Value::Int((l == r) as i128)),
            "!=" => Ok(Value::Int((l != r) as i128)),
            _ => Err(format!("`{op}` cannot combine strings")),
        };
    }
    if left.is_real() || right.is_real() {
        let (l, r) = (left.as_real()?, right.as_real()?);
        let flag = |b: bool| Value::Int(b as i128);
        return Ok(match op {
            "+" => Value::Real(l + r),
            "-" => Value::Real(l - r),
            "*" => Value::Real(l * r),
            "/" => {
                if r == 0.0 {
                    return Err("division by zero".into());
                }
                Value::Real(l / r)
            }
            "<" => flag(l < r),
            "<=" => flag(l <= r),
            ">" => flag(l > r),
            ">=" => flag(l >= r),
            "==" => flag(l == r),
            "!=" => flag(l != r),
            "&&" => flag(l != 0.0 && r != 0.0),
            "||" => flag(l != 0.0 || r != 0.0),
            _ => return Err(format!("`{op}` needs integer operands")),
        });
    }
    let (Value::Int(l), Value::Int(r)) = (left, right) else {
        return Err("a string only compares with a string".into());
    };
    let flag = |b: bool| Value::Int(b as i128);
    Ok(match op {
        "+" => Value::Int(l.wrapping_add(r)),
        "-" => Value::Int(l.wrapping_sub(r)),
        "*" => Value::Int(l.wrapping_mul(r)),
        "/" => {
            if r == 0 {
                return Err("division by zero".into());
            }
            Value::Int(l.wrapping_div(r))
        }
        "%" => {
            if r == 0 {
                return Err("division by zero".into());
            }
            Value::Int(l.wrapping_rem(r))
        }
        "&" => Value::Int(l & r),
        "|" => Value::Int(l | r),
        "^" => Value::Int(l ^ r),
        "~^" | "^~" => Value::Int(!(l ^ r)),
        "<<" | "<<<" | ">>" | ">>>" => Value::Int(shift(l, r, op)),
        "<" => flag(l < r),
        "<=" => flag(l <= r),
        ">" => flag(l > r),
        ">=" => flag(l >= r),
        "==" => flag(l == r),
        "!=" => flag(l != r),
        "&&" => flag(l != 0 && r != 0),
        "||" => flag(l != 0 || r != 0),
        _ => return Err(format!("unknown operator `{op}`")),
    })
}

/// Evaluates the constant expression in `text`. A plain name is true when
/// `defined` says a text macro of that name exists.
pub fn evaluate(text: &str, defined: &dyn Fn(&str) -> bool) -> Result<bool, String> {
    let mut parser = Parser {
        tokens: tokenize(text)?,
        pos: 0,
        defined,
        depth: 0,
    };
    let value = parser.expression()?;
    if parser.pos != parser.tokens.len() {
        return Err("unexpected text after the expression".into());
    }
    value.truth()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(text: &str) -> Result<bool, String> {
        evaluate(text, &|name| name == "FEATURE")
    }

    #[test]
    fn arithmetic_comparisons_and_logic() {
        assert_eq!(eval("1+1 == 2"), Ok(true));
        assert_eq!(eval("8'h1F == 31 && !0 && (1 || 0) && ~0 == -1"), Ok(true));
        assert_eq!(
            eval("7 % 3 == 1 && 7 / 2 == 3 && -1 < 0 && 1 != 2"),
            Ok(true)
        );
        assert_eq!(
            eval("(1 << 4) == 16 && (2 ~^ 2) != 0 && (~| 0) == 1 && (2 >> 1) == 1"),
            Ok(true)
        );
        assert_eq!(eval("1.5 > 1 && 2.5e0 == 5.0/2 && 5/2 == 2"), Ok(true));
        assert_eq!(eval("2 && 3"), Ok(true));
        assert_eq!(eval("1 ? 2 : 3"), Err("unexpected `?`".into()));
        assert_eq!(eval("1 +"), Err("the expression ends early".into()));
        assert_eq!(eval(""), Err("the expression ends early".into()));
    }

    #[test]
    fn right_shifts_fill_with_zeros_and_arithmetic_right_shifts_with_the_sign() {
        assert_eq!(eval("(-8 >> 1) == -4"), Ok(false));
        assert_eq!(eval("(-8 >> 1) > 0"), Ok(true));
        assert_eq!(eval("(-8 >>> 1) == -4"), Ok(true));
        assert_eq!(eval("(-1 >>> 200) == -1"), Ok(true));
        assert_eq!(eval("(8 >> 1) == 4 && (8 >>> 1) == 4"), Ok(true));
        assert_eq!(eval("(-8 << 1) == -16 && (-8 <<< 1) == -16"), Ok(true));
    }

    #[test]
    fn nesting_is_bounded() {
        let deep =
            |open: &str, close: &str| format!("{}1{}", open.repeat(100_000), close.repeat(100_000));
        let error = Err(format!(
            "the expression nests deeper than {MAX_DEPTH} levels"
        ));
        assert_eq!(eval(&deep("(", ")")), error);
        assert_eq!(eval(&deep("!", "")), error);
        assert_eq!(eval(&deep("-(", ")")), error);
        let ok = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
        assert_eq!(eval(&ok(MAX_DEPTH)), Ok(true));
    }

    #[test]
    fn strings_and_names() {
        assert_eq!(eval("\"a\\\"b\" == \"a\\\"b\""), Ok(true));
        assert_eq!(eval("\"a\" != \"b\""), Ok(true));
        assert_eq!(eval("FEATURE"), Ok(true));
        assert_eq!(eval("OTHER"), Ok(false));
        assert_eq!(eval("OTHER == 0 && !FEATURE"), Ok(false));
        assert_eq!(eval("1/0"), Err("division by zero".into()));
        assert_eq!(
            eval("\"a\" + 1"),
            Err("a string only compares with a string".into())
        );
        assert_eq!(
            eval("\"a\" == 1"),
            Err("a string only compares with a string".into())
        );
        assert!(eval("\"a\" === \"a\"").is_err());
    }

    #[test]
    fn based_literals_keep_their_width_and_sign() {
        assert_eq!(eval("4'shF == -1"), Ok(true));
        assert_eq!(eval("4'hF == 15 && 3'd9 == 1 && 'h1F == 31"), Ok(true));
        assert_eq!(eval("8'b0000_1000 == 8"), Ok(true));
        assert_eq!(
            eval("128'hFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF == -1"),
            Ok(true)
        );
    }

    #[test]
    fn a_number_ends_at_the_same_offset_when_skipped_and_when_evaluated() {
        let cases = [
            ("42 + 1", 2, Ok(Value::Int(42))),
            ("1_000)", 5, Ok(Value::Int(1000))),
            ("1.5e+3)", 6, Ok(Value::Real(1500.0))),
            ("2E-3 + 1", 4, Ok(Value::Real(0.002))),
            ("8'hFF == 255", 5, Ok(Value::Int(255))),
            ("4'shF)", 5, Ok(Value::Int(-1))),
            ("8'Sd9 & 1", 5, Ok(Value::Int(9))),
            ("8'b1x0z?1_0 & 1", 11, Ok(Value::Int(66))),
            ("'h1F == 31", 4, Ok(Value::Int(31))),
            ("1e)", 2, Err("bad real literal `1e`".to_string())),
            ("4'q1", 2, Err("bad based literal `4'`".to_string())),
            ("4'Sq1", 3, Err("bad based literal `4'S`".to_string())),
            ("' + 1", 1, Err("bad based literal `'`".to_string())),
        ];
        for (text, end, value) in cases {
            let mut pos = 0;
            assert_eq!(number(text, &mut pos), value, "evaluating `{text}`");
            assert_eq!(pos, end, "evaluating `{text}`");
            assert_eq!(
                crate::preprocessor::number_len(text),
                end,
                "skipping `{text}`"
            );
        }
    }
}
