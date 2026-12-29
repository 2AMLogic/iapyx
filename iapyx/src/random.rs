//! Random draws over state the caller owns. See `docs/random-functions.md`.
//!
//! [`Distribution`] is the explicitly seeded legacy family (IEEE 1364-2005
//! §17.9 and IEEE 1800-2017 §20.15). Its draw order and conversions follow
//! §17.9.3 and Annex N respectively. [`Generator`] is the SystemVerilog
//! generator of a process or an object (IEEE 1800-2017 §18.13 and §18.14).

mod generator;

pub use generator::{Generator, InvalidState};

/// A legacy system function with its integer inputs, apart from the seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distribution {
    Random,
    Uniform { start: i32, end: i32 },
    Normal { mean: i32, deviation: i32 },
    Exponential { mean: i32 },
    Poisson { mean: i32 },
    ChiSquare { degrees: i32 },
    T { degrees: i32 },
    Erlang { stages: i32, mean: i32 },
}

/// A parameter outside the positive domain of §20.15.2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    NonPositiveMean,
    NonPositiveDegrees,
    NonPositiveStages,
}

/// The signed return value and any parameter warning for the HDL caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub value: i32,
    pub warning: Option<Warning>,
}

impl Distribution {
    /// Draw a signed result and update the caller's 32 seed bits in place.
    ///
    /// ```
    /// use iapyx::random::Distribution;
    ///
    /// let mut seed = 1;
    /// let draw = Distribution::Random.sample(&mut seed);
    /// assert_eq!((draw.value, seed), (-2_147_414_528, 0x0001_0dce));
    /// ```
    pub fn sample(self, seed: &mut u32) -> Sample {
        use Distribution::*;
        let (value, warning) = match self {
            Random => (uniform(seed, i32::MIN, i32::MAX), None),
            Uniform { start, end } => (uniform(seed, start, end), None),
            Normal { mean, deviation } => (
                rounded(standard_normal(seed) * f64::from(deviation) + f64::from(mean)),
                None,
            ),
            Exponential { mean } | Poisson { mean } if mean <= 0 => {
                (0, Some(Warning::NonPositiveMean))
            }
            Exponential { mean } => (rounded(-unit(seed).ln() * f64::from(mean)), None),
            Poisson { mean } => {
                let threshold = (-f64::from(mean)).exp();
                let mut product = unit(seed);
                let mut count = 0;
                while product > threshold {
                    product *= unit(seed);
                    count += 1;
                }
                (count, None)
            }
            ChiSquare { degrees } | T { degrees } if degrees <= 0 => {
                (0, Some(Warning::NonPositiveDegrees))
            }
            ChiSquare { degrees } => (rounded(chi_square(seed, degrees)), None),
            T { degrees } => {
                let scale = (chi_square(seed, degrees) / f64::from(degrees)).sqrt();
                (rounded(standard_normal(seed) / scale), None)
            }
            Erlang { stages, .. } if stages <= 0 => (0, Some(Warning::NonPositiveStages)),
            Erlang { stages, mean } => {
                let product = (0..stages).fold(1.0, |p, _| p * unit(seed));
                let draw = -f64::from(mean) * product.ln() / f64::from(stages);
                (
                    rounded(draw),
                    (mean <= 0).then_some(Warning::NonPositiveMean),
                )
            }
        };
        Sample { value, warning }
    }
}

// The top 23 seed bits supply the fraction of a binary32 number in [1, 2).
// Annex N.2 adds a relative 2^-23 correction before shifting the origin.
fn unit(seed: &mut u32) -> f64 {
    if *seed == 0 {
        *seed = 259_341_593;
    }
    *seed = seed.wrapping_mul(69_069).wrapping_add(1);
    let step = f64::from(f32::EPSILON);
    let fraction = f64::from(*seed >> 9) * step;
    fraction + (1.0 + fraction) * step
}

fn uniform(seed: &mut u32, start: i32, end: i32) -> i32 {
    if start >= end {
        return start;
    }
    let fraction = unit(seed);
    let lo = f64::from(start);
    let hi = f64::from(end);
    let draw = if end < i32::MAX {
        lo + (hi + 1.0 - lo) * fraction
    } else if start > i32::MIN {
        (lo - 1.0 + (hi - (lo - 1.0)) * fraction) + 1.0
    } else {
        // Annex N rescales the closed signed range to a width of 2^32.
        let across = lo + (hi - lo) * fraction;
        (across - lo) / (hi - lo) * 4_294_967_296.0 + lo
    };
    // Subtract one before truncating *every* negative draw, even an exact
    // integer. Rust's cast saturates if the C conversion is out of range.
    let integer = if draw < 0.0 { draw - 1.0 } else { draw };
    (integer as i32).clamp(start, end)
}

fn standard_normal(seed: &mut u32) -> f64 {
    loop {
        let x = 2.0 * unit(seed) - 1.0;
        let y = 2.0 * unit(seed) - 1.0;
        let radius_sq = x * x + y * y;
        if radius_sq > 0.0 && radius_sq < 1.0 {
            return x * (-2.0 * radius_sq.ln() / radius_sq).sqrt();
        }
    }
}

fn chi_square(seed: &mut u32, degrees: i32) -> f64 {
    let odd_term = if degrees % 2 == 1 {
        standard_normal(seed).powi(2)
    } else {
        0.0
    };
    (0..degrees / 2).fold(odd_term, |sum, _| sum - 2.0 * unit(seed).ln())
}

// Annex N rounds the magnitude with a half-unit bias and restores the sign.
fn rounded(draw: f64) -> i32 {
    (draw.abs() + 0.5).copysign(draw) as i32
}
