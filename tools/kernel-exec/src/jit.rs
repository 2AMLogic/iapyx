use crate::{Design, Lanes, Layout, NativeCode, NativeFn, Op, Reg};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{
    types, AbiParam, InstBuilder, MemFlagsData, Signature, UserFuncName, Value,
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module};
use std::time::{Duration, Instant};

/// Owns a module and releases its code and data pages on drop. Cranelift
/// keeps the mappings when a `JITModule` is merely dropped.
struct OwnedModule(Option<JITModule>);

impl Drop for OwnedModule {
    fn drop(&mut self) {
        if let Some(module) = self.0.take() {
            // SAFETY: the pointers into this module live in the `fns` of the
            // `Jit` or `NativeCode` that owns this value, which are private,
            // are not called from any `drop`, and go away together with it.
            // An `Engine` calls them only through `&mut self` while it holds
            // the `NativeCode`.
            unsafe { module.free_memory() };
        }
    }
}

pub struct Jit {
    module: OwnedModule,
    fns: Vec<NativeFn>,
    layout: Layout,
}

impl Jit {
    /// Hands the compiled functions, the module that owns their code and the
    /// layout they were compiled for to an `Engine`.
    pub fn into_code(self) -> NativeCode {
        NativeCode::new(Box::new(self.module), self.fns, self.layout)
    }
}

/// Compute a byte displacement for a word in a two-dimensional row layout.
/// Cranelift's load/store immediate is signed 32-bit, even on 64-bit hosts.
fn displacement(
    group: usize,
    rows_per_group: usize,
    row: usize,
    nwords: usize,
    word: usize,
) -> Result<i32, String> {
    group
        .checked_mul(rows_per_group)
        .and_then(|n| n.checked_add(row))
        .and_then(|n| n.checked_mul(nwords))
        .and_then(|n| n.checked_add(word))
        .and_then(|n| n.checked_mul(std::mem::size_of::<u64>()))
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| "native buffer displacement exceeds i32".into())
}

struct Emitter<'a, 'b> {
    b: &'a mut FunctionBuilder<'b>,
    vars: Vec<Variable>,
    nwords: usize,
    nregs: usize,
    nvars: usize,
    state: Value,
    out: Value,
    lanes: Lanes,
    store_idx: usize,
    zero: Value,
    one: Value,
    valid_const: Value,
}

impl<'a, 'b> Emitter<'a, 'b> {
    fn var(&self, reg: Reg, plane: usize, w: usize) -> Variable {
        self.vars[(plane * self.nregs + reg.0 as usize) * self.nwords + w]
    }

    fn get(&mut self, reg: Reg, plane: usize, w: usize) -> Value {
        self.b.use_var(self.var(reg, plane, w))
    }

    fn set(&mut self, reg: Reg, plane: usize, w: usize, v: Value) {
        let var = self.var(reg, plane, w);
        self.b.def_var(var, v);
    }

    fn iconst(&mut self, v: u64) -> Value {
        self.b.ins().iconst(types::I64, v as i64)
    }

    fn bor(&mut self, a: Value, b: Value) -> Value {
        self.b.ins().bor(a, b)
    }

    fn band(&mut self, a: Value, b: Value) -> Value {
        self.b.ins().band(a, b)
    }

    fn bxor(&mut self, a: Value, b: Value) -> Value {
        self.b.ins().bxor(a, b)
    }

    fn bnot(&mut self, a: Value) -> Value {
        self.b.ins().bnot(a)
    }

