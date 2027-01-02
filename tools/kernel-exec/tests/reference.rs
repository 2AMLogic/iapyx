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
    width: usize,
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
    let design = op_design(width, body);
    let mut engine = engine_for(&design, lanes);
    engine.run(1);
    [0, lanes.count() - 1]
        .iter()
        .map(|&l| digit(&engine, lanes, width, 1, 0, l))
        .collect()
}

fn check_mixed_vector_conditions(engine_for: &dyn Fn(&Design, Lanes) -> Engine) {
    use kernel_exec_proto::{Reg, Var};
    let design = op_design(
        2,
        vec![
            Op::Load {
                dst: Reg(0),
                var: Var(1),
            },
            Op::Const {
                dst: Reg(1),
                v: 1,
                x: 0,
            },
            Op::Const {
                dst: Reg(2),
                v: 0,
                x: 0,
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
        ],
    );
    let cases = [
        (vec![model::ZERO, model::ONE], model::ONE),
        (vec![model::X, model::ONE], model::ONE),
        (vec![model::ZERO, model::Z], model::X),
        (vec![model::ZERO, model::ZERO], model::ZERO),
    ];
    let initial = vec![
        vec![vec![model::ZERO; 2]; 64],
        (0..64)
            .map(|lane| cases[lane % cases.len()].0.clone())
            .collect(),
    ];
    let mut engine = engine_for(&design, Lanes::SixtyFour);
    engine.set_state(&model::to_planes(&initial, Lanes::SixtyFour, 2));
    engine.run(1);
    let result = model::from_planes(engine.state(), Lanes::SixtyFour, 2, 2);
    for (lane, val) in result[1].iter().enumerate() {
        assert_eq!(*val, vec![cases[lane % cases.len()].1, model::ZERO]);
    }
    assert_eq!(result, run_model(&design, &initial, 1));
}

fn check_four_state_cases(engine_for: &dyn Fn(&Design, Lanes) -> Engine) {
    check_mixed_vector_conditions(engine_for);
    const ZERO: (u64, u64) = (0, 0);
    const ONE: (u64, u64) = (0, 1);
    const X: (u64, u64) = (1, 1);
    const Z: (u64, u64) = (1, 0);
    for lanes in [Lanes::One, Lanes::SixtyFour] {
        let want = |d| vec![d, d];
        // A known mismatch decides `==` even when another bit is unknown.
        assert_eq!(eq_case(lanes, engine_for), want(ZERO), "{lanes:?} eq");
        // A vector condition is true if any digit is a known 1.
        for (sel, expected) in [((0, 2), ONE), ((1, 3), ONE), ((2, 0), X)] {
            assert_eq!(
                mux_case(lanes, 2, sel, ONE, ZERO, engine_for),
                want(expected),
                "{lanes:?} vector selector {sel:?}"
            );
        }
        // A known select passes Z through.
        assert_eq!(
            mux_case(lanes, 1, ONE, Z, ZERO, engine_for),
            want(Z),
            "{lanes:?} 1 ? z : 0"
        );
        // An unknown select keeps a digit both arms agree on, Z included.
        assert_eq!(
            mux_case(lanes, 1, X, Z, Z, engine_for),
            want(Z),
            "{lanes:?} x ? z : z"
        );
        // ... and turns a disagreement into X.
        assert_eq!(
            mux_case(lanes, 1, X, Z, ZERO, engine_for),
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

// An NBA can wake a process for a subset of lanes; sensitivity to two
// changing variables must union their masks and evaluate each lane once.
fn check_masked_wakeups(engine_for: &dyn Fn(&Design, Lanes) -> Engine) {
    use kernel_exec_proto::{Process, Reg, Var};
    let design = Design {
        width: 1,
        nvars: 4,
        processes: vec![
            Process {
                sens: vec![Var(0)],
                nregs: 1,
                outs: vec![Var(1), Var(2)],
                body: vec![
                    Op::Const {
                        dst: Reg(0),
                        x: 0,
                        v: 0,
                    },
                    Op::Store {
                        var: Var(1),
                        src: Reg(0),
                    },
                    Op::Store {
                        var: Var(2),
                        src: Reg(0),
                    },
                ],
            },
            Process {
                sens: vec![Var(1), Var(2)],
                nregs: 2,
                outs: vec![Var(3)],
                body: vec![
                    Op::Load {
                        dst: Reg(0),
                        var: Var(3),
                    },
                    Op::Not {
                        dst: Reg(1),
                        a: Reg(0),
                    },
                    Op::Store {
                        var: Var(3),
                        src: Reg(1),
                    },
                ],
            },
        ],
    };
    // s1 changes in lanes 0 and 1 (including an unknown-plane change);
    // s2 changes in lanes 1 and 63. Only these three lanes may toggle q.
    let initial = [0, 2, 0, 0, 0, 1, (1u64 << 63) | 2, 0];
    let values = model::from_planes(&initial, Lanes::SixtyFour, 1, 4);
    let mut engine = engine_for(&design, Lanes::SixtyFour);
    engine.set_state(&initial);
    engine.run(1);
    assert_eq!(engine.state()[7], (1u64 << 63) | 3);
    assert_eq!(engine.evaluations, 2);
    let expected = run_model(&design, &values, 1);
    assert_eq!(
        engine.state(),
        model::to_planes(&expected, Lanes::SixtyFour, 1)
    );
}

fn check_padding(engine_for: &dyn Fn(&Design, Lanes) -> Engine) {
    use kernel_exec_proto::{Reg, Var};
    let design = op_design(
        1,
        vec![
            Op::Load {
                dst: Reg(0),
                var: Var(1),
            },
            Op::Const {
                dst: Reg(1),
                x: !1,
                v: u64::MAX,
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
    let mut engine = engine_for(&design, Lanes::One);
    engine.set_state(&[!1, !1, !1, u64::MAX]);
    assert_eq!(engine.state(), &[0, 0, 0, 1]);
    engine.run(1);
    assert_eq!(engine.state(), &[0, 0, 1, 1]);
}

#[test]
fn interpreter_masked_wakeups_and_padding() {
    let build = |d: &Design, l| Engine::interpreter(d, l).0;
    check_masked_wakeups(&build);
    check_padding(&build);
}

#[cfg(feature = "jit")]
#[test]
fn jit_masked_wakeups_and_padding() {
    let build = |d: &Design, l| {
        let (jit, _) = kernel_exec_proto::jit::compile(d, l).expect("jit");
        Engine::native(d, l, jit.into_code()).expect("layout")
    };
    check_masked_wakeups(&build);
    check_padding(&build);
}

#[cfg(feature = "aot")]
#[test]
fn aot_masked_wakeups_and_padding() {
    let build = |d: &Design, l| {
        let (aot, _) = kernel_exec_proto::aot::compile(d, l).expect("aot");
        Engine::native(d, l, aot.into_code()).expect("layout")
    };
    check_masked_wakeups(&build);
    check_padding(&build);
}

#[test]
fn batched_matches_independent_lanes_after_first_clock() {
    let design = kernel_exec_proto::design(64, 1, 42);
    let mut rng = Rng::new(7);
    let width = design.width;
    // Use the benchmark's random, unsettled starting state (one word
    // per variable in the width-one batched layout).
    let mut state = vec![0; 2 * design.nvars];
    for v in &mut state[design.nvars..] {
        rng.next_u64(); // The benchmark also draws a word for the zero x plane.
        *v = rng.next_u64();
    }
    let initial = model::from_planes(&state, Lanes::SixtyFour, width, design.nvars);
    let batched = run_interpreter(&design, Lanes::SixtyFour, &initial, 1);
    let actual = model::from_planes(batched.state(), Lanes::SixtyFour, width, design.nvars);
    let scalar = run_model(&design, &initial, 1);
    for (var, (actual, scalar)) in actual.iter().zip(&scalar).enumerate() {
        assert_eq!(actual, scalar, "scalar comparison for var={var}");
    }
    for lane in 0..64 {
        let one: Vec<_> = initial.iter().map(|v| vec![v[lane].clone()]).collect();
        let engine = run_interpreter(&design, Lanes::One, &one, 1);
        let expected = model::from_planes(engine.state(), Lanes::One, width, design.nvars);
        for var in 0..design.nvars {
            assert_eq!(actual[var][lane], expected[var][0], "var={var} lane={lane}");
        }
    }
}

#[test]
fn model_vector_condition_cases() {
    use kernel_exec_proto::Reg;
    for (sel, expected) in [
        (vec![model::ZERO, model::ONE], model::ONE),
        (vec![model::X, model::ONE], model::ONE),
        (vec![model::ZERO, model::Z], model::X),
    ] {
        let mut regs = vec![
            sel,
            vec![model::ONE, model::ZERO],
            vec![model::ZERO; 2],
            vec![],
        ];
        model::exec(
            &[Op::Mux {
                dst: Reg(3),
                sel: Reg(0),
                a: Reg(1),
                b: Reg(2),
            }],
            2,
            &[],
            &mut regs,
            &mut [],
        );
        assert_eq!(regs[3], vec![expected, model::ZERO]);
    }
}

#[test]
fn design_fills_the_variable_index_space_at_its_limit() {
    let p = kernel_exec_proto::MAX_DESIGN_PROCESSES;
    let design = kernel_exec_proto::design(p, 1, 42);
    design.validate().unwrap();
    let mut written = std::collections::HashSet::new();
    for process in &design.processes {
        for var in &process.outs {
            assert_ne!(var.0, 0, "a process writes the clock");
            assert!(written.insert(var.0), "variable {} written twice", var.0);
        }
    }
    assert_eq!(written.len(), design.nvars - 1);
}

#[test]
#[should_panic(expected = "beyond u16")]
fn design_refuses_the_first_unsupported_size() {
    kernel_exec_proto::design(kernel_exec_proto::MAX_DESIGN_PROCESSES + 4, 1, 42);
}

#[test]
fn design_refuses_stores_that_disagree_with_the_declared_outputs() {
    use kernel_exec_proto::{Process, Reg, Var};
    let design = |outs: Vec<Var>, stores: &[Var]| {
        let mut body = vec![Op::Const {
            dst: Reg(0),
            v: 1,
            x: 0,
        }];
        body.extend(stores.iter().map(|&var| Op::Store { var, src: Reg(0) }));
        Design {
            width: 1,
            nvars: 3,
            processes: vec![Process {
                sens: vec![Var(0)],
                nregs: 1,
                outs,
                body,
            }],
        }
    };
    let (a, b) = (Var(1), Var(2));
    assert!(design(vec![a, b], &[a, b]).validate().is_ok());
    // Another variable, the same variables reordered, and a missing store.
    for (outs, stores) in [
        (vec![b], vec![a]),
        (vec![a, b], vec![b, a]),
        (vec![a, b], vec![a]),
    ] {
        let err = design(outs, &stores).validate().unwrap_err();
        assert!(err.contains("do not match"), "{err}");
    }
}
