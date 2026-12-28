//! Differential test of the gate and switch evaluator against Icarus Verilog
//! and Verilator.
//!
//! `iapyx::design::gate::evaluate` gives the drive of every output of a
//! built-in primitive. Here the same instances are written as Verilog
//! fixtures, generated from the case tables below, run through the pinned
//! references, and what they print must equal what the evaluator gives and,
//! for a net with several drivers, what `iapyx_value::strength::resolve`
//! gives. A strength fixture prints every net with `%v`, which shows the
//! value and the strength (IEEE 1364-2005 §17.1.1.5), so an `L`, an `H` and
//! a range of levels are compared as well as `0`, `1`, `x` and `z`.
//!
//! What each reference can confirm, measured on the versions
//! `tools/oracle/pins.toml` pins:
//!
//! - Icarus Verilog 13.0 is four-state and models strength. It confirms the
//!   logic gates on four-state inputs at arities one to four, every `bufif`
//!   and `notif` table, the `L` and `H` of an unknown control, the strength
//!   an `nmos`, `pmos` or `cmos` passes, the pull sources, and, through
//!   contention (`contention_matches_icarus_verilog`), what a resistive
//!   switch leaves and the polarity of an ambiguous data.
//! - Verilator 5.054 is two-state. It confirms the logic gates and `buf` and
//!   `not` on binary inputs and the value of `pullup` and `pulldown`. It
//!   prints `z` as `0` for the output of a three-state gate, rejects
//!   `rnmos`, `rpmos`, `cmos` and `rcmos`, and rejects an explicit pull
//!   strength, so it is not asked about any of those.
//!
//! Where Icarus Verilog departs from the standard on a case, the case is
//! kept out of that comparison and counted under the `Difference` that
//! names it; a difference no case needs fails the test. The clause-derived
//! tables of the evaluator's unit tests stay active for every case either
//! reference cannot confirm. Icarus Verilog 13.0 has no `trireg`, so
//! `medium` and `small` are reached through chains of `rnmos` (`CHAIN_NETS`)
//! and `large`, which no reduction of a stronger level gives, is left to the
//! unit tests.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set, as the `pinned-oracles` CI job sets it.

#[path = "../../tools/oracle/iverilog.rs"]
mod oracle_iverilog;

#[path = "../../tools/oracle/pin.rs"]
mod oracle_pin;

#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

#[path = "../../tools/oracle/verilator.rs"]
mod oracle_verilator;

use std::collections::BTreeMap;

use iapyx::design::gate::{evaluate, Scalar, HIGH_Z};
use iapyx::design::{Drive, GateKind, Strength};
use iapyx_value::strength::{resolve, Driver, Resolved};
use iapyx_value::{Bit, Vec4};
use oracle_pin::{have_reference, version_banner};
use oracle_scratch::Scratch;

const LOGIC: [GateKind; 6] = [
    GateKind::And,
    GateKind::Nand,
    GateKind::Or,
    GateKind::Nor,
    GateKind::Xor,
    GateKind::Xnor,
];
const THREE_STATE: [GateKind; 4] = [
    GateKind::Bufif0,
    GateKind::Bufif1,
    GateKind::Notif0,
    GateKind::Notif1,
];
const ALL_DIFFERENCES: [Difference; 2] = [
    Difference::NotifUnknownControlPrintsX,
    Difference::ResistiveSwitchPrintsStrong,
];

/// Where Icarus Verilog 13.0 departs from the standard on what a lone
/// output prints, so that the cases under it are compared through
/// contention alone, or by the unit tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Difference {
    /// A `notif0` or `notif1` whose control is unknown and whose data is
    /// decided prints `StX` (or `36X` under an asymmetric drive) where the
    /// standard gives `H` or `L` (§7.4, §7.10.2). In contention the gate
    /// behaves as the `H` or `L` it is, and those cases are compared.
    NotifUnknownControlPrintsX,
    /// An `rnmos`, `rpmos` or `rcmos` output on its own prints at `St`
    /// whatever the strength it leaves: `St1` for a supply, pull or weak
    /// data, `StX` for an unknown control. The reduction it applies shows
    /// in contention, and those cases are compared.
    ResistiveSwitchPrintsStrong,
}

impl Difference {
    fn text(self) -> &'static str {
        match self {
            Difference::NotifUnknownControlPrintsX => {
                "notif0/notif1 with an unknown control prints StX for the standard's H or L"
            }
            Difference::ResistiveSwitchPrintsStrong => {
                "rnmos/rpmos/rcmos output alone prints St for a reduced strength, an L or an H"
            }
        }
    }
}

