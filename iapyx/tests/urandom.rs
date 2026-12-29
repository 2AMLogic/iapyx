//! `$urandom`, `$urandom_range` and generator seeding. The sequence is
//! implementation-specific, so these are fixed checks for both CI
//! architectures with no reference simulator. The expected numbers were
//! calculated apart from the Rust code, from the definition of SplitMix64.

use iapyx::random::{Generator, InvalidState};

fn draws(generator: &mut Generator, count: usize) -> Vec<u32> {
    (0..count).map(|_| generator.urandom(None)).collect()
}

fn ranged(generator: &mut Generator, max: u32, min: Option<u32>, count: usize) -> Vec<u32> {
    (0..count)
        .map(|_| generator.urandom_range(max, min))
        .collect()
}

#[rustfmt::skip]
const STREAMS: [(u32, [u32; 8]); 5] = [
    (0, [0xe220_a839, 0x6e78_9e6a, 0x06c4_5d18, 0xf88b_b8a8,
         0x1b39_896a, 0x53cb_9f0c, 0x2c82_9abe, 0xc584_133a]),
    (1, [0x910a_2dec, 0xbeeb_8da1, 0xf893_a2ee, 0x71c1_8690,
         0x71bb_54d8, 0xc34d_0bff, 0xe099_ec6c, 0x85e7_bb0f]),
    (0x7fff_ffff, [0x61fa_36a6, 0x097a_775b, 0x6536_e03c, 0xdf32_f1e1,
                   0xb926_fee8, 0x56d9_7624, 0xee24_759f, 0x3b5e_61d2]),
    (0x8000_0000, [0x2549_3cc6, 0xf884_5bb4, 0xe2c3_5cdf, 0x4f56_e175,
                   0x994d_794f, 0x3f07_ce2e, 0xefc8_2143, 0xe17f_557a]),
    (0xffff_ffff, [0x73b1_3ba2, 0x6120_4305, 0xee4a_c9ff, 0x12f4_eeb7,
                   0xb710_38b0, 0xfb51_b807, 0x73c4_2195, 0xbe65_e3c1]),
];

#[test]
fn draws_from_a_fixed_seed() {
    for (seed, expected) in STREAMS {
        assert_eq!(draws(&mut Generator::new(seed), 8), expected, "{seed:08x}");
    }
}

#[test]
fn a_seeded_call_restarts_the_stream() {
    for (seed, expected) in STREAMS {
        let mut generator = Generator::new(12345);
        draws(&mut generator, 3);
        assert_eq!(generator.urandom(Some(seed)), expected[0]);
        assert_eq!(draws(&mut generator, 7), expected[1..]);
    }
}

#[test]
fn range_bounds() {
    let mut generator = Generator::new(1);
    let expected = [6, 7, 0, 4, 0, 3, 6, 1, 2, 4, 9, 5];
    assert_eq!(ranged(&mut generator, 9, None, 12), expected);
    for min in [Some(0), None] {
        assert_eq!(ranged(&mut Generator::new(1), 9, min, 12), expected);
    }
    // Reversed bounds are the same range.
    assert_eq!(
        ranged(&mut Generator::new(5), 3, Some(17), 100),
        ranged(&mut Generator::new(5), 17, Some(3), 100)
    );
    // Both endpoints occur, and nothing outside them.
    for (low, high) in [
        (0, 1),
        (10, 13),
        (0x7fff_fffe, 0x8000_0001),
        (u32::MAX - 3, u32::MAX),
    ] {
        let mut seen = ranged(&mut Generator::new(1), high, Some(low), 200);
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, (low..=high).collect::<Vec<_>>());
    }
}

#[test]
fn equal_bounds_take_one_draw() {
    for bound in [0, 7, u32::MAX] {
        let mut generator = Generator::new(1);
        assert_eq!(generator.urandom_range(bound, Some(bound)), bound);
        assert_eq!(generator.urandom(None), STREAMS[1].1[1]);
    }
    assert_eq!(Generator::new(1).urandom_range(0, None), 0);
}

#[test]
fn the_whole_32_bit_range_is_the_raw_draw() {
    for (max, min) in [(u32::MAX, 0), (0, u32::MAX)] {
        for (seed, expected) in STREAMS {
            let mut generator = Generator::new(seed);
            assert_eq!(ranged(&mut generator, max, Some(min), 8), expected);
        }
    }
}

#[test]
fn rejected_draws_are_replaced() {
    // Three quarters of the 32-bit values: a quarter of the draws is
    // rejected, so eight results take more than eight draws.
    let mut generator = Generator::new(1);
    assert_eq!(
        ranged(&mut generator, 0xbfff_ffff, None, 8),
        [
            2_433_363_436,
            3_203_108_257,
            1_908_508_304,
            1_908_102_360,
            2_246_556_431,
            1_226_250_462,
            1_735_777_399,
            2_600_260_685
        ]
    );
    assert_eq!(generator.get_randstate(), "6a99b4b1f77dd0fd");
}

