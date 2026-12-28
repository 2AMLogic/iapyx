use crate::{Design, Lanes, Layout, NativeCode, NativeFn, Op, Reg};
use libloading::Library;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub struct Aot {
    library: Library,
    fns: Vec<NativeFn>,
    layout: Layout,
}

impl Aot {
    /// Hands the loaded functions, the library that owns their code and the
    /// layout they were compiled for to an `Engine`.
    pub fn into_code(self) -> NativeCode {
        NativeCode::new(Box::new(self.library), self.fns, self.layout)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AotTiming {
    pub emit: Duration,
    pub cc: Duration,
    pub load: Duration,
}

struct CEmitter {
    nwords: usize,
    nvars: usize,
    lanes: Lanes,
    width: usize,
    out: String,
    tmp: usize,
    store_idx: usize,
}

impl CEmitter {
    fn r(&self, reg: Reg, plane: char, w: usize) -> String {
        format!("r{}_{}{}", reg.0, plane, w)
    }

    fn names(
        &self,
        dst: Reg,
        a: Reg,
        b: Reg,
        w: usize,
    ) -> (String, String, String, String, String, String) {
        (
            self.r(a, 'x', w),
            self.r(a, 'v', w),
            self.r(b, 'x', w),
            self.r(b, 'v', w),
            self.r(dst, 'x', w),
            self.r(dst, 'v', w),
        )
    }

    fn tmp(&mut self) -> String {
        self.tmp += 1;
        format!("t{}", self.tmp)
    }

    fn line(&mut self, s: String) {
        self.out.push_str("  ");
        self.out.push_str(&s);
        self.out.push_str(";\n");
    }

    fn define(&mut self, name: &str, expr: String) {
        self.line(format!("uint64_t {name} = {expr}"));
    }

    fn hex(v: u64) -> String {
        format!("UINT64_C(0x{v:x})")
    }

    fn emit(&mut self, op: &Op) {
        match *op {
            Op::Const { dst, v, x } => {
                for w in 0..self.nwords {
                    let (xw, vw) = match self.lanes {
                        Lanes::One => (x & self.valid(), v & self.valid()),
                        Lanes::SixtyFour => (crate::spread(x >> w), crate::spread(v >> w)),
                    };
                    let n = self.r(dst, 'x', w);
                    self.define(&n, Self::hex(xw));
                    let n = self.r(dst, 'v', w);
                    self.define(&n, Self::hex(vw));
                }
            }
            Op::Load { dst, var } => {
                for w in 0..self.nwords {
                    for (plane, c) in [(0usize, 'x'), (1, 'v')] {
                        let off = (plane * self.nvars + var.0 as usize) * self.nwords + w;
                        let n = self.r(dst, c, w);
                        self.define(&n, format!("s[{off}]"));
                    }
                }
            }
            Op::And { dst, a, b } => {
                for w in 0..self.nwords {
                    let (xa, va, xb, vb, xn, vn) = self.names(dst, a, b, w);
                    let x = format!("({xa} | {xb}) & ~((~{xa} & ~{va}) | (~{xb} & ~{vb}))");
                    let t = self.tmp();
                    self.define(&t, x);
                    self.define(&xn, t.clone());
                    self.define(&vn, format!("({va} & {vb}) | {t}"));
                }
            }
            Op::Or { dst, a, b } => {
                for w in 0..self.nwords {
                    let (xa, va, xb, vb, xn, vn) = self.names(dst, a, b, w);
                    let x = format!("({xa} | {xb}) & ~((~{xa} & {va}) | (~{xb} & {vb}))");
                    let t = self.tmp();
                    self.define(&t, x);
                    self.define(&xn, t.clone());
                    self.define(&vn, format!("({va} | {vb}) | {t}"));
                }
            }
            Op::Xor { dst, a, b } => {
                for w in 0..self.nwords {
                    let (xa, va, xb, vb, xn, vn) = self.names(dst, a, b, w);
                    self.define(&xn, format!("{xa} | {xb}"));
                    self.define(&vn, format!("({va} ^ {vb}) | {xn}"));
                }
            }
            Op::Not { dst, a } => {
                for w in 0..self.nwords {
                    let (xa, va) = (self.r(a, 'x', w), self.r(a, 'v', w));
                    let (xn, vn) = (self.r(dst, 'x', w), self.r(dst, 'v', w));
                    self.define(&xn, xa.clone());
                    self.define(&vn, format!("(~{va} | {xa}) & {}", Self::hex(self.valid())));
                }
            }
            Op::Add { dst, a, b } => {
                let mut terms = Vec::new();
                for w in 0..self.nwords {
                    terms.push(format!("{} | {}", self.r(a, 'x', w), self.r(b, 'x', w)));
                }
                let h = self.tmp();
                self.define(&h, format!("({})", terms.join(" | ")));
                match self.lanes {
                    Lanes::One => {
                        let (va, vb, xn, vn) = (
                            self.r(a, 'v', 0),
                            self.r(b, 'v', 0),
                            self.r(dst, 'x', 0),
                            self.r(dst, 'v', 0),
                        );
                        let valid = Self::hex(self.valid());
                        self.define(&xn, format!("{h} ? {valid} : 0"));
                        self.define(&vn, format!("{h} ? {valid} : (({va} + {vb}) & {valid})"));
                    }
                    Lanes::SixtyFour => {
                        let hx = h.clone();
                        let carry = self.tmp();
                        self.define(&carry, "UINT64_C(0)".to_string());
                        let mut carry = carry;
                        for w in 0..self.nwords {
                            let (va, vb, xn, vn) = (
                                self.r(a, 'v', w),
                                self.r(b, 'v', w),
                                self.r(dst, 'x', w),
                                self.r(dst, 'v', w),
                            );
                            let sum = self.tmp();
                            self.define(&sum, format!("({va} ^ {vb}) ^ {carry}"));
                            let co = self.tmp();
                            self.define(
                                &co,
                                format!("({va} & {vb}) | ({va} & {carry}) | ({vb} & {carry})"),
                            );
                            self.define(&xn, hx.clone());
                            self.define(&vn, format!("{sum} | {hx}"));
                            carry = co;
                        }
                    }
                }
            }
            Op::Eq { dst, a, b } => {
                let mut xs = Vec::new();
                let mut diffs = Vec::new();
                for w in 0..self.nwords {
                    xs.push(format!("{} | {}", self.r(a, 'x', w), self.r(b, 'x', w)));
                    diffs.push(format!(
                        "~({xa} | {xb}) & ({} ^ {})",
                        self.r(a, 'v', w),
                        self.r(b, 'v', w),
                        xa = self.r(a, 'x', w),
                        xb = self.r(b, 'x', w)
                    ));
                }
                for w in 1..self.nwords {
                    let xn = self.r(dst, 'x', w);
                    let vn = self.r(dst, 'v', w);
                    self.define(&xn, "UINT64_C(0)".to_string());
                    self.define(&vn, "UINT64_C(0)".to_string());
                }
                let (xn, vn) = (self.r(dst, 'x', 0), self.r(dst, 'v', 0));
                // `diffs` are the known-differing positions: they decide 0.
                match self.lanes {
                    Lanes::One => {
                        let h = self.tmp();
                        self.define(&h, format!("({})", xs.join(" | ")));
                        let d = self.tmp();
                        self.define(&d, format!("(({}) == 0)", diffs.join(" | ")));
                        self.define(&xn, format!("{d} & ({h} != 0)"));
                        self.define(&vn, d.clone());
                    }
                    Lanes::SixtyFour => {
                        let hx = self.tmp();
                        self.define(&hx, format!("({})", xs.join(" | ")));
                        let eq = self.tmp();
                        self.define(&eq, format!("~({})", diffs.join(" | ")));
                        self.define(&xn, format!("{hx} & {eq}"));
                        self.define(&vn, eq.clone());
                    }
                }
            }
            Op::Mux { dst, sel, a, b } => {
                let sx = self.tmp();
                let sv = self.tmp();
                let mut xs = Vec::new();
                let mut ones = Vec::new();
                for w in 0..self.nwords {
                    let x = self.r(sel, 'x', w);
                    let v = self.r(sel, 'v', w);
                    xs.push(x.clone());
                    ones.push(format!("(~{x} & {v})"));
                }
                let any_x = self.tmp();
                let any_one = self.tmp();
                match self.lanes {
                    Lanes::One => {
                        self.define(&any_x, format!("UINT64_C(0) - (({}) != 0)", xs.join(" | ")));
                        self.define(
                            &any_one,
                            format!("UINT64_C(0) - (({}) != 0)", ones.join(" | ")),
                        );
                    }
                    Lanes::SixtyFour => {
                        self.define(&any_x, xs.join(" | "));
                        self.define(&any_one, ones.join(" | "));
                    }
                }
                self.define(&sx, format!("{any_x} & ~{any_one}"));
                self.define(&sv, format!("{any_one} | {sx}"));
                for w in 0..self.nwords {
                    let (xa, va, xb, vb, xn, vn) = self.names(dst, a, b, w);
                    let ka = self.tmp();
                    self.define(&ka, format!("~{sx} & {sv}"));
                    let kb = self.tmp();
                    self.define(&kb, format!("~{sx} & ~{sv}"));
                    let conflict = self.tmp();
                    self.define(&conflict, format!("({xa} ^ {xb}) | ({va} ^ {vb})"));
                    let x = format!("({ka} & {xa}) | ({kb} & {xb}) | ({sx} & ({xa} | {conflict}))");
                    let t = self.tmp();
                    self.define(&t, x);
                    self.define(&xn, t.clone());
                    self.define(
                        &vn,
                        format!("({ka} & {va}) | ({kb} & {vb}) | ({sx} & ({va} | {conflict}))"),
                    );
                }
            }
            Op::Store { var: _, src } => {
                let k = self.store_idx;
                for w in 0..self.nwords {
                    for (plane, c) in [(0usize, 'x'), (1, 'v')] {
                        let off = (k * 2 + plane) * self.nwords + w;
                        let n = self.r(src, c, w);
                        self.line(format!("o[{off}] = {n}"));
                    }
                }
                self.store_idx += 1;
            }
        }
    }

    fn valid(&self) -> u64 {
        if self.lanes == Lanes::One {
            crate::mask(self.width)
        } else {
            u64::MAX
        }
    }
}

pub fn c_source(design: &Design, lanes: Lanes) -> String {
    let nwords = lanes.words(design.width);
    let mut src = String::from("#include <stdint.h>\n");
    for (i, p) in design.processes.iter().enumerate() {
        let mut e = CEmitter {
            nwords,
            nvars: design.nvars,
            lanes,
            width: design.width,
            out: String::new(),
            tmp: 0,
            store_idx: 0,
        };
        for op in &p.body {
            e.emit(op);
        }
        src.push_str(&format!(
            "void proc_{i}(const uint64_t* restrict s, uint64_t* restrict o) {{\n{}}}\n",
            e.out
        ));
    }
    src
}

fn work_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::fs::create_dir_all(&base).map_err(|e| format!("{}: {e}", base.display()))?;
    let stem = format!("kernel-exec-proto-{}-{nanos}", std::process::id());
    create_private_dir(&base, &stem)
}

/// Creates a directory that did not exist before this call, so that the
/// caller alone may write to it and remove it. A name that is taken, by
/// anything, is skipped.
fn create_private_dir(base: &Path, stem: &str) -> Result<PathBuf, String> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    for attempt in 0..1000u32 {
        let dir = base.join(format!("{stem}-{attempt}"));
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    }
    Err(format!("{}: no free name for {stem}", base.display()))
}