/// The data nets of the strength fixtures; each resolves to the scalar the
/// table in `data_sources` gives it. The controls read `d_st1`, `d_st0`,
/// `d_x` and `d_z`.
const DATA_NETS: &str = "
  supply1 d_su1; supply0 d_su0;
  wire d_st1 = 1'b1; wire d_st0 = 1'b0;
  wire (pull1, pull0) d_pu1 = 1'b1; wire (pull1, pull0) d_pu0 = 1'b0;
  wire (weak1, weak0) d_we1 = 1'b1; wire (weak1, weak0) d_we0 = 1'b0;
  wire d_z; wire d_x = 1'bx;
  wire (strong1, weak0) d_36x = 1'bx; wire (weak1, strong0) d_63x = 1'bx;
  wire d_h, d_l;
  bufif1 (d_h, 1'b1, 1'bx); bufif0 (d_l, 1'b0, 1'bx);
";

/// Every strength a fixture can hand a data terminal, with the scalar it
/// resolves to: the five levels a net can be declared with on either
/// value, a high impedance, and the unknown at strong, with an ambiguous
/// strength of either polarity, and as the `L` or the `H` a three-state
/// gate leaves.
fn data_sources() -> Vec<(&'static str, Scalar)> {
    vec![
        ("d_su1", Scalar::new(Bit::One, Drive::SUPPLY1)),
        ("d_su0", Scalar::new(Bit::Zero, Drive::SUPPLY0)),
        ("d_st1", Scalar::strong(Bit::One)),
        ("d_st0", Scalar::strong(Bit::Zero)),
        ("d_pu1", Scalar::new(Bit::One, Drive::PULL)),
        ("d_pu0", Scalar::new(Bit::Zero, Drive::PULL)),
        ("d_we1", Scalar::new(Bit::One, Drive::WEAK)),
        ("d_we0", Scalar::new(Bit::Zero, Drive::WEAK)),
        ("d_z", HIGH_Z),
        ("d_x", Scalar::strong(Bit::X)),
        (
            "d_36x",
            Scalar::new(Bit::X, Drive::new(Strength::Weak, Strength::Strong)),
        ),
        (
            "d_63x",
            Scalar::new(Bit::X, Drive::new(Strength::Strong, Strength::Weak)),
        ),
        (
            "d_h",
            Scalar::new(Bit::X, Drive::new(Strength::HighZ, Strength::Strong)),
        ),
        (
            "d_l",
            Scalar::new(Bit::X, Drive::new(Strength::Strong, Strength::HighZ)),
        ),
    ]
}

/// A control terminal as a net name and the scalar it carries.
fn controls() -> Vec<(&'static str, Scalar)> {
    vec![
        ("d_st1", Scalar::strong(Bit::One)),
        ("d_st0", Scalar::strong(Bit::Zero)),
        ("d_x", Scalar::strong(Bit::X)),
        ("d_z", Scalar::strong(Bit::Z)),
    ]
}

/// The mnemonic `%v` writes for a level (IEEE 1364-2005 §17.1.1.5).
fn mnemonic(level: Strength) -> &'static str {
    match level {
        Strength::HighZ => "Hi",
        Strength::Small => "Sm",
        Strength::Medium => "Me",
        Strength::Weak => "We",
        Strength::Large => "La",
        Strength::Pull => "Pu",
        Strength::Strong => "St",
        Strength::Supply => "Su",
    }
}

/// Resolve the drivers on a one-bit net.
fn resolve_net(drivers: &[Scalar]) -> Resolved {
    let values: Vec<Vec4> = drivers
        .iter()
        .map(|d| Vec4::from_bits(&[d.value]))
        .collect();
    resolve(
        &drivers
            .iter()
            .zip(&values)
            .map(|(d, v)| Driver {
                drive: d.drive,
                value: v,
            })
            .collect::<Vec<_>>(),
    )
}

