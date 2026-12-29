# The gate and switch primitives

`iapyx::design::gate::evaluate` gives the drive of every output of an
instance of a built-in gate or switch primitive from the scalar drive of its
terminals (IEEE 1364-2005 clause 7). It is a pure function: it reads one
instance and returns what each of its outputs drives. It does not schedule,
delay or resolve a net. The elaborated design records each gate instance and
a process for it ([elaborated-design.md](elaborated-design.md)); the kernel
that will run those processes does not exist yet, so the evaluator is
checked on its own, by the clause-derived tables of its unit tests and by
the differential test below.

## The scalar drive

A [`Scalar`](../iapyx/src/design/gate.rs) is a value and a
[`Drive`](../iapyx-value/src/strength.rs), one strength level per side:
the 0 side applies while the value is `0` or `x`, the 1 side while it is `1`
or `x`, and `z` drives nothing (§7.10). This is what a net resolution
consumes, so one type is both what a terminal reads and what an output
drives.

- A decided `0` or `1` uses one side; the other is never consulted.
- An `x` with two levels is an *ambiguous strength* (§7.10.4): a weak `0` or
  a strong `1` for `(weak0, strong1)`, which `%v` prints `36X`. Each side
  keeps its own level and its own polarity.
- An `x` with one side at high impedance is the `L` or the `H` of §7.10.2:
  `L` is `0` or `z`, `H` is `1` or `z`. They are different drives even when
  a resolution would give them the same numeric bounds, because a `0` on the
  net beats the `H` and ties the `L`.

A switch's data input carries an ambiguous strength the same way: the caller
passes the data net's per-side drive, and the switch reduces each side. A
net whose resolution is `x` over a *range* of levels with no single level
per side (§7.10.4) has no single `Scalar`; handing such a range to a switch
is left to the kernel, which can keep the drivers apart. The gap the
`iapyx-value` README records stands until then.

## Terminals and strengths

The terminals are the instance's, in the order it is written (§7.1): the
outputs first, then the inputs. `evaluate` returns one `Scalar` per output
terminal.

| Primitive | Terminals | Strength |
|---|---|---|
| `and`, `nand`, `or`, `nor`, `xor`, `xnor` (§7.2) | one output, then two or more inputs | the instance's drive, `(strong0, strong1)` by default |
| `buf`, `not` (§7.3) | one or more outputs, then exactly one input | as above; every output is the same drive |
| `bufif0`, `bufif1`, `notif0`, `notif1` (§7.4) | output, data, control | as above |
| `nmos`, `pmos` (§7.5) | output, data, control | none: the data's strength passes, supply as strong |
| `rnmos`, `rpmos` (§7.5) | output, data, control | none: the data's strength is reduced |
| `cmos`, `rcmos` (§7.7) | output, data, n-type control, p-type control | as `nmos` and `pmos`; an `nmos` and a `pmos` in parallel |
| `pullup`, `pulldown` (§7.8) | one or more outputs, no input | a pull by default; the one strength the instance names |
| `tran`, `tranif0`, `tranif1`, `rtran`, `rtranif0`, `rtranif1` (§7.6) | — | not evaluated: no output terminal |

Elaboration accepts `pullup p(a, b);`, one instance of two outputs, as
Icarus Verilog does: every terminal takes the same drive. `pullup (a), (b);`
is two instances, which the caller evaluates one at a time.

## Rules

- **Logic gates.** An `and` is `0` when any input is `0` and `1` when all
  are; an `or` is `1` when any input is `1`; `xor` is the parity of the `1`
  inputs; `nand`, `nor` and `xnor` are their negations. Any input that is
  `x` or `z` makes the output `x` unless a controlling input already decides
  it. The output takes the instance's drive whatever its value.
- **Three-state gates.** The control selects the data, or its negation for
  a `notif`; the other control value gives `z`. An unknown control may
  select or cut off, so a decided data comes out as `L` or `H`, and unknown
  data as `x` at the gate's drive. A `z` data is `x`.
- **Switches.** A switch passes its data's value and strength while its
  control turns it on and gives `z` while off; an unknown control gives the
  data or `z` as for the three-state gates. A `z` data is `z`: nothing
  drives the data, so nothing drives the output. The reductions (§7.10–7.12):

  | data | supply | strong | pull | large | medium | small | weak | highz |
  |---|---|---|---|---|---|---|---|---|
  | `nmos`, `pmos`, `cmos` | strong | strong | pull | large | medium | small | weak | highz |
  | `rnmos`, `rpmos`, `rcmos` | pull | pull | weak | medium | small | small | medium | highz |