fn frequencies<const BINS: usize>(max: u32, bin: impl Fn(u32) -> u32) -> [u32; BINS] {
    let mut generator = Generator::new(1);
    let mut counts = [0; BINS];
    for _ in 0..100_000 {
        counts[bin(generator.urandom_range(max, None)) as usize] += 1;
    }
    counts
}

#[test]
fn frequencies_from_a_fixed_seed() {
    // 100000 draws over ten values expect 10000 each, with a standard
    // deviation of 95. The tolerance is 400, over four deviations.
    for count in frequencies::<10>(9, |value| value) {
        assert!(count.abs_diff(10_000) <= 400, "{count}");
    }
    // Over 3 * 2^30 values, a plain remainder would put half of the draws
    // in the first third. Each third expects 33333, with a standard
    // deviation of 149. The tolerance is 600, over four deviations.
    for count in frequencies::<3>(0xbfff_ffff, |value| value >> 30) {
        assert!(count.abs_diff(33_333) <= 600, "{count}");
    }
}

#[test]
fn children_are_seeded_in_creation_order() {
    let mut initialization = Generator::new(1);
    let mut parent = initialization.spawn();
    // The first static process takes the first draw of the initialization
    // generator as its seed.
    assert_eq!(parent, Generator::new(STREAMS[1].1[0]));

    // The stream of that seed, which the parent hands out in order.
    let stream = [
        0x44d9_3ad5,
        0x94a8_98cf,
        0xc4dc_9722,
        0xc2fc_913f,
        0xb7c4_2762,
    ];
    assert_eq!(draws(&mut parent.clone(), 5), stream);

    // Interleaved: a process, an object, a process of the child, a draw of
    // the parent, and another process and object.
    let mut child = parent.spawn();
    let mut object = parent.spawn();
    let mut nested = child.spawn();
    assert_eq!(parent.urandom(None), stream[2]);
    let mut second_child = parent.spawn();
    let mut second_object = parent.spawn();

    // The nested process took the first draw of the child, not of its
    // grandparent.
    assert_eq!(nested, Generator::new(0x6735_4f0f));
    assert_eq!(nested.urandom(None), 0xebf7_f6af);
    assert_eq!(child.urandom(None), 0x202e_7cee);
    assert_eq!(object, Generator::new(stream[1]));
    assert_eq!(second_child, Generator::new(stream[3]));
    assert_eq!(second_object, Generator::new(stream[4]));
    assert_eq!(object.urandom(None), 0x5dc4_5a02);
    assert_eq!(second_child.urandom(None), 0x5610_7d69);
    assert_eq!(second_object.urandom(None), 0x9391_8cbc);
}

#[test]
fn srandom_and_randstate_replay() {
    let mut initialization = Generator::new(1);
    let process = initialization.spawn();
    // A static object, and a process and an object made by a process.
    let object = initialization.spawn();
    let dynamic = process.clone().spawn();
    for mut generator in [process, object, dynamic] {
        draws(&mut generator, 3);
        generator.srandom(0x8000_0000);
        assert_eq!(draws(&mut generator, 8), STREAMS[3].1);

        let state = generator.get_randstate();
        assert_eq!(state.len(), 16);
        let first = (draws(&mut generator, 20), generator.spawn());
        generator.set_randstate(&state).unwrap();
        assert_eq!((draws(&mut generator, 20), generator.spawn()), first);
        // A state moves to any other generator.
        let mut other = Generator::new(99);
        other.set_randstate(&state.to_uppercase()).unwrap();
        assert_eq!(draws(&mut other, 20), first.0);
    }
}

#[test]
fn a_malformed_state_is_refused_and_changes_nothing() {
    let mut generator = Generator::new(1);
    for state in [
        "",
        "1",
        "+000000000000001",
        "000000000000000g",
        "00000000000000001",
        "00000000000000é",
    ] {
        assert_eq!(
            generator.set_randstate(state),
            Err(InvalidState),
            "{state:?}"
        );
    }
    assert_eq!(generator, Generator::new(1));
}

#[test]
fn siblings_keep_their_streams() {
    let family = |count: usize, extra: usize| -> Vec<Vec<u32>> {
        let mut parent = Generator::new(7);
        let mut children: Vec<_> = (0..count).map(|_| parent.spawn()).collect();
        draws(&mut children[0], extra);
        children[1..]
            .iter_mut()
            .map(|child| draws(child, 16))
            .collect()
    };
    let three = family(3, 0);
    assert_ne!(three[0], three[1]);
    assert_eq!(family(3, 1000), three);
    assert_eq!(family(4, 0)[..2], three);

    // Appending a child leaves the first one too.
    let first = |count: usize| {
        let mut parent = Generator::new(7);
        let mut children: Vec<_> = (0..count).map(|_| parent.spawn()).collect();
        draws(&mut children[0], 16)
    };
    assert_eq!(first(4), first(1));
}