/// What `%v` prints for a net (IEEE 1364-2005 §17.1.1.5), as Icarus Verilog
/// 13.0 prints it: a decided value at one level, `HiZ` for nothing, `L` or
/// `H` when one side of an unknown is open, and otherwise two digits in
/// place of the mnemonic: for an `x`, the level of its 0 side and of its 1
/// side, the two possibilities of §7.10.4; for a decided value that can
/// have a range of levels, the strongest and the weakest.
fn net_text(drivers: &[Scalar]) -> String {
    let net = resolve_net(drivers);
    let digit = |value: Bit| match value {
        Bit::Zero => '0',
        Bit::One => '1',
        _ => 'X',
    };
    match net.value.bit(0) {
        Bit::Z => "HiZ".to_owned(),
        Bit::X => {
            let (mut s0, mut s1) = (Strength::HighZ, Strength::HighZ);
            for driver in drivers {
                let (a, b) = driver.sides();
                s0 = s0.max(a);
                s1 = s1.max(b);
            }
            match (s0, s1) {
                (Strength::HighZ, s1) => format!("{}H", mnemonic(s1)),
                (s0, Strength::HighZ) => format!("{}L", mnemonic(s0)),
                (s0, s1) if s0 == s1 => format!("{}X", mnemonic(s0)),
                (s0, s1) => format!("{}{}X", s0.level(), s1.level()),
            }
        }
        value => {
            let (low, high) = (net.strength_low[0], net.strength_high[0]);
            if low == high {
                format!(
                    "{}{}",
                    mnemonic(Strength::from_level(low).expect("a level")),
                    digit(value)
                )
            } else {
                format!("{high}{low}{}", digit(value))
            }
        }
    }
}

/// The drive strength an instantiation names, as it is written in front of
/// the instance name; empty for the default.
fn drive_text(drive: Option<Drive>) -> String {
    drive.map_or_else(String::new, |d| {
        format!(" ({}0, {}1)", d.strength0.as_str(), d.strength1.as_str())
    })
}

/// A continuous assignment of `other` onto the net `name`, as it is written.
fn assign_text(name: &str, other: Scalar) -> String {
    let (value, level) = if other.value == Bit::One {
        ("1'b1", other.drive.strength1)
    } else {
        ("1'b0", other.drive.strength0)
    };
    format!(
        "assign ({}1, {}0) {name} = {value};",
        level.as_str(),
        level.as_str()
    )
}

/// One net of a strength fixture: its Verilog, what the evaluator gives for
/// it as `%v` prints it, and the reference departure that keeps it out of
/// a comparison.
struct Case {
    hdl: String,
    expected: String,
    iverilog_differs: Option<Difference>,
}

#[derive(Default)]
struct Fixture {
    /// Nets the cases read besides `DATA_NETS`.
    nets: &'static str,
    cases: Vec<Case>,
}

impl Fixture {
    /// A gate or switch instance on a net of its own. `terminals` are its
    /// input terminals in order, each a net of the fixture and the scalar
    /// that net carries; the output terminal comes first in the instance.
    fn gate(
        &mut self,
        kind: GateKind,
        drive: Option<Drive>,
        terminals: &[(&str, Scalar)],
        differs: Option<Difference>,
    ) {
        let id = self.cases.len();
        let names: Vec<&str> = terminals.iter().map(|(name, _)| *name).collect();
        let hdl = format!(
            "  {}{} (y{id}, {});\n",
            kind.name(),
            drive_text(drive),
            names.join(", ")
        );
        let output = self.output(kind, drive, terminals);
        self.cases.push(Case {
            hdl,
            expected: net_text(&[output]),
            iverilog_differs: differs,
        });
    }

    /// A gate or switch instance whose net a continuous assignment drives
    /// as well: the net shows the resolution of the instance's output and
    /// the assignment.
    fn contention(&mut self, kind: GateKind, terminals: &[(&str, Scalar)], other: Scalar) {
        let id = self.cases.len();
        let names: Vec<&str> = terminals.iter().map(|(name, _)| *name).collect();
        let hdl = format!(
            "  {} (y{id}, {});\n  {}\n",
            kind.name(),
            names.join(", "),
            assign_text(&format!("y{id}"), other),
        );
        let output = self.output(kind, None, terminals);
        self.cases.push(Case {
            hdl,
            expected: net_text(&[output, other]),
            iverilog_differs: None,
        });
    }

    /// A switch on a net that the last `rnmos` of a chain drives as well,
    /// which puts a counter-driver at a level no assignment can write.
    fn against_chain(&mut self, kind: GateKind, terminals: &[(&str, Scalar)], link: &Link) {
        let id = self.cases.len();
        let names: Vec<&str> = terminals.iter().map(|(name, _)| *name).collect();
        let hdl = format!(
            "  {} (y{id}, {});\n  rnmos (y{id}, {}, d_st1);\n",
            kind.name(),
            names.join(", "),
            link.source,
        );
        let output = self.output(kind, None, terminals);
        self.cases.push(Case {
            hdl,
            expected: net_text(&[output, link.scalar]),
            iverilog_differs: None,
        });
    }

    /// A pull source on a net of its own.
    fn pull(&mut self, kind: GateKind, drive: Option<Drive>) {
        self.pull_terminals(kind, drive, 1);
    }

