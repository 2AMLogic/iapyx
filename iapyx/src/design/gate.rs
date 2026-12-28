//! Evaluation of the built-in gate and switch primitives: the drive each
//! output of an instance takes from its terminals (IEEE 1364-2005 clause 7).
//!
//! [`evaluate`] is pure: it reads the scalar drive of every terminal of one
//! instance and returns the scalar drive of each of its outputs, in
//! terminal order. It does not schedule, delay or resolve a net; the kernel
//! hands the outputs to [`resolve`] as drivers of the output nets. The
//! bidirectional `tran` family, delays, scheduling and the user-defined
//! primitives of [`super::udp`] are outside this module; a `tran` instance
//! has no output terminal and evaluates to nothing.
//!
//! # Terminals
//!
//! A terminal list is the instance's, in the order it is written (§7.1):
//! the outputs first, then the inputs. The first [`GateKind::outputs`]
//! terminals are outputs, and [`evaluate`] returns one [`Scalar`] for each:
//!
//! | primitive | terminals |
//! |---|---|
//! | `and`, `nand`, `or`, `nor`, `xor`, `xnor` | one output, then two or more inputs (§7.2) |
//! | `buf`, `not` | one or more outputs, then exactly one input (§7.3) |
//! | `bufif0`, `bufif1`, `notif0`, `notif1` | output, data, control (§7.4) |
//! | `nmos`, `pmos`, `rnmos`, `rpmos` | output, data, control (§7.5) |
//! | `cmos`, `rcmos` | output, data, n-type control, p-type control (§7.7) |
//! | `pullup`, `pulldown` | one or more outputs, no input (§7.8) |
//!
//! Every output of a `buf`, a `not`, a `pullup` or a `pulldown` is the same
//! drive: the function returns one [`Scalar`] per output terminal and all
//! are equal. Elaboration accepts `pullup p(a, b);`, one instance of two
//! outputs, as Icarus Verilog does; `pullup (a), (b);` is two instances,
//! which the caller evaluates one at a time. An instance with too few
//! terminals, or a fixed-terminal primitive with the wrong count, evaluates
//! to nothing: elaboration reports the instance, and the evaluator never
//! indexes past what it is given.
//!
//! # The scalar drive
//!
//! A [`Scalar`] is a value and a [`Drive`], one strength level per side: the
//! 0 side applies while the value is `0` or `x`, the 1 side while it is `1`
//! or `x`, and `z` drives nothing (§7.10). Net resolution consumes exactly
//! this, so one type is both what a terminal reads and what an output
//! drives:
//!
//! - A decided `0` or `1` uses one side; the other is never consulted.
//! - An `x` with two levels is an *ambiguous strength* (§7.10.4): the output
//!   of a gate of asymmetric drive, such as `(strong1, weak0)` driving `x`,
//!   which `%v` prints `36X`. Each side keeps its own level and its own
//!   polarity, so a switch can reduce the two sides independently.
//! - An `x` with one side at high impedance is the `L` or the `H` of §7.10.2:
//!   `L` is `0` or `z`, `H` is `1` or `z`. They differ in polarity even when
//!   a resolution gives them the same numeric bounds, because a `0` on the
//!   net beats one of them and loses to the other; [`resolve`] reads each as
//!   the two possibilities it is.
//!
//! A switch's data input carries an ambiguous strength the same way: the
//! caller passes the data net's per-side drive, which is exactly what a net
//! with one driver has, and the switch reduces each side. A net whose
//! resolution is `x` over a *range* of levels with no single level per side
//! (§7.10.4) has no single [`Scalar`]; handing such a range to a switch is
//! left to the kernel, which can keep the drivers apart (the gap the
//! `iapyx-value` README records).
//!
//! # Strength defaults and reductions
//!
//! - The logic and three-state gates take the instance's drive strength
//!   (§7.4, §7.10) and default to [`Drive::STRONG`]. The output value is the
//!   gate's function of its inputs and the output drive is the instance's,
//!   whatever the value: an `x` output of `(weak0, strong1)` is `36X`.
//! - `pullup` and `pulldown` take a single strength (§7.8): `pullup
//!   (supply1)` drives a supply `1`; with none given they drive [`Drive::PULL`].
//!   The side they do not drive stays at high impedance.
//! - A switch takes no drive strength. It transfers the data's value and
//!   strength: an `nmos`, `pmos` or `cmos` passes every level through except
//!   supply, which comes out strong (§7.5, §7.7); the resistive `rnmos`,
//!   `rpmos` and `rcmos` reduce every level (§7.10–7.12):
//!
//!   | data | supply | strong | pull | large | medium | small | weak | highz |
//!   |---|---|---|---|---|---|---|---|---|
//!   | nonresistive | strong | strong | pull | large | medium | small | weak | highz |
//!   | resistive | pull | pull | weak | medium | small | small | medium | highz |
//!
//! # Unknowns
//!
//! - For the logic gates, for the three-state gates' data and for every
//!   control, `z` is `x` (§7.2–§7.4): a `z` input is an unknown input.
//! - A three-state gate or a switch whose control is unknown may be on or
//!   off, so a decided data comes out as `L` or `H`, the data or `z` (§7.4,
//!   §7.10.2); unknown data comes out as the unknown at the gate's drive.
//! - A switch passes a `z` data as `z` (§7.5): nothing drives the data, so
//!   nothing drives the output, conducting or not. A three-state gate's `z`
//!   data is `x` instead.
//!
//! [`resolve`]: iapyx_value::strength::resolve

use iapyx_value::strength::Drive;
use iapyx_value::{Bit, Strength};

use super::GateKind;

