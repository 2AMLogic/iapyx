//! Time units and scales: the `10ns` of a time literal and the `1ns / 1ps`
//! of a `timescale` directive or a `timeunit` declaration (IEEE 1364-2005
//! §2.5.2, §19.11; IEEE 1800-2017 §3.14.2, §5.8).

use std::fmt;

/// A unit of time: a power of ten of a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeUnit(i8);

impl TimeUnit {
    pub const SECOND: Self = Self(0);
    pub const MILLISECOND: Self = Self(-3);
    pub const MICROSECOND: Self = Self(-6);
    pub const NANOSECOND: Self = Self(-9);
    pub const PICOSECOND: Self = Self(-12);
    pub const FEMTOSECOND: Self = Self(-15);

    /// The unit a time literal or a `timescale` writes: `s`, `ms`, `us`,
    /// `ns`, `ps` or `fs`, in either case.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(Self::from_design(crate::design::TimeUnit::parse(
            &name.to_ascii_lowercase(),
        )?))
    }

    /// A unit of the design as a unit of typing: the same power of ten of a
    /// second.
    pub(crate) fn from_design(unit: crate::design::TimeUnit) -> Self {
        Self(unit.exponent() as i8)
    }

    /// The unit as a time literal spells it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SECOND => "s",
            Self::MILLISECOND => "ms",
            Self::MICROSECOND => "us",
            Self::NANOSECOND => "ns",
            Self::PICOSECOND => "ps",
            _ => "fs",
        }
    }

    /// The power of ten of a second the unit is.
    pub const fn exponent(self) -> i32 {
        self.0 as i32
    }
}

impl fmt::Display for TimeUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One, ten or a hundred of a unit: what the two parts of a scale are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Measure {
    pub magnitude: u32,
    pub unit: TimeUnit,
}

impl fmt::Display for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.magnitude, self.unit)
    }
}

/// The scale of time of a scope: its unit and its precision, the unit the
/// simulation keeps time in. A time literal is so many precision units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TimeScale {
    pub unit: Measure,
    pub precision: Measure,
}

impl TimeScale {
    /// The scale of a scope that declares none. The standards leave the
    /// default to the tool: measured on the pinned pair, Verilator 5.054
    /// keeps `10ns` as 10 000 and Icarus Verilog 13.0 as 0 (its default
    /// precision is one second). A driver sets its own through
    /// [`Options`](crate::typing::Options).
    pub const DEFAULT: Self = Self {
        unit: Measure {
            magnitude: 1,
            unit: TimeUnit::NANOSECOND,
        },
        precision: Measure {
            magnitude: 1,
            unit: TimeUnit::PICOSECOND,
        },
    };

    /// The unit and the precision from the text of a `timescale` directive's
    /// value (`1ns / 10ps`) or of a `timeunit` declaration. Each part is
    /// `1`, `10` or `100` of a unit; a precision may be omitted and is then
    /// the unit. `None` when the text is not such a scale, or when the
    /// precision is coarser than the unit.
    pub fn parse(value: &str) -> Option<Self> {
        let (unit, precision) = match value.split_once('/') {
            Some((unit, precision)) => (
                parse_measure(unit.trim())?,
                parse_measure(precision.trim())?,
            ),
            None => {
                let unit = parse_measure(value.trim())?;
                (unit, unit)
            }
        };
        if level(precision) > level(unit) {
            return None;
        }
        Some(Self { unit, precision })
    }

    /// The value of a time literal in the unit of the scale, rounded to its
    /// precision: `1.5ns` is 1.5 at `1ns / 1ps`, and 1.0005ns is 1.001
    /// (IEEE 1800-2017 §5.8). The value is a real; a `time` target takes its
    /// integer part rounded when it is assigned.
    pub fn in_unit(&self, number: f64, unit: TimeUnit) -> f64 {
        let in_precision = self.in_precision(number, unit);
        let seconds_per_unit =
            |measure: Measure| f64::from(measure.magnitude) * 10f64.powi(measure.unit.exponent());
        in_precision * seconds_per_unit(self.precision) / seconds_per_unit(self.unit)
    }

    /// The value of a time literal in units of the precision: `10ns` is
    /// 10 000 at `1ns / 1ps`. A fraction of a precision unit rounds half
    /// away from zero, as a real assigned to an integer does.
    pub fn in_precision(&self, number: f64, unit: TimeUnit) -> f64 {
        let powers = 10f64.powi(unit.exponent() - self.precision.unit.exponent());
        let scaled = number * powers / self.precision.magnitude as f64;
        if scaled < 0.0 {
            (scaled - 0.5).ceil()
        } else {
            (scaled + 0.5).floor()
        }
    }
}

/// Where a measure sits on the scale of ten seconds: `1ns` is -9, `10ns`
/// is -8. A longer time is a larger level.
fn level(measure: Measure) -> i32 {
    let magnitude = match measure.magnitude {
        1 => 0,
        10 => 1,
        _ => 2,
    };
    measure.unit.exponent() + magnitude
}

/// `1`, `1.0`, `10` or `100` of a unit: the value of a `timeunit` or a
/// `timeprecision` declaration.
pub fn measure(text: &str) -> Option<Measure> {
    parse_measure(text.trim())
}

/// `1`, `1.0`, `10` or `100` of a unit.
fn parse_measure(text: &str) -> Option<Measure> {
    let digits: String = text
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let unit = TimeUnit::from_name(text[digits.len()..].trim())?;
    let magnitude: f64 = digits.trim_end_matches('.').parse().ok()?;
    let magnitude = match magnitude {
        1.0 => 1,
        10.0 => 10,
        100.0 => 100,
        _ => return None,
    };
    Some(Measure { magnitude, unit })
}