fn run_cc(dir: &Path) -> Result<(), String> {
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".to_string());
    let out = Command::new(&cc)
        .args(["-O2", "-std=c11", "-shared", "-fPIC", "-o"])
        .arg(dir.join("kernel.so"))
        .arg(dir.join("kernel.c"))
        .output()
        .map_err(|e| format!("{cc}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{cc} failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        ))
    }
}

pub fn cc_version() -> String {
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".to_string());
    let version = Command::new(&cc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(str::to_string)
        });
    version.unwrap_or(cc)
}

pub fn compile(design: &Design, lanes: Lanes) -> Result<(Aot, AotTiming), String> {
    design.validate()?;
    let dir = work_dir()?;
    let result = compile_in(design, lanes, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn compile_in(design: &Design, lanes: Lanes, dir: &Path) -> Result<(Aot, AotTiming), String> {
    let t0 = Instant::now();
    let source = c_source(design, lanes);
    let c_path = dir.join("kernel.c");
    std::fs::write(&c_path, &source).map_err(|e| e.to_string())?;
    let emit = t0.elapsed();
    let t1 = Instant::now();
    run_cc(dir)?;
    let cc = t1.elapsed();
    let (aot, load) = load(design, lanes, dir)?;
    Ok((aot, AotTiming { emit, cc, load }))
}

fn load(design: &Design, lanes: Lanes, dir: &Path) -> Result<(Aot, Duration), String> {
    let t0 = Instant::now();
    let library = unsafe { Library::new(dir.join("kernel.so")) }.map_err(|e| e.to_string())?;
    let mut fns = Vec::with_capacity(design.processes.len());
    for i in 0..design.processes.len() {
        let name = format!("proc_{i}\0");
        let f = unsafe { library.get::<NativeFn>(name.as_bytes()) }.map_err(|e| e.to_string())?;
        fns.push(*f);
    }
    Ok((
        Aot {
            library,
            fns,
            layout: Layout::of(design, lanes),
        },
        t0.elapsed(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indexes(src: &str, array: char) -> Vec<usize> {
        let mut found = Vec::new();
        let mut rest = src;
        let needle = format!("{array}[");
        while let Some(i) = rest.find(&needle) {
            let tail = &rest[i + needle.len()..];
            let end = tail.find(']').expect("closing bracket");
            found.push(tail[..end].parse().expect("numeric index"));
            rest = tail;
        }
        found
    }

    #[test]
    fn a_taken_directory_name_is_never_shared() {
        let root = std::env::temp_dir();
        let base = create_private_dir(&root, &format!("kernel-exec-test-{}", std::process::id()))
            .expect("test root");
        std::fs::create_dir(base.join("same-0")).unwrap();
        std::fs::write(base.join("same-0/kernel.c"), "theirs").unwrap();
        // Two calls with one stem stand for two compiles that read the same clock.
        let first = create_private_dir(&base, "same").unwrap();
        let second = create_private_dir(&base, "same").unwrap();
        assert_eq!(first, base.join("same-1"));
        assert_eq!(second, base.join("same-2"));
        assert_eq!(
            std::fs::read_to_string(base.join("same-0/kernel.c")).unwrap(),
            "theirs"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn generated_c_stays_inside_the_state_and_output_buffers() {
        for lanes in [Lanes::One, Lanes::SixtyFour] {
            let design = crate::design(16, 32, 7);
            let src = c_source(&design, lanes);
            assert!(src.starts_with("#include <stdint.h>"));
            assert_eq!(src.matches("void proc_").count(), design.processes.len());
            let nwords = lanes.words(design.width);
            for i in indexes(&src, 's') {
                assert!(i < 2 * design.nvars * nwords, "s[{i}] out of range");
            }
            for i in indexes(&src, 'o') {
                assert!(i < 2 * nwords, "o[{i}] out of range");
            }
        }
    }
}