/// The scalar drive of one terminal: a value and the strength of each of
/// its sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scalar {
    /// The value every reader of the net sees.
    pub value: Bit,
    /// The level it pulls with while its value is `0` or `x` (`strength0`)
    /// and while it is `1` or `x` (`strength1`); a side at high impedance
    /// drives nothing, which makes an `x` an `L` or an `H`.
    pub drive: Drive,
}

/// A high impedance: no value and no strength.
pub const HIGH_Z: Scalar = Scalar::new(Bit::Z, Drive::new(Strength::HighZ, Strength::HighZ));

impl Scalar {
    /// A scalar of the given value and drive.
    #[must_use]
    pub const fn new(value: Bit, drive: Drive) -> Scalar {
        Scalar { value, drive }
    }

    /// A scalar at the default strength of gates.
    #[must_use]
    pub const fn strong(value: Bit) -> Scalar {
        Scalar::new(value, Drive::STRONG)
    }

    /// The levels this scalar contributes to the two sides of a resolution.
    #[must_use]
    pub const fn sides(self) -> (Strength, Strength) {
        self.drive.sides(self.value)
    }

    /// Whether this scalar drives nothing: a `z`, or a value whose side is
    /// at high impedance.
    #[must_use]
    pub fn drives_nothing(self) -> bool {
        let (s0, s1) = self.sides();
        s0 == Strength::HighZ && s1 == Strength::HighZ
    }
}

/// Evaluate one instance of a gate or switch primitive: the scalar drive of
/// each output terminal, in terminal order, from the scalar drive of every
/// terminal in the order the instance is written (§7.1) and the drive
/// strength the instance names, if any.
///
/// The terminals are the outputs first, then the inputs; the module
/// documentation gives the terminal list of each primitive, the strength
/// defaults and what an unknown control or data produces. A `tran` instance
/// has no outputs and evaluates to nothing.
///
/// ```
/// use iapyx::design::gate::{evaluate, Scalar, HIGH_Z};
/// use iapyx::design::{Drive, GateKind, Strength};
/// use iapyx_value::Bit;
///
/// // and (y, 1, x) at the default strength: an unknown at strong.
/// let y = evaluate(GateKind::And, None, &[HIGH_Z, Scalar::strong(Bit::One), Scalar::strong(Bit::X)]);
/// assert_eq!(y, vec![Scalar::strong(Bit::X)]);
///
/// // bufif1 (weak0, strong1) (y, 0, x): a 0 or z at weak, an `L`.
/// let y = evaluate(
///     GateKind::Bufif1,
///     Some(Drive::new(Strength::Weak, Strength::Strong)),
///     &[HIGH_Z, Scalar::strong(Bit::Zero), Scalar::strong(Bit::X)],
/// );
/// assert_eq!(y[0].sides(), (Strength::Weak, Strength::HighZ));
///
/// // rnmos (y, supply 1, 1): the supply comes out at pull.
/// let supply = Scalar::new(Bit::One, Drive::SUPPLY1);
/// let y = evaluate(GateKind::Rnmos, None, &[HIGH_Z, supply, Scalar::strong(Bit::One)]);
/// assert_eq!(y[0].sides(), (Strength::HighZ, Strength::Pull));
/// ```
#[must_use]
pub fn evaluate(kind: GateKind, drive: Option<Drive>, terminals: &[Scalar]) -> Vec<Scalar> {
    let count = terminals.len();
    match kind {
        GateKind::Tran
        | GateKind::Tranif0
        | GateKind::Tranif1
        | GateKind::Rtran
        | GateKind::Rtranif0
        | GateKind::Rtranif1 => Vec::new(),
        GateKind::Pullup | GateKind::Pulldown => {
            let value = if kind == GateKind::Pullup {
                Bit::One
            } else {
                Bit::Zero
            };
            vec![Scalar::new(value, drive.unwrap_or(Drive::PULL)); count]
        }
        GateKind::Buf | GateKind::Not => {
            if count < 2 {
                return Vec::new();
            }
            let input = unknown_as_x(terminals[count - 1].value);
            let value = if kind == GateKind::Not {
                invert(input)
            } else {
                input
            };
            vec![Scalar::new(value, drive.unwrap_or(Drive::STRONG)); count - 1]
        }
        GateKind::Bufif0 | GateKind::Bufif1 | GateKind::Notif0 | GateKind::Notif1 => {
            if count != 3 {
                return Vec::new();
            }
            vec![three_state(
                kind,
                terminals[1].value,
                terminals[2].value,
                drive.unwrap_or(Drive::STRONG),
            )]
        }
        GateKind::Nmos | GateKind::Pmos | GateKind::Rnmos | GateKind::Rpmos => {
            if count != 3 {
                return Vec::new();
            }
            let on = if matches!(kind, GateKind::Nmos | GateKind::Rnmos) {
                Bit::One
            } else {
                Bit::Zero
            };
            let resistive = matches!(kind, GateKind::Rnmos | GateKind::Rpmos);
            vec![conduct(terminals[1], terminals[2].value, on, resistive)]
        }
        GateKind::Cmos | GateKind::Rcmos => {
            if count != 4 {
                return Vec::new();
            }
            vec![cmos(
                terminals[1],
                terminals[2].value,
                terminals[3].value,
                kind == GateKind::Rcmos,
            )]
        }
        GateKind::And
        | GateKind::Nand
        | GateKind::Or
        | GateKind::Nor
        | GateKind::Xor
        | GateKind::Xnor => {
            if count < 2 {
                return Vec::new();
            }
            vec![Scalar::new(
                logic(kind, terminals),
                drive.unwrap_or(Drive::STRONG),
            )]
        }
    }
}

