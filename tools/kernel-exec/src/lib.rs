//! Measured prototype behind the execution-strategy comparison in
//! `docs/kernel.md`.
//!
//! Not engine code. One design runs on one scheduler through an interpreter, a
//! Cranelift just-in-time compiler (`jit` feature) and a C ahead-of-time path
//! (`aot` feature), so that start-up time and run speed can be compared.

use std::time::Duration;

pub mod model;

#[cfg(feature = "aot")]
pub mod aot;
#[cfg(feature = "jit")]
pub mod jit;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lanes {
    One,
    SixtyFour,
}

impl Lanes {
    pub fn count(self) -> usize {
        match self {
            Lanes::One => 1,
            Lanes::SixtyFour => 64,
        }
    }

    pub fn words(self, width: usize) -> usize {
        match self {
            Lanes::One => 1,
            Lanes::SixtyFour => width,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reg(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Var(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Const { dst: Reg, v: u64, x: u64 },
    Load { dst: Reg, var: Var },
    And { dst: Reg, a: Reg, b: Reg },
    Or { dst: Reg, a: Reg, b: Reg },
    Xor { dst: Reg, a: Reg, b: Reg },
    Not { dst: Reg, a: Reg },
    Add { dst: Reg, a: Reg, b: Reg },
    Eq { dst: Reg, a: Reg, b: Reg },
    Mux { dst: Reg, sel: Reg, a: Reg, b: Reg },
    Store { var: Var, src: Reg },
}

#[derive(Clone, Debug)]
pub struct Process {
    pub sens: Vec<Var>,
    pub nregs: usize,
    pub outs: Vec<Var>,
    pub body: Vec<Op>,
}

#[derive(Clone, Debug)]
pub struct Design {
    pub width: usize,
    pub nvars: usize,
    pub processes: Vec<Process>,
}

impl Design {
    /// Checks every register and variable index against the declared sizes,
    /// so that no back end (least of all generated native code) can address
    /// outside the state, register or output buffers.
    pub fn validate(&self) -> Result<(), String> {
        let var_ok = |v: Var| (v.0 as usize) < self.nvars;
        if self.nvars == 0 || !(1..=64).contains(&self.width) {
            return Err("design needs nvars >= 1 and 1 <= width <= 64".into());
        }
        for (i, p) in self.processes.iter().enumerate() {
            let reg_ok = |r: Reg| (r.0 as usize) < p.nregs;
            if !p.sens.iter().chain(&p.outs).all(|&v| var_ok(v)) {
                return Err(format!("process {i}: variable out of range"));
            }
            let mut stored = Vec::with_capacity(p.outs.len());
            for op in &p.body {
                let ok = match *op {
                    Op::Const { dst, .. } => reg_ok(dst),
                    Op::Load { dst, var } => reg_ok(dst) && var_ok(var),
                    Op::And { dst, a, b }
                    | Op::Or { dst, a, b }
                    | Op::Xor { dst, a, b }
                    | Op::Add { dst, a, b }
                    | Op::Eq { dst, a, b } => reg_ok(dst) && reg_ok(a) && reg_ok(b),
                    Op::Not { dst, a } => reg_ok(dst) && reg_ok(a),
                    Op::Mux { dst, sel, a, b } => {
                        reg_ok(dst) && reg_ok(sel) && reg_ok(a) && reg_ok(b)
                    }
                    Op::Store { var, src } => {
                        stored.push(var);
                        var_ok(var) && reg_ok(src)
                    }
                };
                if !ok {
                    return Err(format!("process {i}: operand out of range"));
                }
            }
            // The engine commits to `outs` and the body names its stores, so
            // the two must agree one for one, in order.
            if stored != p.outs {
                return Err(format!(
                    "process {i}: stores to {stored:?} do not match the declared outputs {:?}",
                    p.outs
                ));
            }
        }
        Ok(())
    }
}

/// The buffer geometry compiled native code relies on: lane configuration,
/// width, state size and the number of stored outputs of each process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    lanes: Lanes,
    width: usize,
    nvars: usize,
    stores: Vec<usize>,
}

impl Layout {
    pub fn of(design: &Design, lanes: Lanes) -> Self {
        Layout {
            lanes,
            width: design.width,
            nvars: design.nvars,
            stores: design.processes.iter().map(|p| p.outs.len()).collect(),
        }
    }
}

/// Compiled process bodies together with the object that owns their code
/// (the JIT module or the loaded library) and the layout they were compiled
/// for. An [`Engine`] takes the whole value, so the code cannot be unloaded
/// while it can still be called, and it refuses a layout that does not match.
pub struct NativeCode {
    _owner: Box<dyn std::any::Any>,
    fns: Vec<NativeFn>,
    layout: Layout,
}

impl NativeCode {
    #[cfg(any(feature = "jit", feature = "aot"))]
    pub(crate) fn new(owner: Box<dyn std::any::Any>, fns: Vec<NativeFn>, layout: Layout) -> Self {
        NativeCode {
            _owner: owner,
            fns,
            layout,
        }
    }
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed ^ 0xD1B54A32D192ED03)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

pub fn mask(width: usize) -> u64 {
    if width >= 64 {
        u64::MAX
    } else {
        (1u64 << width) - 1
    }
}

pub fn spread(bit: u64) -> u64 {
    0u64.wrapping_sub(bit & 1)
}

/// The most clocked processes [`design`] can generate. The design has one
/// clock, one variable per clocked process and one per combinational process
/// (a quarter as many), and [`Var`] holds a 16-bit index.
pub const MAX_DESIGN_PROCESSES: usize = 52_428;

pub fn design(processes: usize, width: usize, seed: u64) -> Design {
    assert!(processes >= 4 && processes.is_multiple_of(4));
    assert!(
        processes <= MAX_DESIGN_PROCESSES,
        "{processes} clocked processes need variable indices beyond u16; \
         the limit is {MAX_DESIGN_PROCESSES}"
    );
    assert!((1..=64).contains(&width));
    let comb = processes / 4;
    let nvars = 1 + processes + comb;
    let clk = Var(0);
    let q = |i: usize| Var(1 + i as u16);
    let c = |j: usize| Var(1 + processes as u16 + j as u16);
    let mut rng = Rng::new(seed);
    let mut ps = Vec::with_capacity(processes + comb);
    for i in 0..processes {
        let a = q((i + 1) % processes);
        let b = q((i * 7 + 3) % processes);
        let k = rng.below(comb);
        let body = vec![
            Op::Load {
                dst: Reg(0),
                var: a,
            },
            Op::Load {
                dst: Reg(1),
                var: b,
            },
            Op::Load {
                dst: Reg(2),
                var: c(k),
            },
            Op::Const {
                dst: Reg(3),
                v: rng.next_u64() & mask(width),
                x: 0,
            },
            Op::And {
                dst: Reg(4),
                a: Reg(0),
                b: Reg(1),
            },
            Op::Xor {
                dst: Reg(5),
                a: Reg(4),
                b: Reg(2),
            },
            Op::Not {
                dst: Reg(6),
                a: Reg(1),
            },
            Op::Or {
                dst: Reg(7),
                a: Reg(6),
                b: Reg(3),
            },
            Op::Add {
                dst: Reg(8),
                a: Reg(5),
                b: Reg(7),
            },
            Op::Eq {
                dst: Reg(9),
                a: Reg(0),
                b: Reg(1),
            },
            Op::Mux {
                dst: Reg(10),
                sel: Reg(9),
                a: Reg(8),
                b: Reg(5),
            },
            Op::Store {
                var: q(i),
                src: Reg(10),
            },
        ];
        ps.push(Process {
            sens: vec![clk],
            nregs: 11,
            outs: vec![q(i)],
            body,
        });
    }
    for j in 0..comb {
        let body = vec![
            Op::Load {
                dst: Reg(0),
                var: q(4 * j),
            },
            Op::Load {
                dst: Reg(1),
                var: q(4 * j + 1),
            },
            Op::Load {
                dst: Reg(2),
                var: q(4 * j + 2),
            },
            Op::Load {
                dst: Reg(3),
                var: q(4 * j + 3),
            },
            Op::And {
                dst: Reg(4),
                a: Reg(0),
                b: Reg(1),
            },
            Op::Or {
                dst: Reg(5),
                a: Reg(2),
                b: Reg(3),
            },
            Op::Xor {
                dst: Reg(6),
                a: Reg(4),
                b: Reg(5),
            },
            Op::Not {
                dst: Reg(7),
                a: Reg(6),
            },
            Op::Eq {
                dst: Reg(8),
                a: Reg(6),
                b: Reg(7),
            },
            Op::Store {
                var: c(j),
                src: Reg(8),
            },
        ];
        ps.push(Process {
            sens: vec![q(4 * j), q(4 * j + 1), q(4 * j + 2), q(4 * j + 3)],
            nregs: 9,
            outs: vec![c(j)],
            body,
        });
    }
    Design {
        width,
        nvars,
        processes: ps,
    }
}

pub fn and_planes(xa: u64, va: u64, xb: u64, vb: u64) -> (u64, u64) {
    let k0a = !xa & !va;
    let k0b = !xb & !vb;
    let x = (xa | xb) & !(k0a | k0b);
    (x, (va & vb) | x)
}

pub fn or_planes(xa: u64, va: u64, xb: u64, vb: u64) -> (u64, u64) {
    let k1a = !xa & va;
    let k1b = !xb & vb;
    let x = (xa | xb) & !(k1a | k1b);
    (x, (va | vb) | x)
}

pub fn xor_planes(xa: u64, va: u64, xb: u64, vb: u64) -> (u64, u64) {
    let x = xa | xb;
    (x, (va ^ vb) | x)
}

pub fn not_planes(xa: u64, va: u64, valid: u64) -> (u64, u64) {
    (xa, (!va | xa) & valid)
}

pub fn mux_planes(xa: u64, va: u64, xb: u64, vb: u64, sx: u64, sv: u64) -> (u64, u64) {
    let ka = !sx & sv;
    let kb = !sx & !sv;
    let conflict = (xa ^ xb) | (va ^ vb);
    // A known select passes the chosen operand's planes through unchanged, so
    // a selected Z stays Z. An unknown select keeps a bit only where both
    // operands agree exactly (value and unknown planes); every other bit is X.
    let x = (ka & xa) | (kb & xb) | (sx & (xa | conflict));
    let v = (ka & va) | (kb & vb) | (sx & (va | conflict));
    (x, v)
}

fn at(r: Reg, w: usize, nwords: usize) -> usize {
    r.0 as usize * nwords + w
}

fn ripple_add(a: u64, b: u64, carry: u64) -> (u64, u64) {
    let sum = a ^ b ^ carry;
    let out = (a & b) | (a & carry) | (b & carry);
    (sum, out)
}

pub fn exec_body(
    body: &[Op],
    lanes: Lanes,
    width: usize,
    nvars: usize,
    state: &[u64],
    regs: &mut [u64],
    out: &mut [u64],
) {
    let nwords = lanes.words(width);
    let valid = if lanes == Lanes::One {
        mask(width)
    } else {
        u64::MAX
    };
    let (rx, rv) = regs.split_at_mut(regs.len() / 2);
    let mut store_idx = 0usize;
    for op in body {
        match *op {
            Op::Const { dst, v, x } => match lanes {
                Lanes::One => {
                    rx[at(dst, 0, nwords)] = x & valid;
                    rv[at(dst, 0, nwords)] = v & valid;
                }
                Lanes::SixtyFour => {
                    for w in 0..nwords {
                        rx[at(dst, w, nwords)] = spread(x >> w);
                        rv[at(dst, w, nwords)] = spread(v >> w);
                    }
                }
            },
            Op::Load { dst, var } => {
                for w in 0..nwords {
                    rx[at(dst, w, nwords)] = state[var.0 as usize * nwords + w] & valid;
                    rv[at(dst, w, nwords)] = state[(nvars + var.0 as usize) * nwords + w] & valid;
                }
            }
            Op::And { dst, a, b } => {
                for w in 0..nwords {
                    let (x, v) = and_planes(
                        rx[at(a, w, nwords)],
                        rv[at(a, w, nwords)],
                        rx[at(b, w, nwords)],
                        rv[at(b, w, nwords)],
                    );
                    rx[at(dst, w, nwords)] = x;
                    rv[at(dst, w, nwords)] = v;
                }
            }
            Op::Or { dst, a, b } => {
                for w in 0..nwords {
                    let (x, v) = or_planes(
                        rx[at(a, w, nwords)],
                        rv[at(a, w, nwords)],
                        rx[at(b, w, nwords)],
                        rv[at(b, w, nwords)],
                    );
                    rx[at(dst, w, nwords)] = x;
                    rv[at(dst, w, nwords)] = v;
                }
            }
            Op::Xor { dst, a, b } => {
                for w in 0..nwords {
                    let (x, v) = xor_planes(
                        rx[at(a, w, nwords)],
                        rv[at(a, w, nwords)],
                        rx[at(b, w, nwords)],
                        rv[at(b, w, nwords)],
                    );
                    rx[at(dst, w, nwords)] = x;
                    rv[at(dst, w, nwords)] = v;
                }
            }
            Op::Not { dst, a } => {
                for w in 0..nwords {
                    let (x, v) = not_planes(rx[at(a, w, nwords)], rv[at(a, w, nwords)], valid);
                    rx[at(dst, w, nwords)] = x;
                    rv[at(dst, w, nwords)] = v;
                }
            }
            Op::Add { dst, a, b } => {
                let mut any_x = 0u64;
                for w in 0..nwords {
                    any_x |= rx[at(a, w, nwords)] | rx[at(b, w, nwords)];
                }
                if lanes == Lanes::One {
                    let known = any_x == 0;
                    rx[at(dst, 0, nwords)] = if known { 0 } else { valid };
                    rv[at(dst, 0, nwords)] = if known {
                        rv[at(a, 0, nwords)].wrapping_add(rv[at(b, 0, nwords)]) & valid
                    } else {
                        valid
                    };
                } else {
                    let hx = any_x;
                    let mut carry = 0u64;
                    for w in 0..nwords {
                        let (sum, out) =
                            ripple_add(rv[at(a, w, nwords)], rv[at(b, w, nwords)], carry);
                        rx[at(dst, w, nwords)] = hx;
                        rv[at(dst, w, nwords)] = sum | hx;
                        carry = out;
                    }
                }
            }
            Op::Eq { dst, a, b } => {
                // A bit position where both operands are known and differ
                // decides the result as 0 even if other bits are unknown.
                let mut any_x = 0u64;
                let mut known_diff = 0u64;
                for w in 0..nwords {
                    let (xa, xb) = (rx[at(a, w, nwords)], rx[at(b, w, nwords)]);
                    any_x |= xa | xb;
                    known_diff |= !xa & !xb & (rv[at(a, w, nwords)] ^ rv[at(b, w, nwords)]);
                }
                for w in 0..nwords {
                    rx[at(dst, w, nwords)] = 0;
                    rv[at(dst, w, nwords)] = 0;
                }
                let (x, v) = if lanes == Lanes::One {
                    let mismatch = known_diff != 0;
                    (u64::from(any_x != 0 && !mismatch), u64::from(!mismatch))
                } else {
                    (any_x & !known_diff, !known_diff)
                };
                rx[at(dst, 0, nwords)] = x;
                rv[at(dst, 0, nwords)] = v;
            }
            Op::Mux { dst, sel, a, b } => {
                // A condition is true if any bit is a known 1. If none
                // is 1, any unknown bit makes the condition unknown.
                let mut any_x = 0;
                let mut any_one = 0;
                for w in 0..nwords {
                    let x = rx[at(sel, w, nwords)];
                    any_x |= x;
                    any_one |= !x & rv[at(sel, w, nwords)];
                }
                let (any_x, any_one) = match lanes {
                    Lanes::One => (
                        spread(u64::from(any_x != 0)),
                        spread(u64::from(any_one != 0)),
                    ),
                    Lanes::SixtyFour => (any_x, any_one),
                };
                let sx = any_x & !any_one;
                let sv = any_one | sx;
                for w in 0..nwords {
                    let (x, v) = mux_planes(
                        rx[at(a, w, nwords)],
                        rv[at(a, w, nwords)],
                        rx[at(b, w, nwords)],
                        rv[at(b, w, nwords)],
                        sx,
                        sv,
                    );
                    rx[at(dst, w, nwords)] = x;
                    rv[at(dst, w, nwords)] = v;
                }
            }
            Op::Store { var: _, src } => {
                let base = store_idx * 2 * nwords;
                for w in 0..nwords {
                    out[base + w] = rx[at(src, w, nwords)];
                    out[base + nwords + w] = rv[at(src, w, nwords)];
                }
                store_idx += 1;
            }
        }
    }
}

/// Update rounds one time slot may take before it is declared a zero-delay loop.
pub const MAX_SLOT_ROUNDS: u64 = 1_000_000;

pub type NativeFn = unsafe extern "C" fn(*const u64, *mut u64);

enum Body {
    Interp { body: Vec<Op>, regs: Vec<u64> },
    Native(NativeFn),
}

pub struct Engine {
    lanes: Lanes,
    width: usize,
    nwords: usize,
    nvars: usize,
    state: Box<[u64]>,
    bodies: Vec<Body>,
    code: Option<NativeCode>,
    outs: Vec<(Vec<Var>, Vec<u64>)>,
    fanout: Vec<Vec<u32>>,
    active: Vec<u32>,
    queued: Vec<u64>,
    nba_vars: Vec<(Var, u64)>,
    nba_vals: Vec<u64>,
    pub evaluations: u64,
    /// Update rounds over the engine's lifetime (reporting only).
    pub rounds: u64,
    /// Update rounds in the current time slot (zero-delay loop detection).
    slot_rounds: u64,
    slot_round_limit: u64,
}

impl Engine {
    pub fn new(design: &Design, lanes: Lanes) -> Self {
        design.validate().expect("invalid design");
        let nwords = lanes.words(design.width);
        let n = design.processes.len();
        let mut fanout = vec![Vec::new(); design.nvars];
        let mut outs = Vec::with_capacity(n);
        let mut updates = 0;
        for (p, proc) in design.processes.iter().enumerate() {
            for v in &proc.sens {
                fanout[v.0 as usize].push(p as u32);
            }
            let mut o = Vec::with_capacity(proc.outs.len());
            for op in &proc.body {
                if let Op::Store { var, .. } = *op {
                    o.push(var);
                }
            }
            updates += o.len();
            let buf = vec![0; o.len() * 2 * nwords];
            outs.push((o, buf));
        }
        Engine {
            lanes,
            width: design.width,
            nwords,
            nvars: design.nvars,
            state: vec![0; 2 * design.nvars * nwords].into_boxed_slice(),
            bodies: Vec::new(),
            code: None,
            outs,
            fanout,
            active: Vec::with_capacity(n),
            queued: vec![0; n],
            // A round evaluates each process at most once, so these never
            // grow past one entry per declared output.
            nba_vars: Vec::with_capacity(updates),
            nba_vals: Vec::with_capacity(updates * 2 * nwords),
            evaluations: 0,
            rounds: 0,
            slot_rounds: 0,
            slot_round_limit: MAX_SLOT_ROUNDS,
        }
    }

    pub fn interpreter(design: &Design, lanes: Lanes) -> (Self, Duration) {
        let start = std::time::Instant::now();
        let mut engine = Engine::new(design, lanes);
        let nwords = engine.nwords;
        engine.bodies = design
            .processes
            .iter()
            .map(|p| Body::Interp {
                body: p.body.clone(),
                regs: vec![0; 2 * p.nregs * nwords],
            })
            .collect();
        (engine, start.elapsed())
    }

    /// An engine that runs compiled code. Fails unless `code` was compiled
    /// for exactly this design's layout and lane configuration; the engine
    /// then owns the code for as long as it can call it.
    pub fn native(design: &Design, lanes: Lanes, code: NativeCode) -> Result<Self, String> {
        design.validate()?;
        if code.layout != Layout::of(design, lanes) {
            return Err("native code was compiled for a different layout".into());
        }
        let mut engine = Engine::new(design, lanes);
        engine.bodies = code.fns.iter().map(|&f| Body::Native(f)).collect();
        engine.code = Some(code);
        Ok(engine)
    }

    /// Overrides [`MAX_SLOT_ROUNDS`], mainly so tests can reach the guard quickly.
    pub fn set_slot_round_limit(&mut self, limit: u64) {
        self.slot_round_limit = limit;
    }

    pub fn state(&self) -> &[u64] {
        &self.state
    }

    pub fn set_state(&mut self, state: &[u64]) {
        assert_eq!(state.len(), self.state.len());
        self.state.copy_from_slice(state);
        if self.lanes == Lanes::One {
            let valid = mask(self.width);
            for word in &mut self.state {
                *word &= valid;
            }
        }
    }

    pub fn clock(&mut self) {
        let base = self.nvars * self.nwords;
        let toggle = if self.lanes == Lanes::One {
            mask(self.width)
        } else {
            u64::MAX
        };
        for w in 0..self.nwords {
            self.state[base + w] ^= toggle;
        }
        self.wake(Var(0), mask(self.lanes.count()));
    }

    pub fn run(&mut self, cycles: u64) {
        for _ in 0..cycles {
            self.clock();
            self.drain();
        }
    }

    fn wake(&mut self, var: Var, lanes: u64) {
        for &p in &self.fanout[var.0 as usize] {
            let pending = &mut self.queued[p as usize];
            if *pending == 0 {
                self.active.push(p);
            }
            *pending |= lanes;
        }
    }

    fn eval(&mut self, p: usize, lanes: u64) {
        if let Body::Native(f) = self.bodies[p] {
            let out = self.outs[p].1.as_mut_ptr();
            // SAFETY: `native` verified that the code's layout equals this
            // engine's, so `state` (fixed-size, private) and this process's
            // output buffer have exactly the sizes the code addresses, and
            // `self.code` keeps the code loaded while the engine exists.
            unsafe { f(self.state.as_ptr(), out) };
        } else if let Body::Interp { body, regs } = &mut self.bodies[p] {
            let (state, out) = (&self.state, &mut self.outs[p].1);
            exec_body(body, self.lanes, self.width, self.nvars, state, regs, out);
        }
        self.evaluations += 1;
        let nwords = self.nwords;
        let (vars, buf) = &self.outs[p];
        for (k, var) in vars.iter().enumerate() {
            self.nba_vars.push((*var, lanes));
            let planes = &buf[k * 2 * nwords..(k + 1) * 2 * nwords];
            self.nba_vals.extend_from_slice(planes);
        }
    }

    fn drain(&mut self) {
        self.slot_rounds = 0;
        loop {
            while let Some(p) = self.active.pop() {
                let lanes = std::mem::take(&mut self.queued[p as usize]);
                self.eval(p as usize, lanes);
            }
            if self.nba_vars.is_empty() {
                break;
            }
            self.rounds += 1;
            self.slot_rounds += 1;
            assert!(self.slot_rounds < self.slot_round_limit, "zero-delay loop");
            // Borrowed out of `self` for the apply loop and put back below,
            // so that the buffers keep their storage.
            let mut vars = std::mem::take(&mut self.nba_vars);
            let mut vals = std::mem::take(&mut self.nba_vals);
            let stride = 2 * self.nwords;
            for (k, &(var, lanes)) in vars.iter().enumerate() {
                let new = &vals[k * stride..(k + 1) * stride];
                let (x, v) = new.split_at(self.nwords);
                let bx = var.0 as usize * self.nwords;
                let bv = self.nvars * self.nwords + bx;
                // At one lane the mask is a single pending bit and every
                // valid vector bit belongs to that lane. At 64 lanes each
                // plane word is itself a lane mask.
                let write_mask = match self.lanes {
                    Lanes::One => mask(self.width),
                    Lanes::SixtyFour => lanes,
                };
                let mut changed = 0;
                for (base, plane) in [(bx, x), (bv, v)] {
                    let current = &mut self.state[base..base + self.nwords];
                    for (old, &new) in current.iter_mut().zip(plane) {
                        let diff = (*old ^ new) & write_mask;
                        *old ^= diff;
                        changed |= diff;
                    }
                }
                if changed != 0 {
                    let changed_lanes = match self.lanes {
                        Lanes::One => 1,
                        Lanes::SixtyFour => changed,
                    };
                    self.wake(var, changed_lanes);
                }
            }
            vars.clear();
            vals.clear();
            self.nba_vars = vars;
            self.nba_vals = vals;
        }
    }
}