    /// One `pullup` or `pulldown` instance of `count` terminals, a case for
    /// each of them.
    fn pull_terminals(&mut self, kind: GateKind, drive: Option<Drive>, count: usize) {
        let first = self.cases.len();
        let strength = drive.map_or_else(String::new, |d| {
            let (side, level) = if kind == GateKind::Pullup {
                ("1", d.strength1)
            } else {
                ("0", d.strength0)
            };
            format!(" ({}{side})", level.as_str())
        });
        let nets = (first..first + count)
            .map(|id| format!("y{id}"))
            .collect::<Vec<_>>()
            .join(", ");
        let outputs = evaluate(kind, drive, &vec![HIGH_Z; count]);
        assert_eq!(outputs.len(), count, "{} terminals", kind.name());
        for (terminal, output) in outputs.into_iter().enumerate() {
            // The instance is written once, with its first terminal's case.
            let hdl = if terminal == 0 {
                format!("  {}{} u{first}({nets});\n", kind.name(), strength)
            } else {
                String::new()
            };
            self.cases.push(Case {
                hdl,
                expected: net_text(&[output]),
                iverilog_differs: None,
            });
        }
    }

    /// The evaluator's output of an instance from its input terminals.
    fn output(&self, kind: GateKind, drive: Option<Drive>, terminals: &[(&str, Scalar)]) -> Scalar {
        let mut inputs = vec![HIGH_Z];
        inputs.extend(terminals.iter().map(|(_, scalar)| *scalar));
        evaluate(kind, drive, &inputs)[0]
    }

    /// The module that prints every net with `%v`, one line per case.
    fn module(&self) -> String {
        let mut source = String::from("module top;\n");
        source.push_str(DATA_NETS);
        source.push_str(self.nets);
        for case in &self.cases {
            source.push_str(&case.hdl);
        }
        source.push_str("  initial begin\n    #1;\n");
        for id in 0..self.cases.len() {
            source.push_str(&format!("    $display(\"%0d %v\", {id}, y{id});\n"));
        }
        source.push_str("    $finish;\n  end\nendmodule\n");
        source
    }
}

/// Every net a fixture printed, by case.
fn parse(text: &str) -> BTreeMap<usize, String> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let id = parts.next()?.parse::<usize>().ok()?;
            Some((id, parts.next()?.to_owned()))
        })
        .collect()
}

