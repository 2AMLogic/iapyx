//! Fixed checks for both CI architectures, independent of installed simulators.
#[path = "random/cases.rs"]
mod cases;

use cases::{pairs, CALLS, EDGES, SEEDS};
use iapyx::random::{Distribution::*, Sample};

#[test]
fn each_draw_matches_its_standard_result_and_seed() {
    let mut expected = pairs(include_str!("random/ieee-vectors.txt"));
    for call in CALLS {
        for initial in SEEDS {
            let mut seed = initial;
            for index in 0..128 {
                let sample = call.sample(&mut seed);
                let (value, next) = expected.next().expect("128 pairs per stream");
                assert_eq!(
                    (sample, seed),
                    (
                        Sample {
                            value,
                            warning: None
                        },
                        next
                    ),
                    "{call:?} from {initial:08x}, draw {index}"
                );
            }
        }
    }
    assert_eq!(expected.next(), None);
}

#[test]
fn parameter_boundaries() {
    for &(call, value, next, warning) in EDGES {
        let mut seed = 1;
        assert_eq!(
            call.sample(&mut seed),
            Sample { value, warning },
            "{call:?}"
        );
        assert_eq!(seed, next, "{call:?}");
    }
}

#[test]
fn conversions_and_zero_in_the_middle_of_a_stream() {
    let mut seed = 0x5a1d_58fb;
    assert_eq!(Random.sample(&mut seed).value, -2_147_483_137);
    assert_eq!(seed, 0);
    assert_eq!(Random.sample(&mut seed).value, 303_379_748);
    assert_eq!(seed, 0x9215_3206);

    // The corrected uniform fraction can exceed one. Converting the draw
    // to a 32-bit C long is then out of range. iapyx saturates.
    let mut seed = 0xb43a_b1f6;
    assert_eq!(Random.sample(&mut seed).value, i32::MAX);
    assert_eq!(seed, u32::MAX);
}

#[test]
fn erlang_product_underflow_has_a_defined_integer_conversion() {
    // The product has rounded to zero long before the last draw. Its
    // logarithm gives an infinity, or NaN when scaled by a zero mean.
    for (mean, value) in [(1, i32::MAX), (-1, i32::MIN), (0, 0)] {
        let mut seed = 1;
        let result = Erlang { stages: 2048, mean }.sample(&mut seed);
        assert_eq!(result.value, value);
        assert_eq!(seed, 0x41d0_f801);
    }
}

#[test]
fn mixed_streams_replay_independently() {
    fn draws(mut seed: u32) -> Vec<(i32, u32)> {
        CALLS
            .iter()
            .map(|call| (call.sample(&mut seed).value, seed))
            .collect()
    }
    let first = [
        (-2_147_414_528, 0x0001_0dce),
        (-6, 0x1c59_83f7),
        (1, 0x2e13_0a5d),
        (1, 0xe723_057a),
        (8, 0x22dc_176b),
        (5, 0x9e3c_9a7c),
        (1, 0x8069_3c54),
        (13, 0x18c3_71db),
    ];
    assert_eq!(draws(1), first);
    let second = draws(0);
    let (mut a, mut b) = (1, 0);
    for (i, call) in CALLS.iter().enumerate() {
        assert_eq!((call.sample(&mut a).value, a), first[i]);
        assert_eq!((call.sample(&mut b).value, b), second[i]);
    }
}