    fn emit(&mut self, op: &Op) -> Result<(), String> {
        match *op {
            Op::Const { dst, v, x } => {
                for w in 0..self.nwords {
                    let (xw, vw) = match self.lanes {
                        Lanes::One => (x, v),
                        Lanes::SixtyFour => (crate::spread(x >> w), crate::spread(v >> w)),
                    };
                    let xv = self.iconst(xw);
                    let vv = self.iconst(vw);
                    let xv = self.band(xv, self.valid_const);
                    let vv = self.band(vv, self.valid_const);
                    self.set(dst, 0, w, xv);
                    self.set(dst, 1, w, vv);
                }
            }
            Op::Load { dst, var } => {
                for w in 0..self.nwords {
                    for plane in 0..2 {
                        let off = displacement(plane, self.nvars, var.0 as usize, self.nwords, w)?;
                        let v =
                            self.b
                                .ins()
                                .load(types::I64, MemFlagsData::trusted(), self.state, off);
                        self.set(dst, plane, w, v);
                    }
                }
            }
            Op::And { dst, a, b } => {
                for w in 0..self.nwords {
                    let xa = self.get(a, 0, w);
                    let va = self.get(a, 1, w);
                    let xb = self.get(b, 0, w);
                    let vb = self.get(b, 1, w);
                    let k0a0 = self.bor(xa, va);
                    let k0a = self.bnot(k0a0);
                    let k0b0 = self.bor(xb, vb);
                    let k0b = self.bnot(k0b0);
                    let both = self.bor(k0a, k0b);
                    let nboth = self.bnot(both);
                    let x0 = self.bor(xa, xb);
                    let x = self.band(x0, nboth);
                    let v0 = self.band(va, vb);
                    let v = self.bor(v0, x);
                    self.set(dst, 0, w, x);
                    self.set(dst, 1, w, v);
                }
            }
            Op::Or { dst, a, b } => {
                for w in 0..self.nwords {
                    let xa = self.get(a, 0, w);
                    let va = self.get(a, 1, w);
                    let xb = self.get(b, 0, w);
                    let vb = self.get(b, 1, w);
                    let nxa = self.bnot(xa);
                    let k1a = self.band(nxa, va);
                    let nxb = self.bnot(xb);
                    let k1b = self.band(nxb, vb);
                    let both = self.bor(k1a, k1b);
                    let nboth = self.bnot(both);
                    let x0 = self.bor(xa, xb);
                    let x = self.band(x0, nboth);
                    let v0 = self.bor(va, vb);
                    let v = self.bor(v0, x);
                    self.set(dst, 0, w, x);
                    self.set(dst, 1, w, v);
                }
            }
            Op::Xor { dst, a, b } => {
                for w in 0..self.nwords {
                    let xa = self.get(a, 0, w);
                    let va = self.get(a, 1, w);
                    let xb = self.get(b, 0, w);
                    let vb = self.get(b, 1, w);
                    let x = self.bor(xa, xb);
                    let v0 = self.bxor(va, vb);
                    let v = self.bor(v0, x);
                    self.set(dst, 0, w, x);
                    self.set(dst, 1, w, v);
                }
            }
            Op::Not { dst, a } => {
                for w in 0..self.nwords {
                    let xa = self.get(a, 0, w);
                    let va = self.get(a, 1, w);
                    let nv = self.bnot(va);
                    let v0 = self.bor(nv, xa);
                    let v = self.band(v0, self.valid_const);
                    self.set(dst, 0, w, xa);
                    self.set(dst, 1, w, v);
                }
            }
            Op::Add { dst, a, b } => {
                let mut any_x = self.zero;
                for w in 0..self.nwords {
                    let xa = self.get(a, 0, w);
                    let xb = self.get(b, 0, w);
                    let xab = self.bor(xa, xb);
                    any_x = self.bor(any_x, xab);
                }
                let has_x = self.b.ins().icmp(IntCC::NotEqual, any_x, self.zero);
                match self.lanes {
                    Lanes::One => {
                        let va = self.get(a, 1, 0);
                        let vb = self.get(b, 1, 0);
                        let sum0 = self.b.ins().iadd(va, vb);
                        let sum = self.band(sum0, self.valid_const);
                        let x = self.b.ins().select(has_x, self.valid_const, self.zero);
                        let v = self.b.ins().select(has_x, self.valid_const, sum);
                        self.set(dst, 0, 0, x);
                        self.set(dst, 1, 0, v);
                    }
                    Lanes::SixtyFour => {
                        let hx = any_x;
                        let mut carry = self.zero;
                        for w in 0..self.nwords {
                            let va = self.get(a, 1, w);
                            let vb = self.get(b, 1, w);
                            let s0 = self.bxor(va, vb);
                            let sum = self.bxor(s0, carry);
                            let c0 = self.band(va, vb);
                            let c1 = self.band(va, carry);
                            let c2 = self.band(vb, carry);
                            let co0 = self.bor(c0, c1);
                            let co = self.bor(co0, c2);
                            let v = self.bor(sum, hx);
                            self.set(dst, 0, w, hx);
                            self.set(dst, 1, w, v);
                            carry = co;
                        }
                    }
                }
            }
            Op::Eq { dst, a, b } => {
                let mut any_x = self.zero;
                let mut diff = self.zero;
                for w in 0..self.nwords {
                    let xa = self.get(a, 0, w);
                    let xb = self.get(b, 0, w);
                    let va = self.get(a, 1, w);
                    let vb = self.get(b, 1, w);
                    let xab = self.bor(xa, xb);
                    any_x = self.bor(any_x, xab);
                    let dvb = self.bxor(va, vb);
                    let nxab = self.bnot(xab);
                    let kd = self.band(nxab, dvb);
                    diff = self.bor(diff, kd);
                }
                for w in 0..self.nwords {
                    self.set(dst, 0, w, self.zero);
                    self.set(dst, 1, w, self.zero);
                }
                let has_x = self.b.ins().icmp(IntCC::NotEqual, any_x, self.zero);
                match self.lanes {
                    Lanes::One => {
                        // `diff` holds the known-differing positions.
                        let same = self.b.ins().icmp(IntCC::Equal, diff, self.zero);
                        let x0 = self.b.ins().select(has_x, self.one, self.zero);
                        let x = self.b.ins().select(same, x0, self.zero);
                        let v = self.b.ins().select(same, self.one, self.zero);
                        self.set(dst, 0, 0, x);
                        self.set(dst, 1, 0, v);
                    }
                    Lanes::SixtyFour => {
                        let nd = self.bnot(diff);
                        let x = self.band(any_x, nd);
                        self.set(dst, 0, 0, x);
                        self.set(dst, 1, 0, nd);
                    }
                }
            }
            Op::Mux { dst, sel, a, b } => {
                let mut any_x = self.zero;
                let mut any_one = self.zero;
                for w in 0..self.nwords {
                    let x = self.get(sel, 0, w);
                    let v = self.get(sel, 1, w);
                    let known = self.bnot(x);
                    let one = self.band(known, v);
                    any_x = self.bor(any_x, x);
                    any_one = self.bor(any_one, one);
                }
                if self.lanes == Lanes::One {
                    let has_x = self.b.ins().icmp(IntCC::NotEqual, any_x, self.zero);
                    let has_one = self.b.ins().icmp(IntCC::NotEqual, any_one, self.zero);
                    let all = self.iconst(u64::MAX);
                    any_x = self.b.ins().select(has_x, all, self.zero);
                    any_one = self.b.ins().select(has_one, all, self.zero);
                }
                let no_one = self.bnot(any_one);
                let sx = self.band(any_x, no_one);
                let sv = self.bor(any_one, sx);
                let nsx = self.bnot(sx);
                let nsv = self.bnot(sv);
                for w in 0..self.nwords {
                    let xa = self.get(a, 0, w);
                    let va = self.get(a, 1, w);
                    let xb = self.get(b, 0, w);
                    let vb = self.get(b, 1, w);
                    let ka = self.band(nsx, sv);
                    let kb = self.band(nsx, nsv);
                    let d0 = self.bxor(xa, xb);
                    let d1 = self.bxor(va, vb);
                    let conflict = self.bor(d0, d1);
                    let x0 = self.band(ka, xa);
                    let x1 = self.band(kb, xb);
                    let x2 = self.bor(x0, x1);
                    let x4 = self.bor(xa, conflict);
                    let x5 = self.band(sx, x4);
                    let x = self.bor(x2, x5);
                    let v0 = self.band(ka, va);
                    let v1 = self.band(kb, vb);
                    let v2 = self.bor(v0, v1);
                    let v3 = self.bor(va, conflict);
                    let v4 = self.band(sx, v3);
                    let v = self.bor(v2, v4);
                    self.set(dst, 0, w, x);
                    self.set(dst, 1, w, v);
                }
            }
            Op::Store { var: _, src } => {
                for w in 0..self.nwords {
                    for plane in 0..2 {
                        let v = self.get(src, plane, w);
                        let off = displacement(self.store_idx, 2, plane, self.nwords, w)?;
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), v, self.out, off);
                    }
                }
                self.store_idx += 1;
            }
        }
        Ok(())
    }
}

