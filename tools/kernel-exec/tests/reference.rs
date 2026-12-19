#[cfg(any(feature = "jit", feature = "aot"))]
use kernel_exec_proto::NativeCode;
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
                let got = model::from_planes(engine.state(), lanes, width, design.nvars);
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
        engine.state()[design.nvars],
        0,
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
    code: NativeCode,
) {
    let cycles = 40;
    let reference = run_interpreter(design, lanes, init, cycles);
    let mut engine = Engine::native(design, lanes, code).expect("layout matches");
    engine.set_state(&model::to_planes(init, lanes, design.width));
    engine.run(cycles);
    assert_eq!(engine.state(), reference.state());
    let expected = run_model(design, init, cycles);
    let got = model::from_planes(engine.state(), lanes, design.width, design.nvars);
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
        compare_with_interpreter(&design, lanes, &init, jit.into_code());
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
        compare_with_interpreter(&design, lanes, &init, aot.into_code());
    }
}

// ---- Direct regression cases for four-state operators (review of #47) -----
//
// Digit encoding in the planes is (x, v): 0 = (0,0), 1 = (0,1), X = (1,1),
// Z = (1,0). Expected values below were checked against Icarus Verilog 13.0
// (`==` with a known mismatch, and `?:` with a selected or agreeing Z).

fn op_design(width: usize, body: Vec<Op>) -> Design {
    use kernel_exec_proto::{Process, Var};
    Design {
        width,
        nvars: 2,
        processes: vec![Process {
            sens: vec![Var(0)],
            nregs: 5,
            outs: vec![Var(1)],
            body,
        }],
    }
}

/// The (x, v) digit of `var` bit `bit` in `lane` (state layout: x plane, then
/// v plane, each `nvars * nwords` words).
fn digit(
    engine: &Engine,
    lanes: Lanes,
    width: usize,
    var: usize,
    bit: usize,
    lane: usize,
) -> (u64, u64) {
    let nvars = 2;
    let nwords = lanes.words(width);
    let (word, shift) = match lanes {
        Lanes::One => (0, bit),
        Lanes::SixtyFour => (bit, lane),
    };
    let x = engine.state()[var * nwords + word] >> shift & 1;
    let v = engine.state()[(nvars + var) * nwords + word] >> shift & 1;
    (x, v)
}

fn eq_case(lanes: Lanes, engine_for: &dyn Fn(&Design, Lanes) -> Engine) -> Vec<(u64, u64)> {
    use kernel_exec_proto::Reg;
    // 2'b0x == 2'b10
    let body = vec![
        Op::Const {
            dst: Reg(0),
            v: 0b01,
            x: 0b01,
        },
        Op::Const {
            dst: Reg(1),
            v: 0b10,
            x: 0,
        },
        Op::Eq {
            dst: Reg(2),
            a: Reg(0),
            b: Reg(1),
        },
        Op::Store {
            var: kernel_exec_proto::Var(1),
            src: Reg(2),
        },
    ];
    let design = op_design(2, body);
    let mut engine = engine_for(&design, lanes);
    engine.run(1);
    [0, lanes.count() - 1]
        .iter()
        .map(|&l| digit(&engine, lanes, 2, 1, 0, l))
        .collect()
}

fn mux_case(
    lanes: Lanes,
    sel: (u64, u64),
    a: (u64, u64),
    b: (u64, u64),
    engine_for: &dyn Fn(&Design, Lanes) -> Engine,
) -> Vec<(u64, u64)> {
    use kernel_exec_proto::{Reg, Var};
    let body = vec![
        Op::Const {
            dst: Reg(0),
            x: sel.0,
            v: sel.1,
        },
        Op::Const {
            dst: Reg(1),
            x: a.0,
            v: a.1,
        },
        Op::Const {
            dst: Reg(2),
            x: b.0,
            v: b.1,
        },
        Op::Mux {
            dst: Reg(3),
            sel: Reg(0),
            a: Reg(1),
            b: Reg(2),
        },
        Op::Store {
            var: Var(1),
            src: Reg(3),
        },
    ];
    let design = op_design(1, body);
    let mut engine = engine_for(&design, lanes);
    engine.run(1);
    [0, lanes.count() - 1]
        .iter()
        .map(|&l| digit(&engine, lanes, 1, 1, 0, l))
        .collect()
}