/// `z` reads as `x` on every input of the logic and three-state gates
/// (§7.2–§7.4).
const fn unknown_as_x(value: Bit) -> Bit {
    match value {
        Bit::Z => Bit::X,
        other => other,
    }
}

/// The other decided value; `x` and `z` stay as they are.
const fn invert(value: Bit) -> Bit {
    match value {
        Bit::Zero => Bit::One,
        Bit::One => Bit::Zero,
        other => other,
    }
}

/// The multi-input logic gates on one scalar (§7.2): an `and` is `0` when
/// any input is `0` and `1` when all are; an `or` is `1` when any input is
/// `1` and `0` when all are; `xor` is the parity of the `1` inputs and
/// `xnor` its negation. Any unknown input, `x` or `z`, makes the output
/// `x` unless a controlling input already decides it. `terminals` holds
/// the output first.
fn logic(kind: GateKind, terminals: &[Scalar]) -> Bit {
    let inputs = &terminals[1..];
    let unknown = inputs.iter().any(|s| !s.value.is_known());
    let any = |value: Bit| inputs.iter().any(|s| s.value == value);
    let value = match kind {
        GateKind::And | GateKind::Nand => {
            if any(Bit::Zero) {
                Bit::Zero
            } else if unknown {
                Bit::X
            } else {
                Bit::One
            }
        }
        GateKind::Or | GateKind::Nor => {
            if any(Bit::One) {
                Bit::One
            } else if unknown {
                Bit::X
            } else {
                Bit::Zero
            }
        }
        GateKind::Xor | GateKind::Xnor => {
            if unknown {
                Bit::X
            } else {
                Bit::from_bool(inputs.iter().filter(|s| s.value == Bit::One).count() % 2 == 1)
            }
        }
        _ => unreachable!("a multi-input gate"),
    };
    if matches!(kind, GateKind::Nand | GateKind::Nor | GateKind::Xnor) {
        invert(value)
    } else {
        value
    }
}

/// A three-state gate (§7.4): the data, or its negation, when the control
/// selects it; `z` when the control cuts it off; `L` or `H` when the control
/// is unknown and the data is decided; and the unknown at the gate's drive
/// when the data is unknown (§7.10.2). A `z` data is `x`.
fn three_state(kind: GateKind, data: Bit, control: Bit, drive: Drive) -> Scalar {
    let on = if matches!(kind, GateKind::Bufif0 | GateKind::Notif0) {
        Bit::Zero
    } else {
        Bit::One
    };
    let data = unknown_as_x(data);
    let data = if matches!(kind, GateKind::Notif0 | GateKind::Notif1) {
        invert(data)
    } else {
        data
    };
    match unknown_as_x(control) {
        Bit::X => low_or_high(data, drive),
        control if control == on => Scalar::new(data, drive),
        _ => HIGH_Z,
    }
}

/// The data of a switch, reduced (§7.5, §7.7): its value at the strength a
/// nonresistive switch passes or a resistive one leaves. A `z` data is `z`.
fn pass(data: Scalar, resistive: bool) -> Scalar {
    if data.value == Bit::Z {
        HIGH_Z
    } else {
        Scalar::new(
            data.value,
            Drive::new(
                reduced(data.drive.strength0, resistive),
                reduced(data.drive.strength1, resistive),
            ),
        )
    }
}

/// The data of a switch whose control is unknown (§7.10.2): the reduced
/// data or `z`. A decided data is `L` or `H`. An unknown data keeps its two
/// sides: the `z` the switch may add changes neither the value nor the
/// strength a resolution gives it (§7.10.3, §7.10.4), because the other two
/// possibilities already disagree, so it is not a third one.
fn maybe_conduct(data: Scalar, resistive: bool) -> Scalar {
    match data.value {
        Bit::Zero => Scalar::new(
            Bit::X,
            Drive::new(reduced(data.drive.strength0, resistive), Strength::HighZ),
        ),
        Bit::One => Scalar::new(
            Bit::X,
            Drive::new(Strength::HighZ, reduced(data.drive.strength1, resistive)),
        ),
        _ => pass(data, resistive),
    }
}

/// An `nmos` or a `pmos` (§7.5): the reduced data while the control is the
/// value that turns it on, `z` while it is the other, and `L`, `H` or the
/// reduced unknown while the control is unknown.
fn conduct(data: Scalar, control: Bit, on: Bit, resistive: bool) -> Scalar {
    match unknown_as_x(control) {
        Bit::X => maybe_conduct(data, resistive),
        control if control == on => pass(data, resistive),
        _ => HIGH_Z,
    }
}

/// Whether a switch's control lets it conduct.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Conduction {
    On,
    Off,
    Maybe,
}

/// A `cmos` or an `rcmos` (§7.7): an `nmos` on the n-type control in
/// parallel with a `pmos` on the p-type control, both passing the same
/// data. The output is the reduced data when either conducts for certain,
/// `z` when both are off, and the data or `z` when only unknown controls
/// could turn one on.
fn cmos(data: Scalar, n_control: Bit, p_control: Bit, resistive: bool) -> Scalar {
    let state = |control: Bit, on: Bit| match unknown_as_x(control) {
        Bit::X => Conduction::Maybe,
        control if control == on => Conduction::On,
        _ => Conduction::Off,
    };
    match (state(n_control, Bit::One), state(p_control, Bit::Zero)) {
        (Conduction::On, _) | (_, Conduction::On) => pass(data, resistive),
        (Conduction::Off, Conduction::Off) => HIGH_Z,
        _ => maybe_conduct(data, resistive),
    }
}

