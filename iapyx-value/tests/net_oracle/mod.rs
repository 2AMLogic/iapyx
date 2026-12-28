//! `resolve_net` against the reference simulators, for what they support.
//!
//! Icarus Verilog 13.0 is compared on value and on the strength its `%v`
//! prints for `wire`, `tri`, `tri0`, `tri1`, `supply0`, `supply1` and `uwire`
//! under every drive strength, and for the wired nets between `strong`
//! drivers only: it resolves those by value and ignores strength. It and
//! Verilator 5.054 have no `trireg`. `docs/net-resolution.md` records this.

use std::collections::BTreeMap;

use iapyx_value::{resolve_net, Bit, Drive, Driver, NetKind, Strength, Vec4};

use super::{have_reference, run_iverilog, run_verilator, version_banner, Scratch};

const VALUES: [Bit; 4] = [Bit::Zero, Bit::One, Bit::X, Bit::Z];

/// One net and its continuous assignments.
struct Case {
    keyword: &'static str,
    kind: NetKind<'static>,
    /// Each driver's strengths and bits, most significant first.
    drivers: Vec<(Drive, Vec<Bit>)>,
    width: usize,
}

fn text(bits: &[Bit]) -> String {
    bits.iter().map(|b| b.as_char()).collect()
}

impl Case {
    fn expected(&self) -> iapyx_value::Resolved {
        let values: Vec<Vec4> = self.drivers.iter().map(|d| Vec4::from_bits(&d.1)).collect();
        let drivers: Vec<Driver<'_>> = self
            .drivers
            .iter()
            .zip(&values)
            .map(|(d, value)| Driver { drive: d.0, value })
            .collect();
        resolve_net(self.kind, self.width as u32, &drivers).unwrap()
    }

    /// Whether Icarus's answer for a bit can depend on the order the drivers
    /// are written in, so that it is no oracle: the implicit pull of `tri0`
    /// or `tri1` is a third driver, and three drivers with an ambiguous
    /// strength among them resolve in source order (`iapyx-value/README.md`,
    /// "Differential record").
    fn order_dependent(&self, bit: usize) -> bool {
        matches!(self.kind, NetKind::Tri0 | NetKind::Tri1)
            && self.drivers.len() == 2
            && self.drivers.iter().any(|(drive, bits)| {
                bits[self.width - 1 - bit] == Bit::X && drive.strength0 != drive.strength1
            })
    }

    fn describe(&self) -> String {
        let drivers: Vec<String> = self
            .drivers
            .iter()
            .map(|(drive, bits)| {
                format!(
                    "({}1, {}0) {}",
                    drive.strength1.as_str(),
                    drive.strength0.as_str(),
                    text(bits)
                )
            })
            .collect();
        format!("{} {}", self.keyword, drivers.join(", "))
    }
}

/// A module printing, per case, its index, its value and, if `strengths`,
/// the `%v` of every bit from the most significant down.
fn module(cases: &[Case], strengths: bool) -> String {
    let mut decls = String::new();
    let mut setup = String::new();
    let mut body = String::new();
    for (id, case) in cases.iter().enumerate() {
        let top = case.width - 1;
        decls.push_str(&format!("  {} [{top}:0] w{id};\n", case.keyword));
        for (n, (drive, bits)) in case.drivers.iter().enumerate() {
            decls.push_str(&format!(
                "  reg [{top}:0] d{id}_{n};\n  assign ({}1, {}0) w{id} = d{id}_{n};\n",
                drive.strength1.as_str(),
                drive.strength0.as_str()
            ));
            setup.push_str(&format!(
                "    d{id}_{n} = {}'b{};\n",
                case.width,
                text(bits)
            ));
        }
        let mut format = String::from("%0d %b");
        let mut args = format!("{id}, w{id}");
        if strengths {
            for bit in (0..case.width).rev() {
                format.push_str(" %v");
                args.push_str(&format!(", w{id}[{bit}]"));
            }
        }
        body.push_str(&format!("    $display(\"{format}\", {args});\n"));
    }
    format!("module top;\n{decls}  initial begin\n{setup}    #1;\n{body}    $finish;\n  end\nendmodule\n")
}