fn check_four_state_cases(engine_for: &dyn Fn(&Design, Lanes) -> Engine) {
    const ZERO: (u64, u64) = (0, 0);
    const ONE: (u64, u64) = (0, 1);
    const X: (u64, u64) = (1, 1);
    const Z: (u64, u64) = (1, 0);
    for lanes in [Lanes::One, Lanes::SixtyFour] {
        let want = |d| vec![d, d];
        // A known mismatch decides `==` even when another bit is unknown.
        assert_eq!(eq_case(lanes, engine_for), want(ZERO), "{lanes:?} eq");
        // A known select passes Z through.
        assert_eq!(
            mux_case(lanes, ONE, Z, ZERO, engine_for),
            want(Z),
            "{lanes:?} 1 ? z : 0"
        );
        // An unknown select keeps a digit both arms agree on, Z included.
        assert_eq!(
            mux_case(lanes, X, Z, Z, engine_for),
            want(Z),
            "{lanes:?} x ? z : z"
        );
        // ... and turns a disagreement into X.
        assert_eq!(
            mux_case(lanes, X, Z, ZERO, engine_for),
            want(X),
            "{lanes:?} x ? z : 0"
        );
    }
}

#[test]
fn interpreter_four_state_equality_and_mux_cases() {
    check_four_state_cases(&|d, l| Engine::interpreter(d, l).0);
}

#[cfg(feature = "jit")]
#[test]
fn jit_four_state_equality_and_mux_cases() {
    check_four_state_cases(&|d, l| {
        let (jit, _) = kernel_exec_proto::jit::compile(d, l).expect("jit");
        Engine::native(d, l, jit.into_code()).expect("layout")
    });
}

#[cfg(feature = "aot")]
#[test]
fn aot_four_state_equality_and_mux_cases() {
    check_four_state_cases(&|d, l| {
        let (aot, _) = kernel_exec_proto::aot::compile(d, l).expect("aot");
        Engine::native(d, l, aot.into_code()).expect("layout")
    });
}

#[test]
fn model_four_state_equality_case() {
    use kernel_exec_proto::{model, Reg, Var};
    // 2'b0x == 2'b10 is 0: digits are stored least-significant first.
    let design = op_design(
        2,
        vec![
            Op::Const {
                dst: Reg(0),
                v: 0b01,
                x: 0b01,
            },
            Op::Const {
                dst: Reg(1),
                v: 0b10,
                x: 0,
            },
            Op::Eq {
                dst: Reg(2),
                a: Reg(0),
                b: Reg(1),
            },
            Op::Store {
                var: Var(1),
                src: Reg(2),
            },
        ],
    );
    let mut m = model::Model {
        state: vec![vec![vec![model::ZERO; 2]], vec![vec![model::X; 2]]],
    };
    m.step(&design);
    assert_eq!(m.state[1][0][0], model::ZERO);
}

#[test]
fn settling_design_does_not_trip_the_zero_delay_guard() {
    // Many clocks of a design that settles each time: the lifetime round
    // total passes the per-slot limit, which must not matter.
    let design = kernel_exec_proto::design(4, 1, 1);
    let (mut engine, _) = Engine::interpreter(&design, Lanes::One);
    engine.set_slot_round_limit(50);
    engine.run(1_000);
    assert!(engine.rounds > 50, "{} rounds", engine.rounds);
}

#[test]
#[should_panic(expected = "zero-delay loop")]
fn a_real_zero_delay_loop_is_still_detected() {
    use kernel_exec_proto::{Process, Reg, Var};
    let design = Design {
        width: 1,
        nvars: 2,
        processes: vec![Process {
            sens: vec![Var(0), Var(1)],
            nregs: 2,
            outs: vec![Var(1)],
            body: vec![
                Op::Load {
                    dst: Reg(0),
                    var: Var(1),
                },
                Op::Not {
                    dst: Reg(1),
                    a: Reg(0),
                },
                Op::Store {
                    var: Var(1),
                    src: Reg(1),
                },
            ],
        }],
    };
    let (mut engine, _) = Engine::interpreter(&design, Lanes::One);
    // The state starts all-zero (known 0), so the inversion keeps changing it.
    engine.set_slot_round_limit(50);
    engine.run(1);
}

#[cfg(feature = "jit")]
#[test]
fn engine_refuses_native_code_for_another_layout() {
    let small = kernel_exec_proto::design(4, 8, 1);
    let large = kernel_exec_proto::design(8, 8, 1);
    let (jit, _) = kernel_exec_proto::jit::compile(&small, Lanes::One).expect("jit");
    assert!(Engine::native(&large, Lanes::One, jit.into_code()).is_err());
    let (jit, _) = kernel_exec_proto::jit::compile(&small, Lanes::One).expect("jit");
    assert!(Engine::native(&small, Lanes::SixtyFour, jit.into_code()).is_err());
}
