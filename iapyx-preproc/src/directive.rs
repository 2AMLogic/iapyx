//! The compiler directives (IEEE 1364-2005 §19; IEEE 1800-2017 clause 22).
//!
//! The preprocessor resolves some directives itself: `define`, `undef`,
//! `undefineall`, the conditionals, `include`, `line`, `__FILE__` and
//! `__LINE__`. The others it checks and passes through for the parser, since
//! they say something about the design that follows them.

use crate::scan::Cursor;

pub const DIRECTIVES: &[&str] = &[
    "begin_keywords",
    "celldefine",
    "default_decay_time",
    "default_nettype",
    "default_trireg_strength",
    "delay_mode_distributed",
    "delay_mode_path",
    "delay_mode_unit",
    "delay_mode_zero",
    "define",
    "else",
    "end_keywords",
    "endcelldefine",
    "endif",
    "ifdef",
    "ifndef",
    "include",
    "line",
    "nounconnected_drive",
    "pragma",
    "resetall",
    "timescale",
    "undef",
    "undefineall",
    "unconnected_drive",
    "elsif",
    "__FILE__",
    "__LINE__",
];

const KEYWORD_VERSIONS: &[&str] = &[
    "1364-1995",
    "1364-2001",
    "1364-2005",
    "1800-2005",
    "1800-2009",
    "1800-2012",
    "1800-2017",
];

/// Operands of `` `default_nettype `` (IEEE 1800 §22.8), including `none`.
pub const DEFAULT_NET_TYPES: &[&str] = &[
    "wire", "tri", "tri0", "tri1", "wand", "triand", "wor", "trior", "trireg", "uwire", "none",
];

const TIME_UNITS: &[(&str, i32)] = &[
    ("s", 0),
    ("ms", -3),
    ("us", -6),
    ("ns", -9),
    ("ps", -12),
    ("fs", -15),
];

pub fn is_directive(name: &str) -> bool {
    DIRECTIVES.contains(&name)
}

fn word<'a>(cursor: &mut Cursor<'a>, allowed: &[&str], what: &str) -> Result<&'a str, String> {
    cursor.skip_blank();
    let found = cursor
        .identifier()
        .ok_or_else(|| format!("expected {what}"))?;
    if !allowed.contains(&found) {
        return Err(format!(
            "`{found}` is not {what}; one of {} is",
            allowed.join(", ")
        ));
    }
    Ok(found)
}

fn nothing(cursor: &mut Cursor) -> Result<Option<String>, String> {
    cursor.skip_blank();
    if cursor.at_line_end() {
        Ok(None)
    } else {
        Err("it takes no argument".into())
    }
}

fn time_unit<'a>(cursor: &mut Cursor<'a>) -> Result<(&'a str, i32), String> {
    cursor.skip_blank();
    let magnitude = cursor.number().ok_or("expected 1, 10 or 100")?;
    if !matches!(magnitude, "1" | "10" | "100") {
        return Err(format!(
            "`{magnitude}` is not 1, 10 or 100, the magnitudes a time unit may have"
        ));
    }
    cursor.skip_space();
    let unit = cursor
        .identifier()
        .ok_or("expected a time unit: s, ms, us, ns, ps or fs")?;
    let scale = TIME_UNITS
        .iter()
        .find(|&&(name, _)| name == unit)
        .map(|&(_, scale)| scale)
        .ok_or_else(|| format!("`{unit}` is not a time unit: s, ms, us, ns, ps or fs"))?;
    Ok((magnitude, scale))
}

fn log10(magnitude: &str) -> i32 {
    magnitude.len() as i32 - 1
}

fn timescale(cursor: &mut Cursor) -> Result<Option<String>, String> {
    let (unit_mag, unit) = time_unit(cursor)?;
    cursor.skip_blank();
    if cursor.at_line_end() || !cursor.eat(b'/') {
        return Err("expected `/` between the unit and the precision".into());
    }
    let (precision_mag, precision) = time_unit(cursor)?;
    cursor.skip_blank();
    if !cursor.at_line_end() {
        return Err("unexpected text after the precision".into());
    }
    if log10(precision_mag) + precision > log10(unit_mag) + unit {
        return Err("the precision is less precise than the unit".into());
    }
    Ok(None)
}