/// What a `%v` field says: the bounds of the strength, the low one only where
/// the field determines it, which for an `x` it does not.
fn strength_of(field: &str) -> Option<(Option<u8>, u8)> {
    if field == "HiZ" {
        return Some((Some(0), 0));
    }
    let (head, value) = field.split_at(field.len().checked_sub(1)?);
    let names = ["Sm", "Me", "We", "La", "Pu", "St", "Su"];
    let (a, b) = match names.iter().position(|n| *n == head) {
        Some(i) => (i as u8 + 1, i as u8 + 1),
        None => {
            let mut digits = head.chars().map(|c| c.to_digit(10));
            (digits.next()?? as u8, digits.next()?? as u8)
        }
    };
    let low = match value {
        "0" | "1" => Some(a.min(b)),
        "L" | "H" => Some(0),
        _ => None,
    };
    Some((low, a.max(b)))
}

fn mismatches(name: &str, cases: &[Case], output: &str, strengths: bool) -> Vec<String> {
    let seen: BTreeMap<usize, Vec<&str>> = output
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let id = parts.next()?.parse().ok()?;
            Some((id, parts.collect()))
        })
        .collect();
    let mut found = Vec::new();
    for (id, case) in cases.iter().enumerate() {
        let want = case.expected();
        let got = seen.get(&id);
        let value = want.value.to_string();
        // The value is printed, and `value` written, most significant first.
        let mut same = got.and_then(|g| g.first()).is_some_and(|got| {
            got.len() == case.width
                && got
                    .chars()
                    .zip(value.chars())
                    .enumerate()
                    .all(|(k, (g, w))| g == w || case.order_dependent(case.width - 1 - k))
        });
        if same && strengths {
            let fields = &got.unwrap()[1..];
            same = fields.len() == case.width
                && fields.iter().enumerate().all(|(k, field)| {
                    let bit = case.width - 1 - k;
                    case.order_dependent(bit)
                        || strength_of(field).is_some_and(|(low, high)| {
                            high == want.strength_high[bit]
                                && low.is_none_or(|low| low == want.strength_low[bit])
                        })
                });
        }
        if !same {
            found.push(format!(
                "{name}: {}: expected {value} low {:?} high {:?}, got {got:?}",
                case.describe(),
                want.strength_low,
                want.strength_high
            ));
        }
    }
    found
}

fn report(name: &str, cases: &[Case], output: &str, strengths: bool) {
    let found = mismatches(name, cases, output, strengths);
    let bits: usize = cases.iter().map(|c| c.width).sum();
    // Only Icarus is given the cases where its answer depends on the order.
    let excluded: usize = cases
        .iter()
        .map(|c| (0..c.width).filter(|&b| c.order_dependent(b)).count())
        .sum();
    eprintln!("{name}: {}", version_banner(name));
    eprintln!(
        "{} net-type bits on {} nets checked against {name}, {excluded} order-dependent bits left out, {} mismatches",
        bits - excluded,
        cases.len(),
        found.len()
    );
    for m in found.iter().take(20) {
        eprintln!("{m}");
    }
    assert!(found.is_empty(), "{} net-type mismatches", found.len());
}

/// Every drive a continuous assignment can write.
fn all_drives() -> Vec<Drive> {
    let levels = [
        Strength::HighZ,
        Strength::Weak,
        Strength::Pull,
        Strength::Strong,
        Strength::Supply,
    ];
    levels
        .iter()
        .flat_map(|s1| levels.iter().map(move |s0| Drive::new(*s0, *s1)))
        .filter(|d| *d != Drive::new(Strength::HighZ, Strength::HighZ))
        .collect()
}

/// An undriven net and one driver of each drive in turn.
fn short_cases(keyword: &'static str, kind: NetKind<'static>, drives: &[Drive]) -> Vec<Case> {
    let mut cases = vec![Case {
        keyword,
        kind,
        drivers: Vec::new(),
        width: 4,
    }];
    cases.extend(drives.iter().map(|drive| Case {
        keyword,
        kind,
        drivers: vec![(*drive, VALUES.to_vec())],
        width: 4,
    }));
    cases
}