/// The level a switch leaves (§7.5, §7.7, §7.10–7.12): every level but
/// supply through a nonresistive switch, and supply as strong; through a
/// resistive switch, the strength reduction of the standard.
fn reduced(strength: Strength, resistive: bool) -> Strength {
    if !resistive {
        return if strength == Strength::Supply {
            Strength::Strong
        } else {
            strength
        };
    }
    match strength {
        Strength::Supply | Strength::Strong => Strength::Pull,
        Strength::Pull => Strength::Weak,
        Strength::Large | Strength::Weak => Strength::Medium,
        Strength::Medium | Strength::Small => Strength::Small,
        Strength::HighZ => Strength::HighZ,
    }
}

/// The drive of an unknown control on a three-state gate (§7.10.2): a
/// decided data is `L` for a `0` or `H` for a `1`, the data or `z`; an
/// unknown data is the unknown at the gate's drive.
fn low_or_high(data: Bit, drive: Drive) -> Scalar {
    match data {
        Bit::Zero => Scalar::new(Bit::X, Drive::new(drive.strength0, Strength::HighZ)),
        Bit::One => Scalar::new(Bit::X, Drive::new(Strength::HighZ, drive.strength1)),
        _ => Scalar::new(Bit::X, drive),
    }
}

#[cfg(test)]
mod tests {
    use super::{evaluate, reduced, Scalar, HIGH_Z};
    use crate::design::{Drive, GateKind, Strength};
    use iapyx_value::strength::{resolve, Driver};
    use iapyx_value::{Bit, Vec4};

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
    const SWITCHES: [GateKind; 4] = [
        GateKind::Nmos,
        GateKind::Pmos,
        GateKind::Rnmos,
        GateKind::Rpmos,
    ];

    fn z_as_x(value: Bit) -> Bit {
        if value == Bit::Z {
            Bit::X
        } else {
            value
        }
    }

    fn invert(value: Bit) -> Bit {
        match value {
            Bit::Zero => Bit::One,
            Bit::One => Bit::Zero,
            other => other,
        }
    }

    /// Every input tuple of the arity, `0 1 x z` last varying fastest.
    fn tuples(arity: usize) -> Vec<Vec<Bit>> {
        let mut all = vec![vec![]];
        for _ in 0..arity {
            all = all
                .iter()
                .flat_map(|prefix| {
                    Bit::ALL.iter().map(move |bit| {
                        let mut tuple = prefix.clone();
                        tuple.push(*bit);
                        tuple
                    })
                })
                .collect();
        }
        all
    }

    fn gate(kind: GateKind, drive: Option<Drive>, inputs: &[Bit]) -> Scalar {
        let mut terminals = vec![HIGH_Z];
        terminals.extend(inputs.iter().map(|b| Scalar::strong(*b)));
        evaluate(kind, drive, &terminals)[0]
    }

    fn three(kind: GateKind, drive: Option<Drive>, data: Bit, control: Bit) -> Scalar {
        evaluate(
            kind,
            drive,
            &[HIGH_Z, Scalar::strong(data), Scalar::strong(control)],
        )[0]
    }

    fn switch(kind: GateKind, data: Scalar, control: Bit) -> Scalar {
        evaluate(kind, None, &[HIGH_Z, data, Scalar::strong(control)])[0]
    }

    /// The strength the one side a scalar drives with.
    fn side(out: Scalar) -> Strength {
        let (s0, s1) = out.sides();
        if s0 == Strength::HighZ {
            s1
        } else {
            s0
        }
    }

    /// Resolve the drivers on a one-bit net: the value and its two bounds.
    fn net(drivers: &[Scalar]) -> (String, Vec<u8>, Vec<u8>) {
        let values: Vec<Vec4> = drivers
            .iter()
            .map(|d| Vec4::from_bits(&[d.value]))
            .collect();
        let r = resolve(
            &drivers
                .iter()
                .zip(&values)
                .map(|(d, v)| Driver {
                    drive: d.drive,
                    value: v,
                })
                .collect::<Vec<_>>(),
        );
        (r.value.to_string(), r.strength_low, r.strength_high)
    }

    /// The two-input tables of IEEE 1364-2005 §7.2, with `z` as `x`.
    fn table(kind: GateKind, a: Bit, b: Bit) -> Bit {
        let (a, b) = (z_as_x(a), z_as_x(b));
        match kind {
            GateKind::And if a == Bit::Zero || b == Bit::Zero => Bit::Zero,
            GateKind::And if a == Bit::One && b == Bit::One => Bit::One,
            GateKind::Or if a == Bit::One || b == Bit::One => Bit::One,
            GateKind::Or if a == Bit::Zero && b == Bit::Zero => Bit::Zero,
            GateKind::Xor if a.is_known() && b.is_known() => invert(Bit::from_bool(a == b)),
            _ => Bit::X,
        }
    }

    /// The value a multi-input gate gives, by folding its two-input table
    /// and negating for `nand`, `nor` and `xnor`.
    fn folded(kind: GateKind, inputs: &[Bit]) -> Bit {
        let base = match kind {
            GateKind::And | GateKind::Nand => GateKind::And,
            GateKind::Or | GateKind::Nor => GateKind::Or,
            _ => GateKind::Xor,
        };
        let mut value = z_as_x(inputs[0]);
        for next in &inputs[1..] {
            value = table(base, value, *next);
        }
        if matches!(kind, GateKind::Nand | GateKind::Nor | GateKind::Xnor) {
            invert(value)
        } else {
            value
        }
    }

