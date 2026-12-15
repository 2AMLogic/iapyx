#[cfg(any(feature = "jit", feature = "aot"))]
use kernel_exec_proto::Body;
use kernel_exec_proto::{model, Design, Engine, Lanes, Op, Rng};

fn run_model(design: &Design, init: &[Vec<model::Value>], cycles: u64) -> Vec<Vec<model::Value>> {
    let mut m = model::Model {
        state: init.to_vec(),
    };
    for _ in 0..cycles {
        m.step(design);
    }
    m.state
}

fn run_interpreter(
    design: &Design,
    lanes: Lanes,
    init: &[Vec<model::Value>],
    cycles: u64,
) -> Engine {
    let (mut engine, _) = Engine::interpreter(design, lanes);
    engine.set_state(&model::to_planes(init, lanes, design.width));
    engine.run(cycles);
    engine
}

#[test]
fn interpreter_matches_the_bit_at_a_time_model() {
    for lanes in [Lanes::One, Lanes::SixtyFour] {
        for width in [1usize, 7, 32, 64] {
            for seed in 1..6u64 {
                let design = kernel_exec_proto::design(8, width, seed);
                let mut rng = Rng::new(seed * 31 + width as u64);
                let init = model::initial(&design, lanes.count(), &mut rng);
                let cycles = 25;
                let engine = run_interpreter(&design, lanes, &init, cycles);
                let expected = run_model(&design, &init, cycles);
                let got = model::from_planes(&engine.state, lanes, width, design.nvars);
                assert_eq!(got, expected, "lanes={lanes:?} width={width} seed={seed}");
            }
        }
    }
}

#[test]
fn engine_wakes_clocked_processes_every_clock_and_the_rest_only_on_change() {
    let design = kernel_exec_proto::design(16, 32, 3);
    let clocked = 16u64;
    let total = design.processes.len() as u64;
    let (mut engine, _) = Engine::interpreter(&design, Lanes::One);
    engine.run(10);
    assert_eq!(
        engine.state[design.nvars], 0,
        "clock toggles an even number of times"
    );
    assert!(
        (10 * clocked..=10 * total).contains(&engine.evaluations),
        "{} evaluations",
        engine.evaluations
    );
    assert_eq!(engine.rounds % 10, 0);
}

#[test]
fn design_exercises_every_op() {
    let design = kernel_exec_proto::design(8, 8, 1);
    let mut kinds = std::collections::BTreeSet::new();
    for p in &design.processes {
        for op in &p.body {
            kinds.insert(match op {
                Op::Const { .. } => "const",
                Op::Load { .. } => "load",
                Op::And { .. } => "and",
                Op::Or { .. } => "or",
                Op::Xor { .. } => "xor",
                Op::Not { .. } => "not",
                Op::Add { .. } => "add",
                Op::Eq { .. } => "eq",
                Op::Mux { .. } => "mux",
                Op::Store { .. } => "store",
            });
        }
    }
    let kinds: Vec<_> = kinds.into_iter().collect();
    assert_eq!(
        kinds,
        vec!["add", "and", "const", "eq", "load", "mux", "not", "or", "store", "xor"]
    );
}

#[test]
fn planes_round_trip_every_four_state_digit() {
    let digits = [model::ZERO, model::ONE, model::X, model::Z];
    let mut rng = Rng::new(5);
    let lanes = Lanes::SixtyFour;
    let width = 3;
    let init: Vec<Vec<model::Value>> = (0..2)
        .map(|_| {
            (0..64)
                .map(|_| (0..width).map(|_| digits[rng.below(4)]).collect())
                .collect()
        })
        .collect();
    let planes = model::to_planes(&init, lanes, width);
    assert_eq!(model::from_planes(&planes, lanes, width, 2), init);
    let lanes = Lanes::One;
    let one = vec![vec![(0..8).map(|_| digits[rng.below(4)]).collect()]];
    let planes = model::to_planes(&one, lanes, 8);
    assert_eq!(model::from_planes(&planes, lanes, 8, 1), one);
}

#[cfg(any(feature = "jit", feature = "aot"))]
fn native_cases() -> Vec<(Lanes, usize, u64)> {
    let mut v = Vec::new();
    for lanes in [Lanes::One, Lanes::SixtyFour] {
        for width in [1usize, 5, 32, 64] {
            for seed in 1..4u64 {
                v.push((lanes, width, seed));
            }
        }
    }
    v
}

#[cfg(any(feature = "jit", feature = "aot"))]
fn compare_with_interpreter(
    design: &Design,
    lanes: Lanes,
    init: &[Vec<model::Value>],
    bodies: Vec<Body>,
) {
    let cycles = 40;
    let reference = run_interpreter(design, lanes, init, cycles);
    let mut engine = Engine::new(design, lanes);
    engine.set_state(&model::to_planes(init, lanes, design.width));
    engine.install(bodies);
    engine.run(cycles);
    assert_eq!(engine.state, reference.state);
    let expected = run_model(design, init, cycles);
    let got = model::from_planes(&engine.state, lanes, design.width, design.nvars);
    assert_eq!(got, expected);
}

#[cfg(feature = "jit")]
#[test]
fn jit_matches_the_interpreter_and_the_model() {
    for (lanes, width, seed) in native_cases() {
        let design = kernel_exec_proto::design(8, width, seed);
        let mut rng = Rng::new(seed * 17 + width as u64);
        let init = model::initial(&design, lanes.count(), &mut rng);
        let (jit, _) = kernel_exec_proto::jit::compile(&design, lanes).expect("jit");
        let bodies = jit.fns.iter().map(|&f| Body::Native(f)).collect();
        compare_with_interpreter(&design, lanes, &init, bodies);
    }
}

#[cfg(feature = "aot")]
#[test]
fn aot_matches_the_interpreter_and_the_model() {
    for (lanes, width, seed) in native_cases() {
        let design = kernel_exec_proto::design(8, width, seed);
        let mut rng = Rng::new(seed * 23 + width as u64);
        let init = model::initial(&design, lanes.count(), &mut rng);
        let (aot, _) = kernel_exec_proto::aot::compile(&design, lanes).expect("aot");
        let bodies = aot.fns.iter().map(|&f| Body::Native(f)).collect();
        compare_with_interpreter(&design, lanes, &init, bodies);
    }
}