/// Compare a fixture with what a reference printed. Every case not under a
/// recorded departure must match, and every departure in `departures` must
/// have a case here.
fn check(name: &str, fixture: &Fixture, output: &str, departures: &[Difference]) {
    let seen = parse(output);
    let mut mismatches = Vec::new();
    let mut compared = 0;
    let mut departed: Vec<Difference> = departures.to_vec();
    for (id, case) in fixture.cases.iter().enumerate() {
        if let Some(difference) = case.iverilog_differs {
            departed.retain(|d| *d != difference);
            continue;
        }
        compared += 1;
        if seen.get(&id) != Some(&case.expected) {
            mismatches.push(format!(
                "{name}: `{}` expected {}, got {:?}",
                case.hdl.trim_end(),
                case.expected,
                seen.get(&id)
            ));
        }
    }
    for difference in departed {
        mismatches.push(format!(
            "{name}: no case needs the recorded difference \"{}\"",
            difference.text()
        ));
    }
    eprintln!(
        "{name}: {} nets compared, {} kept out under a recorded departure, {} mismatches",
        compared,
        fixture.cases.len() - compared,
        mismatches.len()
    );
    for m in mismatches.iter().take(20) {
        eprintln!("{m}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against {name}",
        mismatches.len()
    );
}

fn run_iverilog(dir: &Scratch, name: &str, source: &str) -> String {
    oracle_iverilog::run(dir.path(), name, source, 12)
}

fn run_verilator(dir: &Scratch, name: &str, source: &str) -> String {
    oracle_verilator::run(
        dir.path(),
        name,
        "v",
        source,
        &dir.path().join("obj_dir"),
        &dir.path().join("model"),
    )
}

fn unknown(net: &str) -> bool {
    matches!(net, "d_x" | "d_z")
}

/// The strength tables: every `bufif` and `notif` data and control pair
/// under the default drive and two asymmetric ones, every `nmos` and
/// `pmos` data and control pair over data of every strength, every `cmos`
/// tuple over data of every strength, and a resistive switch of every data
/// on its own, which Icarus Verilog prints at `St` (`Difference`).
fn strength_fixture() -> Fixture {
    let mut fixture = Fixture::default();
    let data = data_sources();
    let controls = controls();
    let drives = [
        None,
        Some(Drive::new(Strength::Weak, Strength::Strong)),
        Some(Drive::new(Strength::Strong, Strength::Weak)),
    ];
    for kind in THREE_STATE {
        for drive in drives {
            for (data, scalar) in data[..4].iter().chain(&data[8..10]) {
                for (control, control_scalar) in &controls {
                    let differs = (matches!(kind, GateKind::Notif0 | GateKind::Notif1)
                        && unknown(control)
                        && !unknown(data))
                    .then_some(Difference::NotifUnknownControlPrintsX);
                    fixture.gate(
                        kind,
                        drive,
                        &[(data, *scalar), (control, *control_scalar)],
                        differs,
                    );
                }
            }
        }
    }
    for kind in [GateKind::Nmos, GateKind::Pmos] {
        for (data, scalar) in &data {
            for (control, control_scalar) in &controls {
                fixture.gate(
                    kind,
                    None,
                    &[(data, *scalar), (control, *control_scalar)],
                    None,
                );
            }
        }
    }
    for kind in [GateKind::Rnmos, GateKind::Rpmos, GateKind::Rcmos] {
        for (data, scalar) in &data {
            if kind == GateKind::Rcmos {
                fixture.gate(
                    kind,
                    None,
                    &[
                        (data, *scalar),
                        ("d_st1", controls[0].1),
                        ("d_st0", controls[1].1),
                    ],
                    Some(Difference::ResistiveSwitchPrintsStrong),
                );
            } else {
                let on = if kind == GateKind::Rnmos {
                    controls[0].1
                } else {
                    controls[1].1
                };
                let on_name = if kind == GateKind::Rnmos {
                    "d_st1"
                } else {
                    "d_st0"
                };
                fixture.gate(
                    kind,
                    None,
                    &[(data, *scalar), (on_name, on)],
                    Some(Difference::ResistiveSwitchPrintsStrong),
                );
            }
        }
    }
    for kind in [GateKind::Cmos] {
        for (data, scalar) in &data {
            for (n, n_scalar) in &controls {
                for (p, p_scalar) in &controls {
                    fixture.gate(
                        kind,
                        None,
                        &[(data, *scalar), (n, *n_scalar), (p, *p_scalar)],
                        None,
                    );
                }
            }
        }
    }
    fixture
}

/// Chains of `rnmos` from a strong `1` and a strong `0`, each net one
/// reduction below the one before it (§7.12): pull, weak, medium, small.
const CHAIN_NETS: &str = "
  wire k_pu1, k_we1, k_me1, k_sm1, k_pu0, k_we0, k_me0, k_sm0;
  rnmos (k_pu1, d_st1, d_st1); rnmos (k_pu0, d_st0, d_st1);
  rnmos (k_we1, k_pu1, d_st1); rnmos (k_we0, k_pu0, d_st1);
  rnmos (k_me1, k_we1, d_st1); rnmos (k_me0, k_we0, d_st1);
  rnmos (k_sm1, k_me1, d_st1); rnmos (k_sm0, k_me0, d_st1);
";

/// One counter-driver made of a chain: the net its last `rnmos` reads and
/// the scalar that switch leaves on its output.
struct Link {
    source: &'static str,
    scalar: Scalar,
}

/// The counter-drivers at pull, weak, medium and small on either value.
/// The levels are written out from the standard's table rather than taken
/// from the evaluator, so the reference confirms them.
fn chain_links() -> Vec<Link> {
    [
        ("d_st1", "d_st0", Strength::Pull),
        ("k_pu1", "k_pu0", Strength::Weak),
        ("k_we1", "k_we0", Strength::Medium),
        ("k_me1", "k_me0", Strength::Small),
    ]
    .into_iter()
    .flat_map(|(one, zero, level)| {
        [
            Link {
                source: one,
                scalar: Scalar::new(Bit::One, Drive::new(Strength::HighZ, level)),
            },
            Link {
                source: zero,
                scalar: Scalar::new(Bit::Zero, Drive::new(level, Strength::HighZ)),
            },
        ]
    })
    .collect()
}

/// The medium and small data a chain net carries, for the contention cases.
fn chain_data() -> Vec<(&'static str, Scalar)> {
    [
        ("k_me1", "k_me0", Strength::Medium),
        ("k_sm1", "k_sm0", Strength::Small),
    ]
    .into_iter()
    .flat_map(|(one, zero, level)| {
        [
            (
                one,
                Scalar::new(Bit::One, Drive::new(Strength::HighZ, level)),
            ),
            (
                zero,
                Scalar::new(Bit::Zero, Drive::new(level, Strength::HighZ)),
            ),
        ]
    })
    .collect()
}

/// The contention cases: a switch or a three-state gate on a net a
/// continuous assignment, or for a switch a chain of `rnmos`, drives as
/// well. Icarus Verilog shows the strength a resistive switch leaves and the
/// `L` or `H` of a `notif` only here.
fn contention_fixture() -> Fixture {
    let mut fixture = Fixture {
        nets: CHAIN_NETS,
        ..Fixture::default()
    };
    let data = data_sources();
    let controls = controls();
    let others = [
        Scalar::new(Bit::Zero, Drive::PULL),
        Scalar::new(Bit::One, Drive::PULL),
        Scalar::new(Bit::Zero, Drive::WEAK),
        Scalar::new(Bit::One, Drive::WEAK),
    ];
    let (on_n, on_p) = (controls[0], controls[1]);
    for kind in [
        GateKind::Nmos,
        GateKind::Pmos,
        GateKind::Rnmos,
        GateKind::Rpmos,
    ] {
        let on = if matches!(kind, GateKind::Nmos | GateKind::Rnmos) {
            on_n
        } else {
            on_p
        };
        for (data, scalar) in &data {
            for control in [on, controls[2], controls[3]] {
                for other in others {
                    fixture.contention(kind, &[(data, *scalar), control], other);
                }
            }
        }
    }
    let links = chain_links();
    for kind in [
        GateKind::Nmos,
        GateKind::Pmos,
        GateKind::Rnmos,
        GateKind::Rpmos,
    ] {
        let on = if matches!(kind, GateKind::Nmos | GateKind::Rnmos) {
            on_n
        } else {
            on_p
        };
        for (data, scalar) in data.iter().chain(&chain_data()) {
            for control in [on, controls[2]] {
                for link in &links {
                    fixture.against_chain(kind, &[(data, *scalar), control], link);
                }
            }
        }
    }
    for kind in [GateKind::Cmos, GateKind::Rcmos] {
        for (data, scalar) in &data {
            for (n, p) in [
                (on_n, on_p),
                (on_n, controls[2]),
                (controls[2], on_p),
                (controls[2], controls[2]),
                (controls[1], controls[2]),
                (controls[2], controls[0]),
                (on_n, on_n),
                (controls[3], controls[3]),
                (controls[3], on_n),
            ] {
                for other in &others[..2] {
                    fixture.contention(kind, &[(data, *scalar), n, p], *other);
                }
            }
        }
    }
    for kind in THREE_STATE {
        let on = if matches!(kind, GateKind::Bufif0 | GateKind::Notif0) {
            controls[1]
        } else {
            controls[0]
        };
        for (data, scalar) in &data {
            for control in [on, controls[2]] {
                for other in others {
                    fixture.contention(kind, &[(data, *scalar), control], other);
                }
            }
        }
    }
    fixture
}

/// Three-state tables, the `nmos` and `pmos` tables on data of every
/// strength and every `cmos` tuple, against Icarus Verilog.
#[test]
fn strength_tables_match_icarus_verilog() {
    if !have_reference(
        "iverilog",
        "the strength tables are compared with Icarus Verilog",
    ) {
        return;
    }
    let fixture = strength_fixture();
    let dir = Scratch::new("iapyx-gate-differential", "tables");
    let output = run_iverilog(&dir, "tables", &fixture.module());
    eprintln!("iverilog: {}", version_banner("iverilog"));
    check("iverilog", &fixture, &output, &ALL_DIFFERENCES);
}

#[test]
fn contention_matches_icarus_verilog() {
    if !have_reference(
        "iverilog",
        "the contention cases are compared with Icarus Verilog",
    ) {
        return;
    }
    let fixture = contention_fixture();
    let dir = Scratch::new("iapyx-gate-differential", "contention");
    let output = run_iverilog(&dir, "contention", &fixture.module());
    eprintln!("iverilog: {}", version_banner("iverilog"));
    check("iverilog", &fixture, &output, &[]);
}

/// The pull sources at their default and at every level a net can be
/// declared with, each on its own and a `pullup` against a `pulldown`, against Icarus Verilog.
#[test]
fn pull_sources_match_icarus_verilog() {
    if !have_reference(
        "iverilog",
        "the pull sources are compared with Icarus Verilog",
    ) {
        return;
    }
    let mut fixture = Fixture::default();
    let levels = [
        Strength::Supply,
        Strength::Strong,
        Strength::Pull,
        Strength::Weak,
    ];
    fixture.pull(GateKind::Pullup, None);
    fixture.pull(GateKind::Pulldown, None);
    for level in levels {
        fixture.pull(GateKind::Pullup, Some(Drive::new(Strength::HighZ, level)));
        fixture.pull(GateKind::Pulldown, Some(Drive::new(level, Strength::HighZ)));
    }
    // One instance with several terminals drives each of them.
    for (kind, drive) in [
        (GateKind::Pullup, None),
        (GateKind::Pulldown, None),
        (
            GateKind::Pullup,
            Some(Drive::new(Strength::HighZ, Strength::Weak)),
        ),
        (
            GateKind::Pulldown,
            Some(Drive::new(Strength::Weak, Strength::HighZ)),
        ),
    ] {
        fixture.pull_terminals(kind, drive, 3);
    }
    for up in levels {
        for down in levels {
            let id = fixture.cases.len();
            let hdl = format!(
                "  pullup ({}1) u{id}(y{id});\n  pulldown ({}0) d{id}(y{id});\n",
                up.as_str(),
                down.as_str()
            );
            let expected = net_text(&[
                Scalar::new(Bit::One, Drive::new(Strength::HighZ, up)),
                Scalar::new(Bit::Zero, Drive::new(down, Strength::HighZ)),
            ]);
            fixture.cases.push(Case {
                hdl,
                expected,
                iverilog_differs: None,
            });
        }
    }
    let dir = Scratch::new("iapyx-gate-differential", "pulls");
    let output = run_iverilog(&dir, "pulls", &fixture.module());
    eprintln!("iverilog: {}", version_banner("iverilog"));
    check("iverilog", &fixture, &output, &[]);
}

/// One output wire of the logic module: the gate, how many inputs it
/// reads, how many outputs the instance has and which of them the wire is.
#[derive(Clone, Copy)]
struct Wire {
    kind: GateKind,
    arity: usize,
    outputs: usize,
    output: usize,
}

/// The logic gates at arities one to four and `buf` and `not` with three
/// outputs, on four input registers; `pullup` and `pulldown` close the
/// module. One `$display` a step prints every wire in `%b`.
fn logic_module(tuples: &[[Bit; 4]], pulls: bool) -> (String, Vec<Wire>) {
    let mut source = String::from("module top;\n  reg i0, i1, i2, i3;\n");
    let mut wires = Vec::new();
    let mut names = Vec::new();
    for kind in LOGIC {
        for arity in 1..=4usize {
            let id = names.len();
            let inputs = (0..arity)
                .map(|k| format!("i{k}"))
                .collect::<Vec<_>>()
                .join(", ");
            source.push_str(&format!("  {} (y{id}, {inputs});\n", kind.name()));
            names.push(format!("y{id}"));
            wires.push(Wire {
                kind,
                arity,
                outputs: 1,
                output: 0,
            });
        }
    }
    for kind in [GateKind::Buf, GateKind::Not] {
        let id = names.len();
        let outs = (0..3)
            .map(|k| format!("y{}", id + k))
            .collect::<Vec<_>>()
            .join(", ");
        source.push_str(&format!("  {} ({outs}, i0);\n", kind.name()));
        for k in 0..3 {
            names.push(format!("y{}", id + k));
            wires.push(Wire {
                kind,
                arity: 1,
                outputs: 3,
                output: k,
            });
        }
    }
    if pulls {
        source.push_str("  wire p1, p2;\n  pullup (p1); pulldown (p2);\n");
        names.push("p1".to_owned());
        names.push("p2".to_owned());
    }
    source.push_str("  initial begin\n");
    for (step, tuple) in tuples.iter().enumerate() {
        let assignments: String = (0..4)
            .map(|k| format!("i{k} = 1'b{}; ", tuple[k].as_char()))
            .collect();
        source.push_str(&format!(
            "    {assignments}#1; $display(\"%0d {}\", {step}, {});\n",
            vec!["%b"; names.len()].join(" "),
            names.join(", ")
        ));
    }
    source.push_str("    $finish;\n  end\nendmodule\n");
    (source, wires)
}

/// What the evaluator gives for every wire of the logic module on one
/// input tuple.
fn logic_expected(wires: &[Wire], tuple: &[Bit; 4], pulls: bool) -> Vec<char> {
    let mut expected = Vec::new();
    for wire in wires {
        let mut terminals = vec![HIGH_Z; wire.outputs];
        terminals.extend(tuple[..wire.arity].iter().map(|b| Scalar::strong(*b)));
        expected.push(
            evaluate(wire.kind, None, &terminals)[wire.output]
                .value
                .as_char(),
        );
    }
    if pulls {
        expected.extend(['1', '0']);
    }
    expected
}

fn logic_mismatches(
    name: &str,
    tuples: &[[Bit; 4]],
    wires: &[Wire],
    pulls: bool,
    text: &str,
) -> Vec<String> {
    // A line is a step when it starts with its number; the `$finish` notice
    // is not one.
    let lines: Vec<Vec<&str>> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|words| words.first().is_some_and(|w| w.parse::<usize>().is_ok()))
        .collect();
    let mut mismatches = Vec::new();
    if lines.len() != tuples.len() {
        mismatches.push(format!(
            "{name}: {} lines of output for {} steps",
            lines.len(),
            tuples.len()
        ));
    }
    for (line, tuple) in lines.iter().zip(tuples) {
        let step = line[0];
        let expected: Vec<char> = logic_expected(wires, tuple, pulls);
        let got: Vec<char> = line[1..]
            .iter()
            .filter_map(|word| word.chars().next())
            .collect();
        if got != expected {
            mismatches.push(format!(
                "{name}: step {step} inputs {}: expected {}, got {}",
                tuple.iter().map(|b| b.as_char()).collect::<String>(),
                expected.iter().collect::<String>(),
                line[1..].join(" ")
            ));
        }
    }
    mismatches
}

