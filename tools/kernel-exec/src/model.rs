//! Bit-at-a-time reference for the prototype: one four-state digit per bit,
//! one lane at a time, in plain textbook form.

use crate::{Design, Lanes, Op, Reg, Rng, Var};

pub const ZERO: u8 = 0;
pub const ONE: u8 = 1;
pub const X: u8 = 2;
pub const Z: u8 = 3;

pub type Value = Vec<u8>;

pub fn initial(design: &Design, lanes: usize, rng: &mut Rng) -> Vec<Vec<Value>> {
    let mut state: Vec<Vec<Value>> = (0..design.nvars)
        .map(|vi| {
            (0..lanes)
                .map(|_| {
                    (0..design.width)
                        .map(|_| {
                            if vi == 0 {
                                if rng.below(2) == 0 {
                                    ZERO
                                } else {
                                    ONE
                                }
                            } else {
                                match rng.below(16) {
                                    0..=6 => ZERO,
                                    7..=13 => ONE,
                                    14 => X,
                                    _ => Z,
                                }
                            }
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    settle(design, &mut state);
    state
}

fn settle(design: &Design, state: &mut [Vec<Value>]) {
    let lanes = state[0].len();
    for proc in design
        .processes
        .iter()
        .filter(|p| !p.sens.contains(&Var(0)))
    {
        for lane in 0..lanes {
            let own: Vec<Value> = state.iter().map(|v| v[lane].clone()).collect();
            let mut regs = vec![Value::new(); proc.nregs];
            let mut outs = vec![Value::new(); proc.outs.len()];
            exec(&proc.body, design.width, &own, &mut regs, &mut outs);
            for (var, val) in proc.outs.iter().zip(outs) {
                state[var.0 as usize][lane] = val;
            }
        }
    }
}

pub fn to_planes(values: &[Vec<Value>], lanes: Lanes, width: usize) -> Vec<u64> {
    let nwords = lanes.words(width);
    let nvars = values.len();
    let mut s = vec![0u64; 2 * nvars * nwords];
    for (vi, per_lane) in values.iter().enumerate() {
        for (l, val) in per_lane.iter().enumerate() {
            for (bit, d) in val.iter().enumerate() {
                let (x, v) = match *d {
                    ZERO => (0u64, 0u64),
                    ONE => (0, 1),
                    X => (1, 1),
                    _ => (1, 0),
                };
                match lanes {
                    Lanes::One => {
                        s[vi * nwords] |= x << bit;
                        s[(nvars + vi) * nwords] |= v << bit;
                    }
                    Lanes::SixtyFour => {
                        s[vi * nwords + bit] |= x << l;
                        s[(nvars + vi) * nwords + bit] |= v << l;
                    }
                }
            }
        }
    }
    s
}

pub fn from_planes(state: &[u64], lanes: Lanes, width: usize, nvars: usize) -> Vec<Vec<Value>> {
    let nwords = lanes.words(width);
    let count = lanes.count();
    let mut values = vec![vec![Value::new(); count]; nvars];
    for vi in 0..nvars {
        for (l, lane) in values[vi].iter_mut().enumerate() {
            for bit in 0..width {
                let (x, v) = match lanes {
                    Lanes::One => (
                        (state[vi * nwords] >> bit) & 1,
                        (state[(nvars + vi) * nwords] >> bit) & 1,
                    ),
                    Lanes::SixtyFour => (
                        (state[vi * nwords + bit] >> l) & 1,
                        (state[(nvars + vi) * nwords + bit] >> l) & 1,
                    ),
                };
                lane.push(match (x, v) {
                    (0, 0) => ZERO,
                    (0, 1) => ONE,
                    (1, 1) => X,
                    _ => Z,
                });
            }
        }
    }
    values
}

fn bit_and(a: u8, b: u8) -> u8 {
    if a == ZERO || b == ZERO {
        ZERO
    } else if a == ONE && b == ONE {
        ONE
    } else {
        X
    }
}

fn bit_or(a: u8, b: u8) -> u8 {
    if a == ONE || b == ONE {
        ONE
    } else if a == ZERO && b == ZERO {
        ZERO
    } else {
        X
    }
}

fn bit_xor(a: u8, b: u8) -> u8 {
    if a >= X || b >= X {
        X
    } else {
        a ^ b
    }
}

fn bit_not(a: u8) -> u8 {
    if a >= X {
        X
    } else {
        a ^ 1
    }
}

fn known(val: &[u8]) -> bool {
    val.iter().all(|&d| d < X)
}

fn as_int(val: &[u8]) -> u128 {
    val.iter()
        .enumerate()
        .fold(0u128, |acc, (i, &d)| acc | u128::from(d) << i)
}

fn from_int(n: u128, width: usize) -> Value {
    (0..width).map(|i| ((n >> i) & 1) as u8).collect()
}

fn reg_value(regs: &[Value], reg: Reg) -> &Value {
    &regs[reg.0 as usize]
}

pub fn exec(body: &[Op], width: usize, state: &[Value], regs: &mut [Value], outs: &mut [Value]) {
    let mut store_idx = 0;
    for op in body {
        match *op {
            Op::Const { dst, v, x } => {
                regs[dst.0 as usize] = (0..width)
                    .map(|i| match ((x >> i) & 1, (v >> i) & 1) {
                        (0, 0) => ZERO,
                        (0, 1) => ONE,
                        (1, 1) => X,
                        _ => Z,
                    })
                    .collect();
            }
            Op::Load { dst, var } => regs[dst.0 as usize] = state[var.0 as usize].clone(),
            Op::And { dst, a, b } => {
                let v: Value = reg_value(regs, a)
                    .iter()
                    .zip(reg_value(regs, b))
                    .map(|(x, y)| bit_and(*x, *y))
                    .collect();
                regs[dst.0 as usize] = v;
            }
            Op::Or { dst, a, b } => {
                let v: Value = reg_value(regs, a)
                    .iter()
                    .zip(reg_value(regs, b))
                    .map(|(x, y)| bit_or(*x, *y))
                    .collect();
                regs[dst.0 as usize] = v;
            }
            Op::Xor { dst, a, b } => {
                let v: Value = reg_value(regs, a)
                    .iter()
                    .zip(reg_value(regs, b))
                    .map(|(x, y)| bit_xor(*x, *y))
                    .collect();
                regs[dst.0 as usize] = v;
            }
            Op::Not { dst, a } => {
                let v: Value = reg_value(regs, a).iter().map(|&x| bit_not(x)).collect();
                regs[dst.0 as usize] = v;
            }
            Op::Add { dst, a, b } => {
                regs[dst.0 as usize] = if known(reg_value(regs, a)) && known(reg_value(regs, b)) {
                    let modulus = 1u128 << width;
                    from_int(
                        (as_int(reg_value(regs, a)) + as_int(reg_value(regs, b))) % modulus,
                        width,
                    )
                } else {
                    vec![X; width]
                };
            }
            Op::Eq { dst, a, b } => {
                let mut v = vec![ZERO; width];
                let (va, vb) = (reg_value(regs, a), reg_value(regs, b));
                let mismatch = va
                    .iter()
                    .zip(vb)
                    .any(|(&p, &q)| p <= ONE && q <= ONE && p != q);
                v[0] = if mismatch {
                    ZERO
                } else if known(va) && known(vb) {
                    ONE
                } else {
                    X
                };
                regs[dst.0 as usize] = v;
            }
            Op::Mux { dst, sel, a, b } => {
                let condition = reg_value(regs, sel);
                let v = if condition.contains(&ONE) {
                    reg_value(regs, a).clone()
                } else if known(condition) {
                    reg_value(regs, b).clone()
                } else {
                    reg_value(regs, a)
                        .iter()
                        .zip(reg_value(regs, b))
                        .map(|(x, y)| if x == y { *x } else { X })
                        .collect()
                };
                regs[dst.0 as usize] = v;
            }
            Op::Store { var: _, src } => {
                outs[store_idx] = reg_value(regs, src).clone();
                store_idx += 1;
            }
        }
    }
}

pub struct Model {
    pub state: Vec<Vec<Value>>,
}

impl Model {
    pub fn step(&mut self, design: &Design) {
        for lane in 0..self.state[0].len() {
            let mut own: Vec<Value> = self.state.iter().map(|v| v[lane].clone()).collect();
            for d in &mut own[Var(0).0 as usize] {
                if *d == ZERO {
                    *d = ONE;
                } else if *d == ONE {
                    *d = ZERO;
                }
            }
            let mut fanout = vec![Vec::new(); design.nvars];
            for (p, proc) in design.processes.iter().enumerate() {
                for v in &proc.sens {
                    fanout[v.0 as usize].push(p);
                }
            }
            let mut queue: Vec<usize> = fanout[0].clone();
            let mut in_queue = vec![false; design.processes.len()];
            for &p in &queue {
                in_queue[p] = true;
            }
            loop {
                let mut nba: Vec<(Var, Value)> = Vec::new();
                let mut i = 0;
                while i < queue.len() {
                    let p = queue[i];
                    i += 1;
                    in_queue[p] = false;
                    let proc = &design.processes[p];
                    let mut regs = vec![Value::new(); proc.nregs];
                    let mut outs = vec![Value::new(); proc.outs.len()];
                    exec(&proc.body, design.width, &own, &mut regs, &mut outs);
                    for (var, val) in proc.outs.iter().zip(outs) {
                        nba.push((*var, val));
                    }
                }
                queue.clear();
                if nba.is_empty() {
                    break;
                }
                for (var, val) in nba {
                    if own[var.0 as usize] != val {
                        own[var.0 as usize] = val;
                        for &p in &fanout[var.0 as usize] {
                            if !in_queue[p] {
                                in_queue[p] = true;
                                queue.push(p);
                            }
                        }
                    }
                }
            }
            for (vi, v) in own.into_iter().enumerate() {
                self.state[vi][lane] = v;
            }
        }
    }
}