- **Out of scope.** The bidirectional `tran` family, delays, scheduling,
  pass-network solving and the user-defined primitives, which have their own
  tables.

## Tests

The unit tests of `iapyx/src/design/gate.rs` are the clause-derived tables:
every four-state input combination of the six logic gates at arities one to
four, with parity and controlling inputs checked above three inputs; every
`buf` and `not` input with several outputs; every data and control pair of
the four three-state gates under the default and an asymmetric drive; every
table entry of the four switches and all 64 control tuples of each `cmos`,
with the full reduction table at every level; and the pull sources. They
include the downstream checks: an `L` against a pull `0` gives `650` where
a plain `x` gives `StX`, an `H` against a pull `1` gives `651`, and an
ambiguous data keeps its polarity through a resistive switch (`Pu1` against
a pull `1`, `PuX` against a pull `0`).

`iapyx/tests/gate_differential.rs` writes the same instances as Verilog
fixtures, generated from its case tables, runs them through the pinned
references and compares every net as `%v` prints it.

```sh
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
  cargo test -p iapyx --test gate_differential -- --nocapture
```

| Fixture | Compared with | Result on 2026-12-28 |
|---|---|---|
| Logic gates at arities one to four, `buf` and `not` with three outputs, `pullup` and `pulldown`, every four-state tuple of four inputs | Icarus Verilog 13.0 | 256 tuples, 32 outputs each, 0 mismatches |
| The same on every binary tuple | both references | 16 tuples, 0 mismatches, 0 reference disagreements |
| Every `bufif` and `notif` table under three drives, `nmos` and `pmos` over data of every writable strength, every `cmos` tuple over data of every writable strength | Icarus Verilog 13.0 | 576 nets, 0 mismatches |
| Three-state gates and switches on a net a pull or weak assignment drives as well; switches also against a chain of `rnmos` at pull, weak, medium and small | Icarus Verilog 13.0 | 2776 nets, 0 mismatches |
| `pullup` and `pulldown` at every strength, alone and against each other, and one instance of three terminals of each | Icarus Verilog 13.0 | 38 nets, 0 mismatches |

### Reference limitations

- **Charge strengths.** Icarus Verilog 13.0 has no `trireg`, and a net
  declaration takes none of `small`, `medium` and `large`. A chain of
  `rnmos` from a strong source reaches the lower two, one reduction a
  switch: pull, weak, medium, small. The contention fixture uses such chains
  as counter-drivers, which tells every level from pull down apart, and as
  `medium` and `small` data. No reduction of a stronger level gives `large`,
  so the `large` row cannot be written in a fixture a reference runs; the
  unit tests alone check it.
- **Verilator 5.054.** Two-state: it prints `z` as `0` for the output of a
  three-state gate and models no strength, rejects `rnmos`, `rpmos`, `cmos`
  and `rcmos`, and rejects an explicit pull strength (`Unsupported: pullup
  strength`). It confirms the logic subset and the value of the pull
  sources.

### Where Icarus Verilog 13.0 departs from the standard

Both departures are in what a lone output prints; in contention the
simulator agrees with the standard and with the evaluator on every compared
case. The differential test keeps the display cases out of its comparison
under the record that names them and fails if a record has no case.

| Case | Icarus Verilog 13.0 | Standard | Compared instead by |
|---|---|---|---|
| `notif0` or `notif1` with an unknown control and decided data | `StX`, or `36X` under `(weak0, strong1)` | `H` for data `0`, `L` for data `1`, at the drive's side (§7.4, §7.10.2) | contention: the gate gives `651` against a pull `1`, as the `H` it is |
| an `rnmos`, `rpmos` or `rcmos` output on its own | `St1` for a supply, strong, pull or weak data; `StX` for an unknown control | the reduced level, `Pu1` for a supply data; `PuH` or `PuL` | contention: `PuX` against a pull `0` for a supply or strong data, `WeX` for a pull data, `We0` for a weak data against a weak `0` (which any level below weak would also give; the `rnmos` chains fix the level) |

The order of the two digits of a `%v` range follows Icarus Verilog 13.0,
the only reference that prints them: for an `x` whose sides differ, the
level of the 0 side then of the 1 side (`36X`, `65X`, `56X`); for a decided
value that can have a range of levels, the strongest then the weakest
(`651`, `531`, `650`).