pub fn compile(design: &Design, lanes: Lanes) -> Result<(Jit, Duration), String> {
    design.validate()?;
    let start = Instant::now();
    let builder = JITBuilder::with_flags(
        &[("opt_level", "speed")],
        cranelift_module::default_libcall_names(),
    )
    .map_err(|e| e.to_string())?;
    // Owned from the start, so that an error below releases the pages too.
    let mut owner = OwnedModule(Some(JITModule::new(builder)));
    let module = owner.0.as_mut().expect("module is present until drop");
    let config = module.isa().frontend_config();
    let nwords = lanes.words(design.width);
    let valid = if lanes == Lanes::One {
        crate::mask(design.width)
    } else {
        u64::MAX
    };
    let mut ctx = FunctionBuilderContext::new();
    let mut ids = Vec::with_capacity(design.processes.len());
    for (i, p) in design.processes.iter().enumerate() {
        let sig = Signature {
            params: vec![AbiParam::new(types::I64), AbiParam::new(types::I64)],
            returns: vec![],
            call_conv: config.default_call_conv,
        };
        let mut func = cranelift_codegen::ir::Function::with_name_signature(
            UserFuncName::user(0, i as u32),
            sig,
        );
        {
            let mut b = FunctionBuilder::new(&mut func, &mut ctx);
            let entry = b.create_block();
            b.append_block_params_for_function_params(entry);
            b.switch_to_block(entry);
            b.seal_all_blocks();
            let state = b.block_params(entry)[0];
            let out = b.block_params(entry)[1];
            let mut vars = Vec::with_capacity(2 * p.nregs * nwords);
            for _ in 0..2 {
                for _ in 0..p.nregs {
                    for _ in 0..nwords {
                        vars.push(b.declare_var(types::I64));
                    }
                }
            }
            let zero = b.ins().iconst(types::I64, 0);
            let one = b.ins().iconst(types::I64, 1);
            let valid_const = b.ins().iconst(types::I64, valid as i64);
            {
                let mut e = Emitter {
                    b: &mut b,
                    vars,
                    nwords,
                    nregs: p.nregs,
                    nvars: design.nvars,
                    state,
                    out,
                    lanes,
                    store_idx: 0,
                    zero,
                    one,
                    valid_const,
                };
                for op in &p.body {
                    e.emit(op)?;
                }
            }
            b.ins().return_(&[]);
            b.finalize(config);
        }
        let id = module
            .declare_function(&format!("proc_{i}"), Linkage::Export, &func.signature)
            .map_err(|e| e.to_string())?;
        let mut cctx = cranelift_codegen::Context::for_function(func);
        module
            .define_function(id, &mut cctx)
            .map_err(|e| e.to_string())?;
        ids.push(id);
    }
    module.finalize_definitions().map_err(|e| e.to_string())?;
    let fns = ids
        .into_iter()
        .map(|id| {
            let ptr = module.get_finalized_function(id);
            unsafe { std::mem::transmute::<*const u8, NativeFn>(ptr) }
        })
        .collect();
    Ok((
        Jit {
            module: owner,
            fns,
            layout: Layout::of(design, lanes),
        },
        start.elapsed(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displacement_checks_the_i32_boundary_and_size_overflow() {
        let last_word = (i32::MAX as usize) / 8;
        assert_eq!(displacement(1, last_word, 0, 1, 0), Ok(i32::MAX - 7));
        assert!(displacement(1, last_word, 1, 1, 0).is_err());
        assert!(displacement(usize::MAX, 2, 0, 1, 0).is_err());
        assert!(displacement(1, usize::MAX, 1, 1, 0).is_err());
        assert!(displacement(1, usize::MAX, 0, 64, 0).is_err());
        assert!(displacement(1, usize::MAX, 0, 1, 0).is_err());
        // The second plane of the first variable exceeds the boundary even
        // with a valid variable index. The design requires no large allocation.
        let design = Design {
            width: 1,
            nvars: last_word + 1,
            processes: vec![crate::Process {
                sens: vec![crate::Var(0)],
                nregs: 1,
                outs: vec![],
                body: vec![Op::Load {
                    dst: Reg(0),
                    var: crate::Var(0),
                }],
            }],
        };
        assert!(matches!(compile(&design, Lanes::One), Err(e) if e.contains("displacement")));
    }
}