/// The lines of a logic module's output that are steps; the `$finish`
/// notice is not one.
fn step_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| {
            line.split_whitespace()
                .next()
                .is_some_and(|w| w.parse::<usize>().is_ok())
        })
        .collect()
}

/// Every tuple of four inputs over the values.
fn tuples(values: &[Bit]) -> Vec<[Bit; 4]> {
    (0..values.len().pow(4))
        .map(|n| {
            let mut digits = n;
            let mut tuple = [Bit::Zero; 4];
            for slot in &mut tuple {
                *slot = values[digits % values.len()];
                digits /= values.len();
            }
            tuple
        })
        .collect()
}

/// The logic gates on four-state inputs: every tuple of `0 1 x z` on the
/// four inputs, so every arity to four sees all of its cases. A `z` input
/// is an unknown input, and the output is printed in `%b`, which shows
/// the value alone.
#[test]
fn logic_gates_match_icarus_verilog_on_four_state_inputs() {
    if !have_reference(
        "iverilog",
        "the four-state logic tables are compared with Icarus Verilog",
    ) {
        return;
    }
    let tuples = tuples(&[Bit::Zero, Bit::One, Bit::X, Bit::Z]);
    let (source, wires) = logic_module(&tuples, true);
    let dir = Scratch::new("iapyx-gate-differential", "logic-four-state");
    let output = run_iverilog(&dir, "logic4", &source);
    eprintln!("iverilog: {}", version_banner("iverilog"));
    let mismatches = logic_mismatches("iverilog", &tuples, &wires, true, &output);
    eprintln!(
        "{} input tuples, {} outputs each, against Icarus Verilog: {} mismatches",
        tuples.len(),
        wires.len() + 2,
        mismatches.len()
    );
    for m in mismatches.iter().take(20) {
        eprintln!("{m}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Icarus Verilog",
        mismatches.len()
    );
}

/// The logic gates on binary inputs, against both references: each must
/// agree with the evaluator, and the two with each other. This is the
/// shared subset; Verilator prints `z` as `0` on a three-state output and
/// models no strength, so it confirms nothing else of this module.
#[test]
fn logic_gates_match_both_references_on_binary_inputs() {
    let needs = "the binary logic tables are compared with both references";
    let have_iverilog = have_reference("iverilog", needs);
    let have_verilator = have_reference("verilator", needs);
    if !have_iverilog && !have_verilator {
        return;
    }
    let tuples = tuples(&[Bit::Zero, Bit::One]);
    let (source, wires) = logic_module(&tuples, true);
    let dir = Scratch::new("iapyx-gate-differential", "logic-binary");
    let mut mismatches = Vec::new();
    let mut icarus: Option<String> = None;
    if have_iverilog {
        let output = run_iverilog(&dir, "logic2", &source);
        eprintln!("iverilog: {}", version_banner("iverilog"));
        mismatches.extend(logic_mismatches("iverilog", &tuples, &wires, true, &output));
        icarus = Some(output);
    }
    if have_verilator {
        let output = run_verilator(&dir, "logic2", &source);
        eprintln!("verilator: {}", version_banner("verilator"));
        mismatches.extend(logic_mismatches(
            "verilator",
            &tuples,
            &wires,
            true,
            &output,
        ));
        if let Some(icarus) = &icarus {
            let (a, b) = (step_lines(icarus), step_lines(&output));
            let disagreements = a.iter().zip(&b).filter(|(x, y)| x != y).count();
            eprintln!(
                "{} input tuples against both references, {} reference disagreements",
                tuples.len(),
                disagreements
            );
            assert_eq!(disagreements, 0, "the references disagree with each other");
        }
    }
    eprintln!(
        "{} input tuples, {} mismatches",
        tuples.len(),
        mismatches.len()
    );
    for m in mismatches.iter().take(20) {
        eprintln!("{m}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}
