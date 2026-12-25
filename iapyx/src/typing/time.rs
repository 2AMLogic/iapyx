//! What typing does with the scale of time of a scope: its default and the
//! value of a time literal in it (IEEE 1364-2005 §2.5.2, §19.11; IEEE
//! 1800-2017 §3.14.2, §5.8). The types are the design's.

use crate::design::{Scale, TimeScale, TimeUnit};

impl TimeScale {
    /// The scale of a scope that declares none, `1ns / 1ps`. The standards
    /// leave the default to the tool: measured on the pinned pair, Verilator
    /// 5.054 keeps `10ns` as 10 000 and Icarus Verilog 13.0 as 0 (its
    /// default precision is one second). A driver sets its own through
    /// [`Options`](crate::typing::Options).
    pub const DEFAULT: Self = Self {
        unit: Scale {
            magnitude: 1,
            unit: TimeUnit::Ns,
        },
        precision: Scale {
            magnitude: 1,
            unit: TimeUnit::Ps,
        },
    };

    /// The scale with a precision no longer than its unit: a longer one is
    /// taken as the unit.
    pub(crate) fn coherent(mut self) -> Self {
        if self.precision.femtoseconds() > self.unit.femtoseconds() {
            self.precision = self.unit;
        }
        self
    }

    /// The value of a time literal in the unit of the scale, rounded to its
    /// precision: `1.5ns` is 1.5 at `1ns / 1ps`, and 1.0005ns is 1.001
    /// (IEEE 1800-2017 §5.8). The value is a real; a `time` target takes its
    /// integer part rounded when it is assigned.
    pub fn in_unit(&self, number: f64, unit: TimeUnit) -> f64 {
        let in_precision = self.in_precision(number, unit);
        let seconds_per_unit =
            |scale: Scale| f64::from(scale.magnitude) * 10f64.powi(scale.unit.exponent());
        in_precision * seconds_per_unit(self.precision) / seconds_per_unit(self.unit)
    }

    /// The value of a time literal in units of the precision: `10ns` is
    /// 10 000 at `1ns / 1ps`. A fraction of a precision unit rounds half
    /// away from zero, as a real assigned to an integer does.
    pub fn in_precision(&self, number: f64, unit: TimeUnit) -> f64 {
        let powers = 10f64.powi(unit.exponent() - self.precision.unit.exponent());
        let scaled = number * powers / f64::from(self.precision.magnitude);
        if scaled < 0.0 {
            (scaled - 0.5).ceil()
        } else {
            (scaled + 0.5).floor()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::design::{Scale, TimeScale, TimeUnit};

    fn scale(unit: &str, precision: &str) -> TimeScale {
        TimeScale {
            unit: Scale::parse(unit).unwrap(),
            precision: Scale::parse(precision).unwrap(),
        }
    }

    #[test]
    fn a_time_literal_is_scaled_to_the_precision() {
        let coarse = scale("1ns", "10ps");
        assert_eq!(coarse.in_precision(10.0, TimeUnit::Ns), 1_000.0);
        assert_eq!(coarse.in_precision(1.0, TimeUnit::Ns), 100.0);
        assert_eq!(coarse.in_precision(25.0, TimeUnit::Ps), 3.0);
        let fine = scale("1ns", "1ps");
        assert_eq!(fine, TimeScale::DEFAULT);
        assert_eq!(fine.in_precision(10.0, TimeUnit::Ns), 10_000.0);
        assert_eq!(fine.in_precision(2.5, TimeUnit::Ps), 3.0);
        assert_eq!(fine.in_precision(-2.5, TimeUnit::Ps), -3.0);
        let seconds = scale("1s", "1s");
        assert_eq!(seconds.in_precision(10.0, TimeUnit::Ns), 0.0);
    }

    #[test]
    fn a_precision_longer_than_the_unit_is_taken_as_the_unit() {
        assert_eq!(scale("1ns", "10ns").coherent(), scale("1ns", "1ns"));
        assert_eq!(scale("10ns", "1ns").coherent(), scale("10ns", "1ns"));
    }
}
