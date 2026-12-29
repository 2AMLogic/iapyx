# The tables of user-defined primitives

`iapyx::udp` evaluates the table of a user-defined primitive that
elaboration holds in a design ([`Udp`](../iapyx/src/design/udp.rs);
[elaborated-design.md](elaborated-design.md)), as IEEE 1364-2005 clause 8
and IEEE 1800 clause 29 define its behaviour. It is a pure function of the
table and of the values around one event: nothing schedules, delays,
resolves a strength, runs a timing check, generates a notifier or
evaluates a built-in gate. The notifier of a timing check is an input of
the table like any other.

Three functions make the interface, in [`src/udp.rs`](../iapyx/src/udp.rs):

- [`initial`](../iapyx/src/udp.rs) gives the first value of the output of a
  sequential primitive: what its `initial` statement declares, or `x`.
- [`evaluate`](../iapyx/src/udp.rs) gives the output after one event, from
  the previous and the new value of every input, in the order of the
  ports, and from the current output. It reads a combinational table, a
  level-sensitive sequential table and an edge-sensitive one alike.
- [`Instance`](../iapyx/src/udp.rs) holds the inputs and the output of one
  instance and applies one input event at a time, feeding the output of
  each back as the state of the next.

`iapyx/tests/udp.rs` holds each rule of the clause on a table of its own,
and `iapyx/tests/udp_differential.rs` runs five fixtures, written in
`iapyx/tests/udp_common/mod.rs`, through the evaluator and through both
pinned references ([where the references part](#where-the-references-part)).
The table is read row by row on each event; no compiled lookup is built,
so nothing has to agree with one.

```sh
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
  cargo test -p iapyx --test udp --test udp_differential -- --nocapture
```

## The rules

"Done" is every form the clause gives, and it agrees with the evaluator's
reading of the clause. The sub-clause numbers are those of the 2005
edition's clause 8: §8.1.3 the initial statement, §8.1.4 the state table,
§8.1.5 `z` values, §8.1.6 the summary of symbols, §8.2 combinational UDPs,
§8.3 level-sensitive and §8.4 edge-sensitive sequential UDPs, §8.5 their
initialization, §8.7 mixing the two and §8.8 level-sensitive dominance.
The text read for this page is IEEE 1800-2017 clause 29, which has the
same headings as §29.3.3 to §29.3.6, §29.4 to §29.7, §29.9 and §29.10; the
2005 edition was not opened. The readings were checked against Icarus
Verilog 13.0, which agrees on every case it can reach.

| Rule | Status | Notes |
|---|---|---|
| Level symbols | done | `0` and `1` match the one value, `x` the unknown, `b` 0 or 1 and `?` any of the three (§8.1.6, Table 8-1). |
| `z` on an input | done | Reads as `x`, on either side of a change (§8.1.5). |
| Edge symbols | done | `r` is `(01)`, `f` `(10)`, `p` `(01)`, `(0x)` or `(x1)`, `n` `(10)`, `(1x)` or `(x0)`, and `*` `(??)`, every change (§8.1.6, Table 8-1). Either letter case reads alike. |
| A pair in parentheses | done | Two level symbols, the level left and the level reached; `(0?)`, `(?1)`, `(b1)`, `(xb)` and `(??)` are read. `b` on either side is 0 or 1, so `(b1)` is `(01)` or `(11)`, and `(11)` is no change. |
| An input that does not change fires no edge | done | An edge indicator matches only when its input changes, `x` for `z` included (§8.4). A data change under a standing clock therefore matches no row of a flip-flop written with edge-sensitive rows alone, and the output goes to `x`, as in the example of §8.4. |
| One row per event, level before edge | done | The first row without an edge indicator that matches decides the output, else the first row with one (§8.7, §8.8). A reset row `? ? 1 : ? : 0` holds 0 over a clock edge whose own row would capture a 1. Reversed, the test `a_level_sensitive_row_dominates_an_edge_sensitive_one` fails. |
| No row matches | done | The output is `x` (§8.2, §8.4), in a combinational table and in a sequential one. |
| `-` | done | Keeps the output, in a sequential table alone. |
| The `initial` statement | done | `1'b0`, `1'b1` or `1'bx`, in either letter case; a primitive without one starts from `x`, as a combinational primitive does (§8.1.3, §8.5). It is the output before the first event and is never applied again: an unmatched event gives `x`, and a later row gives what the row says. |
| An event that changes no input | done | Is no event for a sequential primitive: the output stays. A combinational table is read from its inputs alone, so the kernel's first evaluation of one gives its table's output. |
| A wrong number of values, a row the clause does not give | done | An error, never a panic: the row's width, an edge indicator in the row of a combinational primitive or two in one row, a current state where none belongs or none where one belongs, and a next state of `b`, `?` or, in a combinational row, `-`. Elaboration refuses each with the code `udp`, so one reaches a caller that built a `Udp` by hand. |

A table that gives the same combination of inputs and edges two outputs is
illegal (IEEE 1800 §29.3.4), as is one that gives a known output for inputs
that are all `x`. Elaboration reports both with the code `udp`
([elaboration-coverage.md](elaboration-coverage.md#user-defined-primitives)
gives the rule). The design still holds the rows: among rows of one kind
that both match, the evaluator takes the first, and
[the references need not](elaboration-coverage/disagreements/1197-rows-of-a-primitive-that-disagree.md).
The fixtures hold no such pair. A first value that is not one bit reads as
`x`.

### The event contract

The kernel applies one input event at a time. A call to `evaluate` that
changes more than one input of a sequential primitive, `z` read as `x`, is
an error. Several inputs changing at
one time are one event each, in the order the kernel chooses, and each is
given the output of the one before ([`Instance::event`]). The order can
decide the output: a latch that closes while `d` changes takes the new
`d` when `d` moves first and keeps its output when `en` moves first, which
`events_one_at_a_time_depend_on_their_order` shows with both sequences.
The standard gives no order for simultaneous changes (IEEE 1364-2005
clause 4, scheduling semantics); the kernel will fix one, and this
interface makes it the caller's.

## The fixtures

Five original primitives, each of a kind the clause gives:

| Fixture | Ports | Kind | What it exercises |
|---|---|---|---|
| `mux` | `out a b sel` | combinational | `sel` at 0 gives `a`, at 1 gives `b`, at `x` gives `a` where `a` and `b` agree, and `x` elsewhere. |
| `latch` | `q d en` | level-sensitive sequential | Transparent while `en` is 1, holding when `en` is 0, and holding the value `en` leaves when it goes to `x`. No `initial`: the output starts from `x`. |
| `dff` | `q clk d rst` | edge- and level-sensitive sequential | The reset row dominates the clock rows, which capture `d`; `(0x)`, `(?0)`, `(x1)` and `(1?)` hold, as does a clock edge under `d` at `x`; a data change under a known clock holds; `initial q = 1'b1`. |
| `dff_n` | `q d clk notifier` | edge-sensitive sequential | The clock is the second input; any change of the notifier drives the output to `x` with no clock edge; `initial q = 1'b0`. |
| `dominant` | `q c d` | edge- and level-sensitive sequential | The clock rising to 1 matches a row that gives 1 and, with `d` at 1, a row that gives 0; the output is 0. |

The Rust matrix gives every input vector of `mux` over `0 1 x z` and, for
each sequential fixture, every single-port transition over `0 1 x z` at
every other input vector over `0 1 x z` and every prior state over
`0 1 x`: 64, 384, 2304, 2304 and 384 cases. Each is compared with a
statement of its table's rules written from the clause
(`clause` in the differential test), `z` included, and the states no
sequence of events reaches are listed and pinned:

- `latch`: 10 of 27. `d en` at `01`, `11` and `x1` reach the one output the
  open row gives, `0`, `1` and `x`; with `en` at `x`, `d` at 0 or 1 reaches
  `x` and the output `d` names, and `x x` reaches `x` alone.
- `dff`: 33 of 81. `rst` at 1 forces 0, so the 18 states with another
  output are unreached. `rst` at `x` is reached through a change to `x`,
  which gives `x`, or in the initial state, and a clock edge from there
  captures a known `d`: so `10x` reaches 0 and `11x` 1, and the other 14
  states with `rst` at `x` and an output other than `x` are unreached, as
  is the initial output 1 with the inputs still all `x` once `rst` has
  moved.
- `dff_n`: none.
- `dominant`: 9 of 27. The clock rising to 1 gives 1 and `d` at 1 under a
  clock at 1 gives 0, so `c d` at `10` and `1x` reaches no 0 and at `11`
  neither 1 nor `x`; a data change under a clock at `x` gives `x`, so
  `x0` and `x1` reach `x` alone; `xx` holds the initial 0, or `x` once `d`
  has moved, and never 1.

## Where the references part

Measured on 2026-12-28 with the pinned references of
[`tools/oracle/pins.toml`](../tools/oracle/pins.toml), Icarus Verilog 13.0
and Verilator 5.054, by `the_references_agree_on_every_case_they_reach`.
Each case over `0 1 x` (`z` too for `mux`) is written into one testbench
on an instance of its own, set up by a shortest sequence of events that
reaches the intended inputs and state, then the one event; the testbench
prints the inputs and the output before and after, and a reference that
did not reach the intended state is counted as having missed the case
rather than compared on another. Every case a reference reached, it gave
the evaluator's output: no output difference was found.

| Fixture | Cases a sequence reaches | Icarus Verilog 13.0 | Verilator 5.054 |
|---|---|---|---|
| `mux` | 64 of 64 | 64 agreed | 8 agreed, the cases over `0 1` |
| `latch` | 102 of 162 | 102 agreed | 24 agreed, the cases over `0 1` with a known output |
| `dff` | 432 of 729 | 432 agreed | not built: `BLKANDNBLK` |
| `dff_n` | 729 of 729 | 729 agreed | 80 agreed, the cases over `0 1` with a known output |
| `dominant` | 108 of 162 | 108 agreed | not built: `BLKANDNBLK` |

- **Verilator 5.054 is two-state.** An `x` reads `0` on an input and on an
  output, so the cases with an `x` in their inputs, their state or their
  output are not exercised there and are compared with the clause alone.
  The cases over `0 1` whose output is known are all reached and all
  agree.
- **Verilator 5.054 refuses a sequential table that mixes a
  level-sensitive row with an edge-sensitive one.** `dff` and `dominant`
  stop its build with `%Error-BLKANDNBLK`, `Blocking and non-blocking
  assignments to potentially overlapping bits of same packed variable`
  on the output, under `verilator --binary --timing`. A combinational
  table, a level-sensitive one and an edge-sensitive one alone build. The
  two fixtures are compared with Icarus Verilog alone, and the test pins
  the refusal.
- **Icarus Verilog 13.0 refuses `b` as the level a pair reaches.** It
  reads `(b1)` and `(bx)` and stops on `(bb)` and `(xb)` with `syntax
  error` and `errors in UDP table`; Verilator 5.054 reads all four. The
  clause gives a pair two level symbols, and the evaluator reads `b` on
  either side, which `edge_symbols_fire_on_the_changes_table_8_1_gives`
  covers in Rust alone.

[`Instance::event`]: ../iapyx/src/udp.rs