fn begin_keywords(cursor: &mut Cursor) -> Result<Option<String>, String> {
    cursor.skip_blank();
    let version = cursor
        .string()
        .ok_or("expected a version in quotes, as in \"1364-2005\"")?;
    let parts: Vec<&str> = version.split('-').collect();
    let well_formed = parts.len() == 2
        && matches!(parts[0], "1364" | "1800")
        && parts[1].len() == 4
        && parts[1].bytes().all(|b| b.is_ascii_digit());
    if !well_formed {
        return Err(format!(
            "`{version}` is not a standard version such as 1364-2005 or 1800-2017"
        ));
    }
    if KEYWORD_VERSIONS.contains(&version) {
        Ok(None)
    } else {
        Ok(Some(format!(
            "`{version}` names no keyword set this preprocessor knows; the latest is used"
        )))
    }
}

/// The deepest nesting of parentheses accepted in a pragma expression.
const MAX_PRAGMA_DEPTH: usize = 256;

fn pragma_expression(cursor: &mut Cursor, depth: usize) -> Result<(), String> {
    if depth > MAX_PRAGMA_DEPTH {
        return Err(format!(
            "a pragma expression nests deeper than {MAX_PRAGMA_DEPTH} levels"
        ));
    }
    cursor.skip_blank();
    match cursor.peek() {
        Some(b'(') => {
            cursor.bump();
            loop {
                cursor.skip_blank();
                if cursor.eat(b')') {
                    return Ok(());
                }
                pragma_expression(cursor, depth + 1)?;
                cursor.skip_blank();
                if cursor.eat(b',') {
                    continue;
                }
                if cursor.eat(b')') {
                    return Ok(());
                }
                return Err("expected `,` or `)` in a pragma expression".into());
            }
        }
        Some(b'"') => cursor
            .string()
            .map(|_| ())
            .ok_or_else(|| "unterminated string".into()),
        Some(b) if b.is_ascii_digit() => cursor
            .number()
            .map(|_| ())
            .ok_or_else(|| "bad number".into()),
        Some(b) if crate::scan::is_ident_start(b) => {
            cursor
                .identifier()
                .map(|_| ())
                .ok_or_else(|| "bad name".to_string())?;
            cursor.skip_space();
            if cursor.eat(b'=') {
                cursor.skip_space();
                match cursor.peek() {
                    Some(b'"') => cursor
                        .string()
                        .map(|_| ())
                        .ok_or_else(|| "unterminated string".into()),
                    Some(b) if b.is_ascii_digit() => cursor
                        .number()
                        .map(|_| ())
                        .ok_or_else(|| "bad number".into()),
                    Some(b) if crate::scan::is_ident_start(b) => cursor
                        .identifier()
                        .map(|_| ())
                        .ok_or_else(|| "bad name".into()),
                    _ => Err("expected a value after `=`".into()),
                }
            } else {
                Ok(())
            }
        }
        _ => Err("expected a name, a number, a string or a parenthesised list".into()),
    }
}

fn pragma(cursor: &mut Cursor) -> Result<Option<String>, String> {
    cursor.skip_blank();
    cursor.identifier().ok_or("expected the pragma's name")?;
    let mut first = true;
    loop {
        cursor.skip_blank();
        if cursor.at_line_end() {
            return Ok(None);
        }
        if !first && !cursor.eat(b',') {
            return Err("expected `,` or the end of the line after a pragma expression".into());
        }
        first = false;
        pragma_expression(cursor, 0)?;
    }
}

fn default_decay_time(cursor: &mut Cursor) -> Result<Option<String>, String> {
    cursor.skip_blank();
    match cursor.peek() {
        Some(b) if b.is_ascii_digit() => cursor
            .number()
            .map(|_| ())
            .ok_or_else(|| "bad number".into()),
        _ => word(cursor, &["infinite"], "`infinite`").map(|_| ()),
    }?;
    nothing(cursor)
}