impl TimeScale {
    /// The scale after a `timeunit` or `timeprecision` declaration of the
    /// scope: the declaration changes its own part and leaves the other
    /// (IEEE 1800-2017 §3.14.2).
    pub fn after(&self, declaration: &iapyx_syntax::ast::TimeunitDecl) -> Option<Self> {
        let mut scale = *self;
        match declaration.keyword() {
            Some("timeunit") => {
                scale.unit = measure(declaration.unit()?)?;
                // A timeunit without a precision sets both (§3.14.2).
                scale.precision = declaration
                    .precision()
                    .and_then(measure)
                    .unwrap_or(scale.unit);
            }
            Some("timeprecision") => scale.precision = measure(declaration.unit()?)?,
            _ => return None,
        }
        (level(scale.precision) <= level(scale.unit)).then_some(scale)
    }
}

impl fmt::Display for TimeScale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.unit == self.precision {
            write!(f, "{}", self.unit)
        } else {
            write!(f, "{}/{}", self.unit, self.precision)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Measure, TimeScale, TimeUnit};
    use crate::design::TimeUnit as DesignUnit;

    #[test]
    fn a_time_literal_is_scaled_to_the_precision() {
        let scale = TimeScale::parse("1ns / 10ps").unwrap();
        assert_eq!(
            scale.precision,
            Measure {
                magnitude: 10,
                unit: TimeUnit::PICOSECOND
            }
        );
        assert_eq!(scale.in_precision(10.0, TimeUnit::NANOSECOND), 1_000.0);
        assert_eq!(scale.in_precision(1.0, TimeUnit::NANOSECOND), 100.0);
        assert_eq!(scale.in_precision(25.0, TimeUnit::PICOSECOND), 3.0);
        let fine = TimeScale::parse("1ns/1ps").unwrap();
        assert_eq!(fine.in_precision(10.0, TimeUnit::NANOSECOND), 10_000.0);
        assert_eq!(fine.in_precision(2.5, TimeUnit::PICOSECOND), 3.0);
        assert_eq!(fine.in_precision(-2.5, TimeUnit::PICOSECOND), -3.0);
        let seconds = TimeScale::parse("1s/1s").unwrap();
        assert_eq!(seconds.in_precision(10.0, TimeUnit::NANOSECOND), 0.0);
        let unit_only = TimeScale::parse("1ns").unwrap();
        assert_eq!(unit_only.precision, unit_only.unit);
        assert_eq!(TimeScale::DEFAULT.to_string(), "1ns/1ps");
        assert_eq!(
            TimeScale::parse("100us/10ns").unwrap().to_string(),
            "100us/10ns"
        );
    }

    #[test]
    fn what_a_scale_may_be() {
        assert!(TimeScale::parse("1ps/1ns").is_none());
        assert!(TimeScale::parse("10ns/1ns").is_some());
        assert!(TimeScale::parse("1ns/10ns").is_none());
        assert!(TimeScale::parse("2ns/1ps").is_none());
        assert!(TimeScale::parse("1ns/1xs").is_none());
        assert!(TimeScale::parse("ns").is_none());
        assert_eq!(TimeScale::parse("1s").unwrap().to_string(), "1s");
        assert_eq!(TimeUnit::from_name("FS"), Some(TimeUnit::FEMTOSECOND));
        assert_eq!(TimeUnit::from_name("ys"), None);
        assert_eq!(TimeUnit::SECOND.exponent(), 0);
        assert!(TimeUnit::FEMTOSECOND < TimeUnit::PICOSECOND);
    }

    #[test]
    fn a_unit_name_reads_in_either_case() {
        let units = [
            ("s", TimeUnit::SECOND),
            ("ms", TimeUnit::MILLISECOND),
            ("us", TimeUnit::MICROSECOND),
            ("ns", TimeUnit::NANOSECOND),
            ("ps", TimeUnit::PICOSECOND),
            ("fs", TimeUnit::FEMTOSECOND),
        ];
        for (name, unit) in units {
            let capitalized = format!("{}{}", name[..1].to_ascii_uppercase(), &name[1..]);
            assert_eq!(TimeUnit::from_name(name), Some(unit));
            assert_eq!(TimeUnit::from_name(&name.to_ascii_uppercase()), Some(unit));
            assert_eq!(TimeUnit::from_name(&capitalized), Some(unit));
            assert_eq!(unit.name(), name);
        }
        for unknown in ["", "n", "sec", "ys", "YS", "ns "] {
            assert_eq!(TimeUnit::from_name(unknown), None);
        }
    }

    #[test]
    fn a_design_unit_keeps_its_exponent() {
        let units = [
            (DesignUnit::S, TimeUnit::SECOND),
            (DesignUnit::Ms, TimeUnit::MILLISECOND),
            (DesignUnit::Us, TimeUnit::MICROSECOND),
            (DesignUnit::Ns, TimeUnit::NANOSECOND),
            (DesignUnit::Ps, TimeUnit::PICOSECOND),
            (DesignUnit::Fs, TimeUnit::FEMTOSECOND),
        ];
        for (design, unit) in units {
            assert_eq!(TimeUnit::from_design(design), unit);
            assert_eq!(unit.exponent(), design.exponent());
            assert_eq!(unit.name(), design.name());
        }
    }
}
