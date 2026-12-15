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

Where the standards leave a detail open, the crate follows both reference
simulators and says so in the code: the self-determined width of `a ** b` is
the base's width, the exponent is read with its own signedness, and a context
narrower than an operand does not narrow the operand before an arithmetic
operator runs.

## Net resolution

[`strength::resolve`] resolves the drivers of a net bit by bit: the strongest
0 side against the strongest 1 side, the higher strength wins, equal
strengths give `x`, and nothing driving gives `z` (IEEE 1364-2005 §7.10). A
[`Drive`] carries one strength per side so a driver can pull harder in one
direction than the other, and an `x` from such a driver is what the standard
calls an ambiguous strength (§7.10.4).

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

Run on 2026-12-15 with Icarus Verilog 13.0 (stable) and Verilator 5.050 on
the expression set that `tests/differential.rs` generates:

- 1500 four-state expressions against Icarus Verilog: 0 mismatches.
- 1464 two-state expressions against both references: 0 mismatches, and the
  two references agreed with each other on every case.
- 400 strength-resolution cases against Icarus Verilog: 0 mismatches.

Recorded disagreements with Icarus Verilog, kept out of the comparison:

- Ambiguous strengths. A driver whose value is `x` under two different side
  strengths (IEEE 1364-2005 §7.10.4) resolves differently: this crate takes
  the strongest side, Icarus Verilog often gives `x` instead. 6427 generated
  combinations were skipped for this reason; the standard's rule for the
  ambiguous case needs a reading of its own before the crate follows either.
- Unsigned all-ones base with a negative exponent. `8'hFF ** -3` evaluated
  at the base width: this crate and Verilator 5.050 give `00000000`, Icarus
  Verilog 13.0 gives `11111111` (and `0` when the same operands are assigned
  to a wider target, so its answer depends on the target width). IEEE
  1364-2005 §5.1.6, Table 5-6 keys the `-1` row on the value `-1`, which an
  unsigned operand cannot hold: an all-ones unsigned base is `2^w - 1`, "any
  other", and the result is `0`. The crate follows the standard.

## Tests

- `tests/property.rs`: every operator against the bit-at-a-time model, and
  the `Vec2` path against `Vec4` on known operands.
- `tests/differential.rs`: the generated expression set against the
  reference simulators. A simulator missing from `PATH` is reported and
  skipped, so the test runs wherever either is installed. The `pinned-oracles`
  CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a missing simulator fail the
  test instead; see the CI section of
  [`tools/oracle/README.md`](../tools/oracle/README.md).
