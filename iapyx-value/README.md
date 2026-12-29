Four-state logic vectors as two bit-planes, with the IEEE 1364/1800
expression operators, net strength resolution and a two-state fast path.

# iapyx-value

The value layer of [iapyx](https://github.com/2AMLogic/iapyx), written from
the IEEE standards. Every operator here is checked two ways: against a
bit-at-a-time reference model that lives in this crate
([`reference`](module@reference)), and against the reference simulators on a
generated expression set (`tests/differential.rs`).

## Representation

A [`Vec4`] of `width` bits is two planes of 64-bit lanes. Bit `i` of each
plane says how that bit pulls:

| 0-or-x plane | 1-or-x plane | value |
|:---:|:---:|:---:|
| 1 | 0 | `0` |
| 0 | 1 | `1` |
| 1 | 1 | `x` |
| 0 | 0 | `z` |

A `0` pulls low, a `1` pulls high, `x` pulls both ways and `z` pulls not at
all, so wired resolution is an OR of planes and every bitwise operator is a
handful of lane-wide `and`, `or` and `xor` instructions. Bits beyond the
width are always zero in both planes, so vectors compare by value.

A [`Vec2`] is one plane: every bit known. The four-state operators run the
same two-state kernels on the 1-or-x plane once they know no bit is unknown,
and a design that never produces unknowns can stay in `Vec2` and convert at
the boundary.

## Semantics

Each operator takes the context `width` the language gives its expression and
extends its operands to it first (IEEE 1364-2005 §5.4); [`width`] computes
those widths and the expression's signedness. The rules the operators follow:

- Expressions treat `z` as `x`; only `===` and `!==` tell them apart
  (§5.1.4, §5.1.6, §5.1.7).
- Any unknown bit in an operand of an arithmetic, relational or shift
  operator makes the whole result `x` (§5.1.1, §5.1.3, §5.1.8), as does a
  zero divisor. The quotient of a division truncates toward zero and the
  remainder takes the sign of the dividend.
- Logical equality is `x` when unknown bits make the answer ambiguous and
  `0` as soon as two known bits differ (§5.1.4).
- A conditional with an unknown condition merges its branches bit by bit,
  differing bits becoming `x` (§5.1.9).
- An out-of-range part select reads `x`.
- A real converted to an integral value ([`Vec4::from_real`]) rounds half
  away from zero and is written in two's complement at any width, so a
  negative value is sign extended and a value beyond 128 bits keeps every
  bit (§4.8.2, §5.4.1). A NaN or an infinity names no integer: `x`, or `0`
  as a two-state type takes it (IEEE 1800 §6.11.2).

Where the standards leave a detail open, the crate follows both reference
simulators and says so in the code: the self-determined width of `a ** b` is
the base's width, the exponent is read with its own signedness, and a context
narrower than an operand does not narrow the operand before an arithmetic
operator runs.

## Net resolution

[`strength::resolve`] resolves the drivers of a net bit by bit (IEEE
1364-2005 §7.10). A [`Drive`] carries one strength per side, so a driver can
pull harder in one direction than the other: its 0 side strength applies while
it drives `0` or `x`, its 1 side while it drives `1` or `x`, and `z` drives
nothing. Decided drivers follow §7.10.2 and §7.10.3: the strongest 0 side
against the strongest 1 side, the higher strength wins, equal strengths give
`x`, and nothing driving gives `z`.

### Ambiguous strengths (§7.10.4)

An `x` from a driver whose two side strengths differ has an *ambiguous
strength*: `(strong1, weak0) w = 1'bx` is a strong `1` or a weak `0`, and the
standard makes its strength a range of levels rather than one. The reading
this crate follows is paraphrased from §7.10.3, strength reduction in the
presence of multiple drivers, and §7.10.4, ambiguous strengths:

1. Such a driver stands for two possibilities: a `0` at its 0 side strength
   and a `1` at its 1 side strength (§7.10.2 gives an `x` one strength per
   side). A side at `highz` drives nothing, so `(highz1, weak0)` driving `x`
   is a weak `0` or `z`.
2. The net is resolved for every choice of one possibility per driver with
   the decided rule (§7.10.3), and takes a value only when every choice gives
   the same one; otherwise it is `x`.
3. The strength of the result is the range of levels those resolutions land
   on (§7.10.4): one level unless an ambiguous driver took part. The `%v`
   strength format of the display tasks (§17.1.1) prints such a range as two
   digits in place of the keyword.

So `(strong1, weak0)` driving `x`, which alone is `36X`, resolves to:

| other driver | net | why |
|---|---|---|
| `pull0` | `x`, `56X` | the weak `0` loses to pull `0` and the strong `1` wins: `0` or `1` |
| `pull1` | `1`, `651` | pull `1` or strong `1`, a `1` either way |
| `weak0` | `x`, `36X` | the weak `0` ties: `x` at weak, or a strong `1` |
| `strong0` | `x`, `StX` | the strong `1` conflicts at strong |
| `strong1` | `1`, `St1` | strong `1` whatever the `x` is |

Icarus Verilog 13.0 prints exactly these five for `%v`. Taking the strongest
side alone, the rule this crate had before issue #49, resolves the first and
third rows to `1`.

**Is a range required?** For the strength, yes: `651` is a `1` at pull *or*
strong, and no single level says so. [`Resolved`] therefore carries the
weakest and the strongest level of every bit. For the value, no: a driver's
`x` is exactly its two sides, so a [`Drive`] with one strength per side
describes every driver a continuous assignment or a gate of fixed strength can
produce, and the value follows from the strongest decided pull of each value
and the strongest side of each `x` on the net. The gate and switch
primitives of `iapyx` produce such per-side drives, the `L`, the `H` and the
ambiguous `x` of an unknown control ([gates.md](../docs/gates.md)). What the
model does not yet represent is a driver whose own strength is already a
range, the output of a gate fed by a signal of ambiguous strength, which
§7.10.4 makes ambiguous in turn; no such output is handed to a net
resolution yet, and that is left as a gap.

### Net types

[`resolve_net`] resolves a net under its net type: wired and and wired or,
the pulls of `tri0` and `tri1`, the supplies, and the charge of a `trireg`.
The rules, their clauses and what the references do differently are in
[`docs/net-resolution.md`](../docs/net-resolution.md).

## Measured throughput

`cargo bench -p iapyx-value --bench throughput` (design: the operators on
random vectors, one operation per iteration; hardware: one core of an Intel
Xeon Platinum 8488C; threads: 1; compiler: rustc 1.100.0; 2026-12-15).
Gbit/s is input bits divided by wall time, so each row is one pass over the
operands.

| bits | x/z in operands | and | or | xor | add | mul | `>>>` 3 |
|---:|:---:|---:|---:|---:|---:|---:|---:|
| 64 | no | 1.0 | 0.9 | 0.7 | 0.6 | 0.6 | 1.0 |
| 64 | yes | 1.0 | 0.5 | 0.9 | 2.2 | 2.4 | 1.1 |
| 512 | no | 6.0 | 4.5 | 5.3 | 3.5 | 2.2 | 4.1 |
| 512 | yes | 5.3 | 4.3 | 5.0 | 10.5 | 7.7 | 5.1 |
| 4096 | no | 19.5 | 29.5 | 19.7 | 8.1 | 1.4 | 8.4 |
| 4096 | yes | 22.9 | 27.3 | 19.2 | 80.0 | 61.8 | 10.6 |
| 65536 | no | 37.2 | 19.9 | 20.4 | 16.5 | 0.1 | 9.6 |
| 65536 | yes | 37.7 | 39.3 | 19.5 | 170.3 | 329.9 | 8.7 |

Two-state `Vec2` path, same machine:

| bits | and | add | mul |
|---:|---:|---:|---:|
| 64 | 0.7 | 1.1 | 1.1 |
| 4096 | 40.4 | 17.6 | 1.6 |
| 65536 | 110.4 | 39.1 | 0.1 |

The lanes are plain `u64` slices with no target-specific intrinsics, so the
compiler lowers the loops to whatever vector instructions the target has;
the 65536-bit `and` runs at 37 Gbit/s on two planes against 110 Gbit/s on
one. Two things dominate the rest of the table. A 64-bit value costs an
allocation per operation, so narrow values sit near a nanosecond per
operation whatever the operator; the multiplication is schoolbook, so its
cost grows with the square of the width (1024 lanes at 65536 bits). Rows
with unknown operands measure the early `x` result of the arithmetic
operators, not the arithmetic.

## Differential record

Run on 2026-12-15 with Icarus Verilog 13.0 (stable) and Verilator 5.054, the
versions `tools/oracle/pins.toml` pins, on the expression set that
`tests/differential.rs` generates:

- 1500 four-state expressions against Icarus Verilog: 0 mismatches.
- 1464 two-state expressions against both references: 0 mismatches, and the
  two references agreed with each other on every case.
- 9216 strength-resolution bits against Icarus Verilog, 0 mismatches: every
  pair of continuous-assignment drivers, 24 `(strength1, strength0)` pairs by
  four values each, with nothing skipped. 3440 of the bits have a driver with
  an ambiguous strength and 5120 a driver that drives nothing (its value is
  `z` or falls on a `highz` side). A drive with both sides `highz` cannot be
  written as an assignment strength; the bit-at-a-time model of
  `tests/property.rs` covers it, with the charge strengths.
- 56 strength-resolution cases against Verilator, 0 mismatches: the pairs
  whose sides are equal and whose values are decided, which is all a
  two-state simulator can check of strength (below).

Recorded disagreements with the references, kept out of the comparison:

- Icarus Verilog resolves three or more drivers with ambiguous strengths in
  the order the assignments are written, so it is an oracle for two drivers
  only. With these three drivers on one wire, Icarus Verilog 13.0 prints
  `751`, a `1`, as written and `57X`, an `x`, once the third line is moved
  between the first two:

  ```verilog
  assign (supply1, weak0) w = 1'bx;  // weak 0, or supply 1
  assign (pull1, pull0)   w = 1'b1;  // pull 1
  assign (highz1, pull0)  w = 1'b0;  // pull 0
  ```

  Drivers of a net resolve together, in no order (§7.10.3), and the net can
  be `x` at pull: a weak `0` from the first with the pull `0` of the third
  ties the pull `1` of the second. This crate gives `x`, from pull to supply.
  Icarus Verilog's `%v` strengths agree with this crate for every two-driver
  combination whose value is decided (a sweep of all 9216 combinations the
  test generates found none that differ). They differ only on an `x` result:
  `StX` for `(strong1, weak0)` with `(weak1, strong0)` both driving `x`,
  where a weak `x` is also possible (`36X` here).
- Verilator 5.054 does not model ambiguous strengths. It accepts a drive
  strength whose two sides are equal and resolves decided values by strength,
  strongest first; it also accepts an unequal pair such as `(strong1, weak0)`
  on a net with two drivers when the values are decided, but rejects it when
  a driver's value is `x` (`Unable to resolve unequal strength specifier`),
  rejects every `highz` strength, and being two-state gives `1` where the
  standard gives `x` on a tie. The Verilator case set is kept to equal-sided
  drives. So the ambiguous strengths are checked against
  Icarus Verilog alone.
- Unsigned all-ones base with a negative exponent. `b ** e` for an unsigned
  8-bit `b` holding `8'hFF` and a signed 8-bit `e` holding `-3`, evaluated at
  the base width: this crate and Verilator 5.054 give `00000000`, Icarus
  Verilog 13.0 gives `11111111` (and `0` when the same operands are assigned
  to a wider target, so its answer depends on the target width; written with
  two literals, `8'hFF ** -3`, it gives `0` too). IEEE 1364-2005 §5.1.6,
  Table 5-6 keys the `-1` row on the value `-1`, which an unsigned operand
  cannot hold: an all-ones unsigned base is `2^w - 1`, "any other", and the
  result is `0`. The crate follows the standard.

## Tests

- `tests/property.rs`: every operator against the bit-at-a-time model, and
  the `Vec2` path against `Vec4` on known operands.
- `tests/differential.rs`: the generated expression set against the
  reference simulators. A simulator missing from `PATH` is reported and
  skipped, so the test runs wherever either is installed. The `pinned-oracles`
  CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a missing simulator fail the
  test instead; see the CI section of
  [`tools/oracle/README.md`](../tools/oracle/README.md).
