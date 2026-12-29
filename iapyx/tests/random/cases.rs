use iapyx::random::{Distribution, Distribution::*, Warning, Warning::*};

pub const SEEDS: [u32; 5] = [0, 1, u32::MAX, i32::MIN as u32, i32::MAX as u32];
pub const CALLS: [Distribution; 8] = [
    Random,
    Uniform { start: -8, end: 13 },
    Normal {
        mean: -3,
        deviation: 7,
    },
    Exponential { mean: 12 },
    Poisson { mean: 8 },
    ChiSquare { degrees: 7 },
    T { degrees: 5 },
    Erlang {
        stages: 3,
        mean: 12,
    },
];

// Each call starts from seed 1. Record both the integer result and seed bits,
// including for a parameter warning.
pub const EDGES: &[(Distribution, i32, u32, Option<Warning>)] = &[
    (Uniform { start: -4, end: -4 }, -4, 1, None),
    (Uniform { start: 3, end: -6 }, 3, 1, None),
    (
        Uniform {
            start: i32::MIN,
            end: i32::MAX,
        },
        -2_147_414_528,
        0x0001_0dce,
        None,
    ),
    (
        Uniform {
            start: -7,
            end: i32::MAX,
        },
        34553,
        0x0001_0dce,
        None,
    ),
    (
        Normal {
            mean: -3,
            deviation: 0,
        },
        -3,
        0x2e13_0a5d,
        None,
    ),
    (
        Normal {
            mean: -3,
            deviation: -7,
        },
        -7,
        0x2e13_0a5d,
        None,
    ),
    (Exponential { mean: 0 }, 0, 1, Some(NonPositiveMean)),
    (Exponential { mean: -1 }, 0, 1, Some(NonPositiveMean)),
    (Poisson { mean: 0 }, 0, 1, Some(NonPositiveMean)),
    (Poisson { mean: -1 }, 0, 1, Some(NonPositiveMean)),
    (ChiSquare { degrees: 4 }, 26, 0x1c59_83f7, None),
    (ChiSquare { degrees: 0 }, 0, 1, Some(NonPositiveDegrees)),
    (ChiSquare { degrees: -1 }, 0, 1, Some(NonPositiveDegrees)),
    (T { degrees: 4 }, 0, 0x2e13_0a5d, None),
    (T { degrees: 0 }, 0, 1, Some(NonPositiveDegrees)),
    (T { degrees: -1 }, 0, 1, Some(NonPositiveDegrees)),
    (
        Erlang {
            stages: 0,
            mean: 12,
        },
        0,
        1,
        Some(NonPositiveStages),
    ),
    (
        Erlang {
            stages: -1,
            mean: 12,
        },
        0,
        1,
        Some(NonPositiveStages),
    ),
    (
        Erlang { stages: 3, mean: 0 },
        0,
        0xc359_37cc,
        Some(NonPositiveMean),
    ),
    (
        Erlang {
            stages: 3,
            mean: -12,
        },
        -54,
        0xc359_37cc,
        Some(NonPositiveMean),
    ),
];

pub fn parse_pair(pair: &str) -> (i32, u32) {
    let (result, seed) = pair.split_once('/').expect("result/seed");
    (
        result.parse().unwrap(),
        u32::from_str_radix(seed, 16).unwrap(),
    )
}

pub fn pairs(text: &str) -> impl Iterator<Item = (i32, u32)> + '_ {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .flat_map(str::split_ascii_whitespace)
        .map(parse_pair)
}