/// Two drivers of every pair of drives, the 16 value pairs on two 8-bit nets.
fn pair_cases(keyword: &'static str, kind: NetKind<'static>, drives: &[Drive]) -> Vec<Case> {
    let mut cases = Vec::new();
    for a in drives {
        for b in drives {
            for half in 0..2 {
                let at = |k: usize| 8 * half + k;
                cases.push(Case {
                    keyword,
                    kind,
                    drivers: vec![
                        (*a, (0..8).map(|k| VALUES[at(k) / 4]).collect()),
                        (*b, (0..8).map(|k| VALUES[at(k) % 4]).collect()),
                    ],
                    width: 8,
                });
            }
        }
    }
    cases
}

const WIRED: [(&str, NetKind<'static>); 4] = [
    ("wand", NetKind::Wand),
    ("triand", NetKind::Triand),
    ("wor", NetKind::Wor),
    ("trior", NetKind::Trior),
];

const PULLED: [(&str, NetKind<'static>); 6] = [
    ("wire", NetKind::Wire),
    ("tri", NetKind::Tri),
    ("tri0", NetKind::Tri0),
    ("tri1", NetKind::Tri1),
    ("supply0", NetKind::Supply0),
    ("supply1", NetKind::Supply1),
];

#[test]
fn net_types_match_icarus_verilog() {
    if !have_reference("iverilog", "the net-type run needs Icarus Verilog") {
        return;
    }
    let drives = all_drives();
    let mut cases = short_cases("uwire", NetKind::Uwire, &drives);
    for (keyword, kind) in PULLED {
        cases.extend(short_cases(keyword, kind, &drives));
        cases.extend(pair_cases(keyword, kind, &drives));
    }
    for (keyword, kind) in WIRED {
        cases.extend(short_cases(keyword, kind, &[Drive::STRONG]));
        cases.extend(pair_cases(keyword, kind, &[Drive::STRONG]));
        // Three drivers, every combination of values.
        cases.push(Case {
            keyword,
            kind,
            drivers: [16, 4, 1]
                .iter()
                .map(|step| {
                    let bits = (0..64).map(|k| VALUES[k / step % 4]).collect();
                    (Drive::STRONG, bits)
                })
                .collect(),
            width: 64,
        });
    }
    let dir = Scratch::new("iapyx-value-differential", "net-types");
    let output = run_iverilog(&dir, &module(&cases, true));
    report("iverilog", &cases, &output, true);
}

/// Verilator is two-state: nets driven by `0` and `1` with `strong` drivers,
/// where the answer is decided. Values only.
#[test]
fn net_types_match_verilator() {
    if !have_reference("verilator", "the net-type run compares with Verilator") {
        return;
    }
    let mut cases = Vec::new();
    for (keyword, kind) in PULLED.into_iter().chain(WIRED) {
        let mut all = short_cases(keyword, kind, &[Drive::STRONG]);
        all.extend(pair_cases(keyword, kind, &[Drive::STRONG]));
        for case in &mut all {
            // Narrow each pair to the single bits that are two-state.
            for bit in 0..case.width {
                let drivers: Vec<(Drive, Vec<Bit>)> = case
                    .drivers
                    .iter()
                    .map(|(drive, bits)| (*drive, vec![bits[bit]]))
                    .collect();
                if drivers.iter().any(|d| matches!(d.1[0], Bit::X | Bit::Z)) {
                    continue;
                }
                let one = Case {
                    keyword,
                    kind,
                    drivers,
                    width: 1,
                };
                if !one.expected().value.to_string().contains(['x', 'z']) {
                    cases.push(one);
                }
            }
        }
    }
    let dir = Scratch::new("iapyx-value-differential", "net-types-verilator");
    let output = run_verilator(&dir, &module(&cases, false));
    report("verilator", &cases, &output, false);
}