    #[test]
    fn switches_reduce_strengths_as_the_standard_tables_do() {
        let nonresistive = [
            (Strength::Supply, Strength::Strong),
            (Strength::Strong, Strength::Strong),
            (Strength::Pull, Strength::Pull),
            (Strength::Large, Strength::Large),
            (Strength::Medium, Strength::Medium),
            (Strength::Small, Strength::Small),
            (Strength::Weak, Strength::Weak),
            (Strength::HighZ, Strength::HighZ),
        ];
        let resistive = [
            (Strength::Supply, Strength::Pull),
            (Strength::Strong, Strength::Pull),
            (Strength::Pull, Strength::Weak),
            (Strength::Large, Strength::Medium),
            (Strength::Medium, Strength::Small),
            (Strength::Small, Strength::Small),
            (Strength::Weak, Strength::Medium),
            (Strength::HighZ, Strength::HighZ),
        ];
        for strength in Strength::ALL {
            let plain = nonresistive.iter().find(|(s, _)| *s == strength).unwrap().1;
            assert_eq!(reduced(strength, false), plain, "nonresistive {strength:?}");
            let reduced_to = resistive.iter().find(|(s, _)| *s == strength).unwrap().1;
            assert_eq!(
                reduced(strength, true),
                reduced_to,
                "resistive {strength:?}"
            );
        }
    }

    #[test]
    fn multi_input_gates_follow_their_tables_at_every_arity() {
        for kind in LOGIC {
            for arity in 1..=4 {
                for inputs in tuples(arity) {
                    assert_eq!(
                        gate(kind, None, &inputs).value,
                        folded(kind, &inputs),
                        "{kind:?} {inputs:?}"
                    );
                }
            }
        }
    }

    /// Above three inputs: five inputs through each gate, the parity of
    /// the `xor` and `xnor` over any number of inputs, and a controlling
    /// input anywhere in the list.
    #[test]
    fn more_than_three_inputs_still_control_and_count_parity() {
        let five = [Bit::One, Bit::One, Bit::One, Bit::Zero, Bit::Zero];
        for kind in LOGIC {
            assert_eq!(
                gate(kind, None, &five).value,
                folded(kind, &five),
                "{kind:?}"
            );
        }
        for ones in 0..=6u32 {
            let inputs: Vec<Bit> = (0..6).map(|i| Bit::from_bool(i < ones as usize)).collect();
            assert_eq!(
                gate(GateKind::Xor, None, &inputs).value,
                Bit::from_bool(ones % 2 == 1)
            );
            assert_eq!(
                gate(GateKind::Xnor, None, &inputs).value,
                Bit::from_bool(ones % 2 == 0)
            );
        }
        for position in 0..5 {
            let mut inputs = vec![Bit::X; 5];
            inputs[position] = Bit::Zero;
            assert_eq!(gate(GateKind::And, None, &inputs).value, Bit::Zero);
            assert_eq!(gate(GateKind::Nand, None, &inputs).value, Bit::One);
            inputs[position] = Bit::One;
            assert_eq!(gate(GateKind::Or, None, &inputs).value, Bit::One);
            assert_eq!(gate(GateKind::Nor, None, &inputs).value, Bit::Zero);
            inputs[position] = Bit::Z;
            assert_eq!(gate(GateKind::And, None, &inputs).value, Bit::X);
        }
    }

    #[test]
    fn a_controlling_input_decides_and_an_unknown_one_does_not() {
        for kind in LOGIC {
            for unknown in [Bit::X, Bit::Z] {
                for other in [Bit::Zero, Bit::One, Bit::X, Bit::Z] {
                    assert_eq!(
                        gate(kind, None, &[unknown, other]).value,
                        gate(kind, None, &[Bit::X, other]).value,
                        "{kind:?} z is x"
                    );
                }
                let (controlling, decided) = match kind {
                    GateKind::And => (Bit::Zero, Bit::Zero),
                    GateKind::Nand => (Bit::Zero, Bit::One),
                    GateKind::Or => (Bit::One, Bit::One),
                    GateKind::Nor => (Bit::One, Bit::Zero),
                    _ => continue,
                };
                assert_eq!(
                    gate(kind, None, &[controlling, unknown]).value,
                    decided,
                    "{kind:?}"
                );
                assert_eq!(
                    gate(kind, None, &[unknown, controlling]).value,
                    decided,
                    "{kind:?}"
                );
                assert_eq!(
                    gate(kind, None, &[unknown, controlling, unknown]).value,
                    decided
                );
                let neutral = invert(controlling);
                assert_eq!(
                    gate(kind, None, &[unknown, neutral]).value,
                    Bit::X,
                    "{kind:?}"
                );
                assert_eq!(
                    gate(kind, None, &[unknown, neutral, unknown]).value,
                    Bit::X,
                    "{kind:?}"
                );
            }
            assert_eq!(gate(kind, None, &[Bit::X, Bit::X]).value, Bit::X);
            assert_eq!(gate(kind, None, &[Bit::Z, Bit::Z]).value, Bit::X);
            let decided = gate(kind, None, &[invert(Bit::One), Bit::One]).value;
            assert_ne!(decided, Bit::X, "{kind:?}");
        }
    }

    #[test]
    fn buf_and_not_give_every_output_the_same_drive() {
        for input in Bit::ALL {
            let expected = Scalar::strong(z_as_x(input));
            let mut terminals = vec![HIGH_Z; 3];
            terminals.push(Scalar::strong(input));
            assert_eq!(evaluate(GateKind::Buf, None, &terminals), vec![expected; 3]);
            assert_eq!(
                evaluate(GateKind::Not, None, &terminals),
                vec![Scalar::strong(invert(expected.value)); 3]
            );
        }
        let drive = Drive::new(Strength::Weak, Strength::Pull);
        assert_eq!(
            evaluate(
                GateKind::Buf,
                Some(drive),
                &[HIGH_Z, Scalar::strong(Bit::X)]
            ),
            vec![Scalar::new(Bit::X, drive)]
        );
        assert!(evaluate(GateKind::Buf, None, &[HIGH_Z]).is_empty());
        assert!(evaluate(GateKind::And, None, &[HIGH_Z]).is_empty());
        assert!(evaluate(GateKind::Nmos, None, &[HIGH_Z, HIGH_Z]).is_empty());
        assert!(evaluate(GateKind::Cmos, None, &[HIGH_Z, HIGH_Z, HIGH_Z]).is_empty());
        assert!(evaluate(GateKind::Pullup, None, &[]).is_empty());
    }

