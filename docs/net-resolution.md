# Resolving a net under its net type

`iapyx_value::resolve_net` gives the instantaneous four-state value of a net,
and the bounds of its strength on every bit, from its net type and its
drivers. It is a library function: the simulation kernel does not call it yet.

Clause and table numbers are those of **IEEE Std 1800-2017**.

```rust
use iapyx_value::{resolve_net, Drive, Driver, NetKind, Vec4};

let low = Vec4::parse("0z").unwrap();
let high = Vec4::parse("11").unwrap();
let drivers = [
    Driver { drive: Drive::STRONG, value: &low },
    Driver { drive: Drive::STRONG, value: &high },
];
let net = resolve_net(NetKind::Wand, 2, &drivers).unwrap();
assert_eq!(net.value.to_string(), "01");
assert_eq!(net.strength_low, [6, 6]); // bit 0 first
```

## Width and held state

- The caller gives the declared width of the net, and the result has it, with
  no drivers too.
- Every driver is exactly as wide as the net. A driver of part of a bus has
  `z` in the other bits. Any other width is `NetError::DriverWidth`.
- `NetKind::Trireg` takes the value the net had before, as wide as the net:
  `Vec4::unknown(width)` before the first resolution and the previous result's
  value afterwards. A wrong width is `NetError::HeldWidth`, and a `z` bit is
  `NetError::HeldHighImpedance`. No other net type has state.
- `uwire`: the **caller** enforces the single driver (§6.6.2). A connected
  driver of `z` and no connection look the same in a list of values, so the
  function cannot, and resolves a `uwire` as a `wire`.
- `interconnect` (§6.6.8) and user-defined net types (§6.6.7) are not covered.

## Rules

| net type | rule | clause |
|---|---|---|
| `wire`, `tri`, `uwire` | the stronger driver wins; opposite values at one strength give `x`; nothing driving gives `z` | §6.6, §6.6.1, §6.6.2, Table 6-2, §28.12.1–28.12.3 |
| `wand`, `triand` | as `wire`, but a `0` wins a tie in strength | §6.6.3, Table 6-3, §28.12.4 |
| `wor`, `trior` | as `wire`, but a `1` wins a tie in strength | §6.6.3, Table 6-4, §28.12.4 |
| `tri0` | a `wire` with a `0` of strength pull always on it | §6.6.5, Table 6-5, §28.15.1 |
| `tri1` | a `wire` with a `1` of strength pull always on it | §6.6.5, Table 6-6, §28.15.1 |
| `supply0` | a `wire` with a `0` of strength supply always on it | §6.6.6, §28.15.3 |
| `supply1` | a `wire` with a `1` of strength supply always on it | §6.6.6, §28.15.3 |
| `trireg`, driven | the value and strength of the drivers, however weak | §6.6.4 |
| `trireg`, nothing driving | the last value, at the declared charge strength | §6.6.4, §28.15.2 |
| `trireg`, charge strength | `small`, `medium` (default) or `large` | §6.3.2.1 |
| `trireg`, before any driver | `x` at the charge strength | §6.7.1 |

The strength of a wired net is that of the combined drivers, as on a `wire`
(§28.12.4); only the value differs.

### Readings

The standard does not spell these cases out; this is how the crate reads it.

- An `x` driver whose two side strengths differ stands for a `0` at one level
  or a `1` at the other (see the value library's
  [README](../iapyx-value/README.md#ambiguous-strengths-7104)). On a wired
  net each choice goes through the wired table, and the bit takes a value only
  if every choice gives it.
- An `x` driver with a `highz` side may drive nothing. A wired bit that may be
  `z` or driven is `x`, as on a `wire`. On a `trireg`, such a bit is what the
  driver would put there or the stored charge: it keeps the stored value when
  the two agree and is `x` otherwise, at a strength from the weaker to the
  stronger of the two.

## Outside this function

Charge decay (§28.16.2), charge sharing in capacitive networks (§6.6.4.1),
switch networks and their strength reduction (§28.13, §28.14), net delays and
the simulation kernel.

## Comparison with the references

`cargo test -p iapyx-value --test differential` runs it, in the `oracles`
workflow among other places
([`net_oracle`](../iapyx-value/tests/net_oracle/mod.rs)), against Icarus
Verilog 13.0 and Verilator 5.054:

- Icarus Verilog, value and `%v` strength: `wire`, `tri`, `tri0`, `tri1`,
  `supply0` and `supply1` with no driver, one, or two of every drive strength;
  `uwire` with at most one; `wand`, `triand`, `wor` and `trior` with up to
  three `strong` drivers. 56076 bits, no mismatch. `%v` prints no lower bound
  for an `x`, so only the upper one is compared there.
- Verilator, value only: the same net types but `uwire`, with up to two
  `strong` drivers of `0` and `1`. The bits are those the net type's rule makes
  `0` or `1`, chosen from the drivers alone. 68 bits, no mismatch.

What is left out, with what the references do:

| case | probe | result | expected by |
|---|---|---|---|
| wired net, unequal strengths | `wand` driven `0` by `(pull1, pull0)` and `1` by `(strong1, strong0)` | Icarus prints `St0`, Verilator `0` | §28.12.1: the stronger wins, `St1` |
| wired net, strength | `wand` driven `1` by `(weak1, weak0)` alone | Icarus prints `St1` | §28.12.4: the combined strength, `We1` |
| `trireg` | `trireg (small) s;` | Icarus: `sorry: trireg nets not supported.` Verilator: `Unsupported: trireg` | §6.6.4, in `tests/net.rs` |
| `uwire`, two drivers | two assignments to one `uwire` | Icarus rejects it: `cannot have multiple drivers` | §6.6.2 |
| some `tri0`, `tri1` bits with two drivers, one an ambiguous strength | see below | Icarus's answer depends on source order | §28.12 gives drivers no order |

The last row is 272 bits. The implicit pull is a third driver, and Icarus can
resolve three drivers with an ambiguous strength in the order they are
written. On a `wire`, these print `651` while the third line is last and `56X`
when it is not:

```verilog
assign (pull1, weak0)    w = 1'b1;
assign (strong1, highz0) w = 1'bx;
assign (highz1, pull0)   w = 1'b0;  // what a tri0 adds
```

Most such nets do not depend on the order, so the test leaves a bit out only
where Icarus shows that it does. It runs each `tri0` and `tri1` case of this
shape with the two assignments in both orders, and as a `wire` with the pull
written out in all six orders. A value or a `%v` field that is the same in
every run is compared.