fn default_trireg_strength(cursor: &mut Cursor) -> Result<Option<String>, String> {
    cursor.skip_blank();
    cursor.number().ok_or("expected an integer")?;
    nothing(cursor)
}

fn default_nettype(cursor: &mut Cursor) -> Result<Option<String>, String> {
    word(cursor, DEFAULT_NET_TYPES, "a net type")?;
    nothing(cursor)
}

fn unconnected_drive(cursor: &mut Cursor) -> Result<Option<String>, String> {
    word(cursor, &["pull0", "pull1"], "`pull0` or `pull1`")?;
    nothing(cursor)
}

/// Checks a directive the preprocessor passes through, reading it from the
/// cursor, which sits after the directive's name. The cursor stops after the
/// directive. The result is a warning to report for a well-formed directive
/// this preprocessor cannot honour, or an error saying what is malformed.
pub fn check(name: &str, cursor: &mut Cursor) -> Result<Option<String>, String> {
    match name {
        "timescale" => timescale(cursor),
        "begin_keywords" => begin_keywords(cursor),
        "pragma" => pragma(cursor),
        "default_decay_time" => default_decay_time(cursor),
        "default_trireg_strength" => default_trireg_strength(cursor),
        "default_nettype" => default_nettype(cursor),
        "unconnected_drive" => unconnected_drive(cursor),
        _ => nothing(cursor),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, text: &str) -> Result<Option<String>, String> {
        let mut cursor = Cursor::new(text, 0);
        crate::directive::check(name, &mut cursor)
    }

    #[test]
    fn timescales_need_a_finer_precision_and_powers_of_ten() {
        assert_eq!(check("timescale", " 1 ns / 1 ps"), Ok(None));
        assert_eq!(check("timescale", " 10 us / 100 ns /* x */"), Ok(None));
        assert_eq!(check("timescale", " 10 us / 100 ns /* a\nb */ x"), Ok(None));
        assert!(check("timescale", " 10 us /* a\nb */ / 100 ns").is_err());
        assert!(check("timescale", " 9 ns / 1 ps").is_err());
        assert!(check("timescale", " 1 ns / 10 ns").is_err());
        assert!(check("timescale", " 1 ns / 100 ns").is_err());
        assert_eq!(check("timescale", " 1 s / 1 ms"), Ok(None));
        assert!(check("timescale", " 1ns").is_err());
        assert!(check("timescale", " 1 ns / 1 ps extra").is_err());
    }

    #[test]
    fn the_directives_without_arguments_take_none() {
        assert_eq!(check("celldefine", ""), Ok(None));
        assert_eq!(check("celldefine", " // comment\n"), Ok(None));
        assert_eq!(check("celldefine", " /* a\nb */ module m;"), Ok(None));
        assert!(check("celldefine", " /* x */ pull0").is_err());
        assert!(check("nounconnected_drive", " pull0").is_err());
        assert!(check("unconnected_drive", " pull2").is_err());
        assert_eq!(check("unconnected_drive", " pull1"), Ok(None));
        assert!(check("default_nettype", " bogus").is_err());
        assert_eq!(check("default_nettype", " none"), Ok(None));
        assert_eq!(check("default_decay_time", " infinite"), Ok(None));
        assert_eq!(check("default_decay_time", " 50"), Ok(None));
        assert_eq!(check("default_trireg_strength", " 36"), Ok(None));
    }

    #[test]
    fn keywords_versions_and_pragmas() {
        assert_eq!(check("begin_keywords", " \"1364-2001\""), Ok(None));
        assert!(check("begin_keywords", " 1364-2001").is_err());
        assert!(check("begin_keywords", " \"next\"").is_err());
        assert!(check("begin_keywords", " \"1800-2050\"").unwrap().is_some());
        assert_eq!(
            check("pragma", " foo something, somethingelse = 7, \"abcdef\""),
            Ok(None)
        );
        assert_eq!(
            check("pragma", " foo ( hello, ( \"world\", pr = 4, \"gm\" ) ), a"),
            Ok(None)
        );
        assert!(check("pragma", "").is_err());
        assert!(check("pragma", " foo ;").is_err());
    }
}