    #[test]
    fn a_logic_output_takes_the_instance_drive_whatever_the_value() {
        let weak_strong = Drive::new(Strength::Weak, Strength::Strong);
        assert_eq!(
            gate(GateKind::And, Some(weak_strong), &[Bit::One, Bit::X]),
            Scalar::new(Bit::X, weak_strong)
        );
        assert_eq!(
            gate(GateKind::Buf, Some(weak_strong), &[Bit::X]).sides(),
            (Strength::Weak, Strength::Strong)
        );
        assert_eq!(
            gate(GateKind::Buf, Some(weak_strong), &[Bit::Zero]).sides(),
            (Strength::Weak, Strength::HighZ)
        );
        assert_eq!(
            gate(GateKind::Buf, Some(weak_strong), &[Bit::One]).sides(),
            (Strength::HighZ, Strength::Strong)
        );
        assert_eq!(
            gate(GateKind::Nand, Some(weak_strong), &[Bit::Zero, Bit::One]).sides(),
            (Strength::HighZ, Strength::Strong)
        );
    }

    #[test]
    fn three_state_gates_follow_their_tables_under_every_control() {
        for kind in THREE_STATE {
            let on = if matches!(kind, GateKind::Bufif0 | GateKind::Notif0) {
                Bit::Zero
            } else {
                Bit::One
            };
            for data in Bit::ALL {
                for control in Bit::ALL {
                    let got = three(kind, None, data, control);
                    let value = if matches!(kind, GateKind::Notif0 | GateKind::Notif1) {
                        invert(z_as_x(data))
                    } else {
                        z_as_x(data)
                    };
                    let expected = match control {
                        c if c == on => value,
                        Bit::X | Bit::Z => match value {
                            Bit::Zero | Bit::One => Bit::X,
                            other => other,
                        },
                        _ => Bit::Z,
                    };
                    assert_eq!(got.value, expected, "{kind:?} {data:?} {control:?}");
                    if control == Bit::Z {
                        assert_eq!(
                            got,
                            three(kind, None, data, Bit::X),
                            "{kind:?} {data:?} z control"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_unknown_control_keeps_which_side_of_high_impedance_is_open() {
        for kind in THREE_STATE {
            for (data, value) in [(Bit::Zero, Bit::Zero), (Bit::One, Bit::One)] {
                let out = three(kind, None, data, Bit::X);
                assert_eq!(out.value, Bit::X, "{kind:?}");
                let (s0, s1) = out.sides();
                assert!(
                    (s0, s1) == (Strength::Strong, Strength::HighZ)
                        || (s0, s1) == (Strength::HighZ, Strength::Strong),
                    "{kind:?} {data:?}"
                );
                let _ = value;
            }
            for data in [Bit::X, Bit::Z] {
                assert_eq!(three(kind, None, data, Bit::X), Scalar::strong(Bit::X));
            }
        }
        let l = three(GateKind::Bufif1, None, Bit::Zero, Bit::X);
        assert_eq!(l.sides(), (Strength::Strong, Strength::HighZ));
        let h = three(GateKind::Bufif1, None, Bit::One, Bit::X);
        assert_eq!(h.sides(), (Strength::HighZ, Strength::Strong));
        assert_eq!(three(GateKind::Bufif0, None, Bit::Zero, Bit::X), l);
        assert_eq!(three(GateKind::Notif1, None, Bit::One, Bit::X), l);
        assert_eq!(three(GateKind::Notif0, None, Bit::Zero, Bit::X), h);
    }

    #[test]
    fn an_unknown_control_takes_the_asymmetric_drive_of_its_side() {
        let drive = Drive::new(Strength::Weak, Strength::Strong);
        let l = three(GateKind::Bufif1, Some(drive), Bit::Zero, Bit::X);
        assert_eq!(l.sides(), (Strength::Weak, Strength::HighZ));
        let h = three(GateKind::Bufif1, Some(drive), Bit::One, Bit::X);
        assert_eq!(h.sides(), (Strength::HighZ, Strength::Strong));
        assert_eq!(three(GateKind::Bufif0, Some(drive), Bit::Zero, Bit::X), l);
        assert_eq!(three(GateKind::Notif1, Some(drive), Bit::One, Bit::X), l);
        assert_eq!(three(GateKind::Notif0, Some(drive), Bit::Zero, Bit::X), h);
        assert_eq!(
            three(GateKind::Bufif1, Some(drive), Bit::Z, Bit::One),
            Scalar::new(Bit::X, drive)
        );
        assert_eq!(
            three(GateKind::Bufif1, Some(drive), Bit::Zero, Bit::One).sides(),
            (Strength::Weak, Strength::HighZ)
        );
        assert_eq!(
            three(GateKind::Bufif1, Some(drive), Bit::One, Bit::One).sides(),
            (Strength::HighZ, Strength::Strong)
        );
        let flipped = Drive::new(Strength::Strong, Strength::Weak);
        assert_eq!(
            three(GateKind::Bufif1, Some(flipped), Bit::Zero, Bit::X).sides(),
            (Strength::Strong, Strength::HighZ)
        );
    }

    /// The `L` and the `H` of an unknown control are not an `x` at the
    /// gate's drive: against a pull 0 the `L` of a strong `bufif1` gives
    /// `650` and a plain `x` gives `StX`; against a pull 1 the `H` of a
    /// `notif0` gives `651` and a plain `x` gives `56X` (§7.10.2–7.10.4).
    #[test]
    fn an_unknown_control_differs_from_a_plain_unknown_downstream() {
        let pull0 = Scalar::new(Bit::Zero, Drive::PULL);
        let pull1 = Scalar::new(Bit::One, Drive::PULL);
        let plain = Scalar::strong(Bit::X);
        let l = three(GateKind::Bufif1, None, Bit::Zero, Bit::X);
        assert_eq!(net(&[l, pull0]), ("0".to_string(), vec![5], vec![6]));
        assert_eq!(net(&[l, pull1]).0, "x");
        assert_eq!(net(&[plain, pull0]).0, "x");
        let h = three(GateKind::Notif0, None, Bit::Zero, Bit::X);
        assert_eq!(net(&[h, pull1]), ("1".to_string(), vec![5], vec![6]));
        assert_eq!(net(&[h, pull0]).0, "x");
        assert_eq!(net(&[plain, pull1]).0, "x");
    }

    #[test]
    fn switches_follow_their_tables_under_every_control() {
        for kind in SWITCHES {
            let on = if matches!(kind, GateKind::Nmos | GateKind::Rnmos) {
                Bit::One
            } else {
                Bit::Zero
            };
            for data in Bit::ALL {
                for control in Bit::ALL {
                    let got = switch(kind, Scalar::strong(data), control);
                    let expected = match control {
                        c if c == on => data,
                        c if c == invert(on) => Bit::Z,
                        _ => match data {
                            Bit::Zero | Bit::One => Bit::X,
                            other => other,
                        },
                    };
                    assert_eq!(got.value, expected, "{kind:?} {data:?} {control:?}");
                    if control == Bit::Z {
                        assert_eq!(
                            got,
                            switch(kind, Scalar::strong(data), Bit::X),
                            "{kind:?} {data:?} z control"
                        );
                    }
                }
            }
            // A z data is z through a conducting switch, not x.
            assert_eq!(switch(kind, Scalar::strong(Bit::Z), on).value, Bit::Z);
            assert_eq!(switch(kind, Scalar::strong(Bit::Z), Bit::X).value, Bit::Z);
        }
    }

    #[test]
    fn a_switch_passes_its_data_strength_and_a_resistive_one_reduces_it() {
        let table = [
            (Strength::Supply, Strength::Strong, Strength::Pull),
            (Strength::Strong, Strength::Strong, Strength::Pull),
            (Strength::Pull, Strength::Pull, Strength::Weak),
            (Strength::Large, Strength::Large, Strength::Medium),
            (Strength::Medium, Strength::Medium, Strength::Small),
            (Strength::Small, Strength::Small, Strength::Small),
            (Strength::Weak, Strength::Weak, Strength::Medium),
        ];
        for (strength, plain, resistive) in table {
            for value in [Bit::Zero, Bit::One] {
                let data = Scalar::new(value, Drive::new(strength, strength));
                for (on, kind) in [(Bit::One, GateKind::Nmos), (Bit::Zero, GateKind::Pmos)] {
                    let out = switch(kind, data, on);
                    assert_eq!(
                        (out.value, side(out)),
                        (value, plain),
                        "{kind:?} {strength:?}"
                    );
                    let resistive_kind = match kind {
                        GateKind::Nmos => GateKind::Rnmos,
                        _ => GateKind::Rpmos,
                    };
                    let out = switch(resistive_kind, data, on);
                    assert_eq!(
                        (out.value, side(out)),
                        (value, resistive),
                        "{resistive_kind:?} {strength:?}"
                    );
                    let maybe = switch(resistive_kind, data, Bit::X);
                    assert_eq!((maybe.value, side(maybe)), (Bit::X, resistive));
                }
            }
        }
        let data = Scalar::new(Bit::One, Drive::new(Strength::HighZ, Strength::Supply));
        assert_eq!(
            switch(GateKind::Nmos, data, Bit::One).sides(),
            (Strength::HighZ, Strength::Strong)
        );
        assert_eq!(
            switch(GateKind::Rnmos, data, Bit::One).sides(),
            (Strength::HighZ, Strength::Pull)
        );
    }

    /// An ambiguous data keeps a level per side, so the switch reduces
    /// each side on its own: `(strong1, weak0) x` is `36X`, a weak 0 or a
    /// strong 1; through an `rnmos` it is `25X`, a medium 0 or a pull 1.
    #[test]
    fn a_switch_keeps_the_polarity_of_an_ambiguous_data() {
        let ambiguous = Scalar::new(Bit::X, Drive::new(Strength::Weak, Strength::Strong));
        assert_eq!(
            switch(GateKind::Nmos, ambiguous, Bit::One).sides(),
            (Strength::Weak, Strength::Strong)
        );
        let out = switch(GateKind::Rnmos, ambiguous, Bit::One);
        assert_eq!(out.sides(), (Strength::Medium, Strength::Pull));
        assert_eq!(switch(GateKind::Rnmos, ambiguous, Bit::X), out);
        assert_eq!(switch(GateKind::Rnmos, ambiguous, Bit::Zero).value, Bit::Z);
        let flipped = Scalar::new(Bit::X, Drive::new(Strength::Strong, Strength::Weak));
        assert_eq!(
            switch(GateKind::Rpmos, flipped, Bit::Zero).sides(),
            (Strength::Pull, Strength::Medium)
        );
        // Downstream, the polarity decides: a pull 1 against the medium 0
        // or pull 1 gives `Pu1`, a pull 0 gives `PuX`, a weak 0 `35X` and a
        // weak 1 `531`; with the sides swapped the pull 1 would give `PuX`.
        assert_eq!(
            net(&[out, Scalar::new(Bit::One, Drive::PULL)]),
            ("1".to_string(), vec![5], vec![5])
        );
        assert_eq!(
            net(&[out, Scalar::new(Bit::Zero, Drive::PULL)]),
            ("x".to_string(), vec![5], vec![5])
        );
        assert_eq!(
            net(&[out, Scalar::new(Bit::Zero, Drive::WEAK)]),
            ("x".to_string(), vec![3], vec![5])
        );
        assert_eq!(
            net(&[out, Scalar::new(Bit::One, Drive::WEAK)]),
            ("1".to_string(), vec![3], vec![5])
        );
        let swapped = switch(GateKind::Rnmos, flipped, Bit::One);
        assert_eq!(net(&[swapped, Scalar::new(Bit::One, Drive::PULL)]).0, "x");
        assert_eq!(net(&[swapped, Scalar::new(Bit::Zero, Drive::PULL)]).0, "0");
    }

    #[test]
    fn cmos_resolves_its_two_switches() {
        for kind in [GateKind::Cmos, GateKind::Rcmos] {
            for data in Bit::ALL {
                for n in Bit::ALL {
                    for p in Bit::ALL {
                        let out = evaluate(
                            kind,
                            None,
                            &[
                                HIGH_Z,
                                Scalar::strong(data),
                                Scalar::strong(n),
                                Scalar::strong(p),
                            ],
                        )[0];
                        let (n, p) = (z_as_x(n), z_as_x(p));
                        let expected = if n == Bit::One || p == Bit::Zero {
                            data
                        } else if n == Bit::Zero && p == Bit::One {
                            Bit::Z
                        } else {
                            match data {
                                Bit::Zero | Bit::One => Bit::X,
                                other => other,
                            }
                        };
                        assert_eq!(out.value, expected, "{kind:?} {data:?} {n:?} {p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_cmos_output_is_the_data_at_the_reduced_strength() {
        let supply = Scalar::new(Bit::One, Drive::SUPPLY1);
        let out = |kind, n, p| {
            evaluate(
                kind,
                None,
                &[HIGH_Z, supply, Scalar::strong(n), Scalar::strong(p)],
            )[0]
        };
        assert_eq!(
            side(out(GateKind::Cmos, Bit::One, Bit::X)),
            Strength::Strong
        );
        assert_eq!(
            side(out(GateKind::Cmos, Bit::X, Bit::Zero)),
            Strength::Strong
        );
        assert_eq!(
            side(out(GateKind::Rcmos, Bit::One, Bit::One)),
            Strength::Pull
        );
        let maybe = out(GateKind::Cmos, Bit::X, Bit::X);
        assert_eq!(maybe.sides(), (Strength::HighZ, Strength::Strong));
        assert_eq!(out(GateKind::Cmos, Bit::X, Bit::X).value, Bit::X);
        let both_off = out(GateKind::Cmos, Bit::Zero, Bit::One);
        assert_eq!(both_off.value, Bit::Z);
    }

    #[test]
    fn pull_sources_drive_their_fixed_value() {
        assert_eq!(
            evaluate(GateKind::Pullup, None, &[HIGH_Z]),
            vec![Scalar::new(Bit::One, Drive::PULL)]
        );
        assert_eq!(
            evaluate(GateKind::Pulldown, None, &[HIGH_Z]),
            vec![Scalar::new(Bit::Zero, Drive::PULL)]
        );
        for strength in [
            Strength::Supply,
            Strength::Strong,
            Strength::Pull,
            Strength::Weak,
        ] {
            let up = Drive::new(Strength::HighZ, strength);
            let down = Drive::new(strength, Strength::HighZ);
            assert_eq!(
                evaluate(GateKind::Pullup, Some(up), &[HIGH_Z]),
                vec![Scalar::new(Bit::One, up)]
            );
            assert_eq!(
                evaluate(GateKind::Pulldown, Some(down), &[HIGH_Z]),
                vec![Scalar::new(Bit::Zero, down)]
            );
            assert_eq!(
                side(evaluate(GateKind::Pullup, Some(up), &[HIGH_Z])[0]),
                strength
            );
            assert_eq!(
                side(evaluate(GateKind::Pulldown, Some(down), &[HIGH_Z])[0]),
                strength
            );
        }
    }

    #[test]
    fn a_pull_instance_drives_every_terminal() {
        for (kind, value, default) in [
            (GateKind::Pullup, Bit::One, Drive::PULL),
            (GateKind::Pulldown, Bit::Zero, Drive::PULL),
        ] {
            let named = if kind == GateKind::Pullup {
                Drive::new(Strength::HighZ, Strength::Weak)
            } else {
                Drive::new(Strength::Weak, Strength::HighZ)
            };
            for (drive, expected) in [(None, default), (Some(named), named)] {
                for count in 0..=3 {
                    assert_eq!(
                        evaluate(kind, drive, &vec![HIGH_Z; count]),
                        vec![Scalar::new(value, expected); count]
                    );
                }
            }
        }
    }

    #[test]
    fn tran_instances_evaluate_to_nothing() {
        for kind in [
            GateKind::Tran,
            GateKind::Tranif0,
            GateKind::Tranif1,
            GateKind::Rtran,
            GateKind::Rtranif0,
            GateKind::Rtranif1,
        ] {
            assert!(evaluate(kind, None, &[HIGH_Z, Scalar::strong(Bit::One)]).is_empty());
        }
    }
}
