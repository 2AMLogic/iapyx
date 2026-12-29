# The kernel: an architecture note

Status: proposal, with the execution-strategy question answered by a
measured prototype (§5). Everything here is written from the IEEE
standards and from our own measurements, per `CONTRIBUTING.md`. Sub-clause
numbers are given where a rule depends on one; elsewhere the clause is cited.

The kernel is the engine that runs an elaborated design: four-state values
with strengths, the standard's stratified event queue, and a compiled
intermediate representation. This note covers, in order: values (§1), net
strengths (§2), the scheduling regions and how each is implemented (§3), the
intermediate representation the front end lowers to (§4), the execution
strategy with its measurements (§5), threading (§6), batching (§7) and the
open questions with a recommendation for each (§8).

Related documents: `docs/architecture.md` (crate layout, being written in
#6), `docs/specs/scheduling.md` (the reference simulators' same-time
ordering, being written in #20), `docs/batching.md` (lane mapping and the
speedup model, being written in #28). Where those decide, this note defers.

## 0. Decisions at a glance

| Question | Recommendation | Evidence |
|---|---|---|
| Value layout | Two bit-planes per four-state vector: `v` (value) and `x` (unknown). X is `x=1, v=1`; Z is `x=1, v=0`. | §1; prototype tests |
| Strengths | A separate plane, allocated only for nets with strength-relevant drivers. | §2 |
| Scheduling | Nine region queues per time slot in the order of IEEE 1800-2017 § 4.4.1; processes as resumable segments, never as threads or coroutines. | §3 |
| IR | Register-based, straight-line segments ending in a wait; one instruction set for every back end. | §4 |
| Execution | Ship the interpreter first. Batching is the main speed lever (9 to 17 times per stimulus in the prototype). Add a Cranelift JIT tier for single-lane runs only after its code generator emits loops over the word dimension. Do not build the ahead-of-time path. | §5 |
| Threading | Lanes and compile units across threads. No partitioning of a single run until a profile shows the scheduler is not the bottleneck. | §6 |
| Batching | The batch dimension is the word dimension of the planes: a lane group of 64 is a `[lane-groups × bits]` plane pair and every bitwise operator is unchanged. | §7 |

## 1. Values

### 1.1 Two bit-planes

A four-state vector of `w` bits is stored as two bit-planes, `v` and `x`,
each a slice of 64-bit words. Bit `i` of the vector is bit `i % 64` of word
`i / 64` in each plane.

| digit | `x` | `v` | note |
|---|---:|---:|---|
| 0 | 0 | 0 | |
| 1 | 0 | 1 | |
| X | 1 | 1 | the `v` bit is forced to 1 |
| Z | 1 | 0 | |

One encoding rule carries most of the design: **an X digit always has
`v = 1`**. An operator whose result is unknown because an input is unknown
writes `v_out = … | x_out`, so two vectors holding the same digits always
hold the same bits. That makes `===` (IEEE 1800-2017 § 11, case equality) a
word compare, hashing and value-change detection cheap, and it means a Z
digit is exactly an unknown digit whose `v` bit is clear. An operator that
passes a digit through unchanged — the selected arm of a `mux`, the
Z-transparent net resolution of §2.3 — passes a Z as a Z.

Z is kept distinct from X because the standard makes them different in
three places: case equality and `case` patterns match Z; `$display` prints
`z`; and net resolution treats a high-impedance driver as absent. In every
*expression* context the standard treats Z as X (IEEE 1364-2005 § 5; IEEE
1800-2017 § 11), and the computing operators below do that with the same
formulas, because a Z digit differs from an X digit only in a `v` bit that
`| x_out` sets. The exceptions are the operators that select or merge
rather than compute (§1.2 `mux`, §2.3), which keep a Z a Z.

**Relation to `iapyx-value`'s `Vec4`.** The production vector type stores
a *0-or-x* plane `z0x` and a *1-or-x* plane `o1x`: 0 is `(1, 0)`, 1 is
`(0, 1)`, X is `(1, 1)` and Z is `(0, 0)` (`iapyx-value/src/vec4.rs`).
That is a different pair from this note's `(x, v)`, and in particular the
digit `(0, 0)` is a 0 here and a Z there. The two are related word for
word by `v = o1x` and `x = ~(z0x ^ o1x)`, and back by
`z0x = ~(x ^ v)` (each masked to the vector's width): one xor and one not
per word. The prototype and this note use `(x, v)`, and the equations
below are the reference semantics in either encoding. Which pair the
kernel stores is not decided by the prototype's measurements; adopting
`Vec4`'s directly removes the conversion at the `Vec4` boundary
(constants, `$display`, the VPI) and requires re-deriving §1.2 through the
identities above. The kernel implementation issue settles it.

### 1.2 Operators on planes

With `a` = `(xa, va)` and `b` = `(xb, vb)`, per word:

| operator | `x_out` | `v_out` |
|---|---|---|
| `and` | `(xa \| xb) & ~(k0a \| k0b)` where `k0 = ~x & ~v` | `(va & vb) \| x_out` |
| `or` | `(xa \| xb) & ~(k1a \| k1b)` where `k1 = ~x & v` | `(va \| vb) \| x_out` |
| `xor` | `xa \| xb` | `(va ^ vb) \| x_out` |
| `not` | `xa` | `(~va \| xa) & mask` |
| `mux` (4-state ternary) | see below | see below |

The `k0` and `k1` terms are the standard's dominance rules: 0 dominates
AND, 1 dominates OR, so `0 & X` is 0 and `1 | X` is 1. Bitwise `and`,
`or`, `xor`, `not`, `nand`, `nor`, `xnor` are five to seven boolean
instructions per word. Reductions (`&a`, `\|a`, `^a`) are the same formulas
folded across the words of one vector, with the odd-parity rule of the
standard for `^`.

Addition, subtraction, multiplication and division have no
bit-parallel form in two planes: if any operand bit is X or Z, the whole
result is X (IEEE 1364-2005 § 5; IEEE 1800-2017 § 11: an unknown operand
makes an arithmetic result unknown). For a vector that fits in one word
(the single-lane case, §7), the operator is a test of `xa | xb`, a native
integer `add`, and a mask. For a vector that spans several words, or for
the batched layout, the carry ripples one word position per step:
`sum = a ^ b ^ c`, `c' = (a & b) | (a & c) | (b & c)`. That is `w` steps
of five boolean instructions, and the prototype measures what it costs
(§5.3). A shift is not in that group: it moves the digits of its left operand,
unknown ones included, so `4'bx001 << 1` is `4'b0010` and only an unknown
shift *amount* makes the whole result X (IEEE 1800-2017 § 11.4.10). A
shift by a constant is a permutation of the words, which the bit-sliced
layout makes free; a shift by a variable amount is a barrel shifter of
`log2 w` stages plus the unknown-amount test.

Logical equality `==` has three outcomes, so it is a reduction: a bit
position where both operands are known and differ decides the result as 0
even when other positions are unknown, and only otherwise does an unknown
position make it X (IEEE 1800-2017 § 11.4.5: the result is unknown only
when the relation is ambiguous). With `kd` the OR over all words of the
known-differing positions and `ux` the OR over all words of the unknown
positions:

```
kd    = OR( ~xa & ~xb & (va ^ vb) )
ux    = OR( xa | xb )
x_out = ux & ~kd
v_out = ~kd
```

written into bit 0 with the other bits zero (`kd` and `ux` are one word per
lane group in the batched layout, one boolean at one lane). So
`2'b0x == 2'b10` and `2'b0x == 2'b11` are 0, `2'b0x == 2'b01` is X,
and `2'bz1 == 2'bz1` is X.
Relational operators reduce to a subtraction's borrow chain plus the
unknown test.

The 4-state ternary `c ? a : b` first reduces the entire condition to
truth per lane. If any digit is a known 1 the condition is true. If
every digit is 0 it is false. Otherwise it is unknown. Thus `2'b10`
and `2'b1x` select `a`, and `2'bz0` merges the arms. The reduction uses
`any_one = OR(~xc & vc)` and `any_x = OR(xc)`, over the condition's bits
within each lane. Its selector planes are `sx = any_x & ~any_one` and
`sv = any_one | sx`. At one lane these are booleans broadcast across
the value word; at 64 lanes each is a mask across the lane group.
A true selector chooses `a`, a false selector chooses `b`, and an
unknown selector merges each bit (IEEE 1364-2005 § 5 and IEEE
1800-2017 § 11). A known selector passes the chosen
arm's planes through unchanged, so a selected Z stays Z (`1'b1 ? 1'bz : 1'b0`
is z). An unknown selector keeps a digit that both arms hold identically,
Z included (`1'bx ? 1'bz : 1'bz` is z), and makes every other digit X. With
`sx`, `sv` the selector planes broadcast across the vector:

```
ka  = ~sx & sv            kb  = ~sx & ~sv
d   = (xa ^ xb) | (va ^ vb)                (digits that differ)
x_out = (ka & xa) | (kb & xb) | (sx & (xa | d))
v_out = (ka & va) | (kb & vb) | (sx & (va | d))
```

These formulas are the prototype's `*_planes` functions and its `Eq`
reduction (`tools/kernel-exec/src/lib.rs`). The reference tests
(`tools/kernel-exec/tests/reference.rs`) check them against a
bit-at-a-time model on random four-state state, single-lane and 64-lane,
and check `==` and `?:` directly (a known mismatch beside an unknown
digit, vector truth reduction, a selected Z, and an unknown selector
over equal Zs) on the interpreter, the JIT and the ahead-of-time path
at both lane counts. The expected values are Icarus Verilog 13.0's.

### 1.3 Width, sign and the two-state fast path

- Vectors wider than 64 bits are several words per plane; nothing above
  changes. State and constant ingestion zero the padding bits in each
  plane, and masks in `not` and arithmetic preserve that invariant so
  equality and change detection only see valid bits.
- Signed arithmetic is two's complement on the same bits; sign extension
  copies bit `w - 1`, which is one shift-and-mask per plane.
- Real numbers, `shortreal`, `time`-as-real, strings, unpacked arrays,
  structures, unions, queues, associative arrays, class handles and the
  dynamic types are native Rust values beside the planes. Only the
  four-state integral types, and packed arrays of them, live in planes.
- **Two-state fast path.** Two-state types (such as `bit` and packed
  `bit` vectors) never hold X or Z. For a four-state variable, the
  lowering must prove a known value on every path reaching a read,
  including the initial value at time zero. For example, a variable
  declared `logic q;` and assigned by `initial #1 q = 1'b1;` has an
  unknown value until the assignment, despite its only assignment
  being a known constant. When the proof
  succeeds, lowering emits a two-state instruction that never reads
  or writes the `x` plane. Initialized counters, addresses and other
  provably known values are candidates.

### 1.4 Why not the alternatives

- **Two bits per digit, packed** (`0b00`, `0b01`, `0b10`, `0b11` in a
  `u8` per bit, or two 2-bit fields): random access to a bit is cheap, but
  every operator becomes a per-bit table lookup. Bit-planes turn the
  dominant operations (and, or, xor, compare, copy) into single
  instructions on 64 digits at a time.
- **One bit per digit plus a byte of metadata per vector** (the whole
  vector is X or not): cannot represent `8'b0000xxxx`, which every bus
  with an undriven lane produces.
- **Three planes** (`v`, `x`, `z`): the same instruction count as two
  planes on the operators above, one more word of traffic per vector, and
  no operation gets simpler. The two-plane form keeps Z as "unknown with
  `v = 0`" at no cost.

## 2. Strengths for nets

A net with several drivers resolves to one value, and when the drivers
disagree the winner is decided by strength (IEEE 1364-2005 § 3 and § 7;
IEEE 1800-2017 § 7). The standard defines eight strength levels per
polarity, of which five are reachable from source text: `supply`, `strong`,
`pull`, `weak`, `highz`. Variables have no strength; only nets do.

### 2.1 Representation

Strength is a property of a *driver*, not of the value that an expression
reads. So it lives in a third plane next to the net's two value planes:

- A **driver** is `(value planes, strength0, strength1)`: per bit, the
  strength with which it pulls toward 0 and toward 1 (the `(strong1, weak0)`
  of a gate's drive list). Each is a 4-bit field, 0 for `highz`, 3 for
  `weak`, 5 for `pull`, 6 for `strong`, 7 for `supply` (the standard's
  numbering), packed 16 fields per 64-bit word. The two matter when the
  value is X: a 0 pulls only at `strength0`, a 1 only at `strength1`, and an
  X is *either* — a 0 at `strength0` or a 1 at `strength1` (IEEE 1364-2005
  § 7.10.4) — so one strength per driver cannot describe it.
- A **net** carries an optional strength plane (`Option<Box<[u64]>`), set
  at elaboration. It is allocated only for nets that need one, counting
  explicit and implicit drive strengths:
  - a continuous assignment, net declaration assignment or primitive
    whose drive strength is written and is not `(strong0, strong1)`;
  - a net type that drives by itself or stores charge: `tri0`, `tri1`,
    `supply0`, `supply1`, `trireg`;
  - a `pullup` or `pulldown`;
  - on a net with several drivers, a primitive that can drive an
    ambiguous strength (`bufif0/1`, `notif0/1` and the switches with a
    control input);
  - a `tran`/`tranif` network, a `force`, or a `%v` query.

  In most RTL none of these applies: every driver is `strong`, the plane
  is absent, and resolution is the plain wired rule in §2.3.
- Strength ranges (an ambiguous strength such as `65X`, which arises when
  a strength-capable gate drives an X) are stored as two 4-bit fields, low
  and high, in the same plane. The common case stores low = high.

Memory: a 64-lane 32-bit net is 2 planes × 32 words × 8 bytes = 512 bytes
in its value planes. A 4-bit field per lane-bit is another 1 KiB, so the
pair of a driver, or the low and high of a range, is 2 KiB; a one-lane
32-bit net pays 16 bytes for its value planes and 32 for the pair. So the
strength plane is never allocated for a net that does not need it, and in
a standard-cell netlist no net needs it.

### 2.2 Resolution

With strength present, resolution is per lane and per bit, not a
bit-parallel boolean formula, because each lane carries its own strength
number:

1. Drop drivers whose value is Z or whose strength is `highz`.
2. If the remaining drivers agree in value, the net takes that value and
   the strongest strength.
3. Otherwise the stronger driver wins; if the top two strengths are equal,
   the result is X with that strength.

Steps 2 and 3 describe drivers holding a known 0 or 1. A driver holding X
is a range, not a strength, and resolving ranges gives a range, which is
why the net's plane stores a low and a high field. Checked against Icarus
Verilog 13.0 (and covered by `ambiguous_strength_tries_both_sides` in
`iapyx-value/src/strength.rs`): an X driven with `(strong1, weak0)` is a 0
at weak or a 1 at strong. Resolved with a `pull1` driver the net is 1
(only a 1 survives, at pull to strong); resolved with a `pull0` driver it
is X, because `pull0` outpulls the weak 0 side but not the strong 1 side.
This note does not restate the range arithmetic: `resolve` in
`iapyx-value/src/strength.rs` is the reference, and the kernel's strength
path is tested against it.

For known drivers, steps 2 and 3 are two SIMD compares over 16 packed
fields: a lane-wise `max` of strength tagged with value, then a compare of
the winner against the second-strongest of the opposite polarity. The
portable SIMD layer of the value library (#19) provides the lane-wise
`max`, `min` and blend. Whether the range case vectorizes as cleanly is
not established here.

For a net with one driver — the overwhelmingly common gate-level case —
elaboration removes the resolution step and the driver's planes are the
net's planes (a copy on commit), but only when those planes already are
the effective drive: neither drive strength is `highz` and the net type
adds no drive of its own. Otherwise the copy is wrong. On Icarus Verilog
13.0, `assign (strong1, highz0) y = a;` gives `y=z` when `a` is 0.

### 2.3 Plain wired nets

Without strength, that is when §2.1 allocates no strength plane,
resolution among `n` drivers is the fold of a four-state wired operator
that treats Z as neutral. It assumes equal strengths, so it does not
apply otherwise: on Icarus Verilog 13.0 a weak 0 against a
default-strength 1 resolves to 1, as does a weak 0 on a `tri1`, and a
`bufif1` with an unknown control and a 0 input against a continuous 0
resolves to 0.

```
za = xa & ~va                  zb = xb & ~vb                (Z digits)
ux = (xa & va) | (xb & vb)                                  (an X digit on either side)
kd = ~xa & ~xb & (va ^ vb)                                  (two known digits that differ)
x_out = ux | kd | (za & zb)
v_out = (za & vb) | (zb & va) | (~za & ~zb & va & vb) | ux | kd
```

A Z driver is transparent: the other driver's digit passes through
unchanged. Two known drivers of 0 and 1 give X. An X driver gives X
whatever the other driver is — a known 0 or a known 1 included, because at
equal strength neither wins. Two Z drivers leave Z — exactly what a `wire`
with two continuous assignments does. Continuous assignments and
primitive outputs are the drivers; `wand`, `wor`, `trior` and `triand`
are the same fold with a different table.

### 2.4 What is not bit-parallel

`trireg` with charge strength (large, medium, small) decays over time, and
the `tran` switches build a network whose membership changes with the
values on their control inputs. Both are evaluated as elaborated
equations over the nets of the network rather than as bit-planes; they
are scheduled in the active region like any other evaluation. The
detailed behaviour is specified from the standard (IEEE 1364-2005 § 7;
IEEE 1800-2017 § 28) and checked differentially; this note fixes only
where the data lives.

## 3. Scheduling: the standard's regions and how each is implemented

### 3.1 What the standard fixes

IEEE 1800-2017 § 4.4.1 (Figure 4.1) divides every time slot into regions
and fixes their order. Within the active, inactive and non-blocking
update regions the standard allows any order (§ 4.4.3 to § 4.4.5); the
reference simulators' choices are the subject of the scheduling
specification (#20) and become iapyx's default policy. The kernel's job is
to make every such policy expressible as data.

### 3.2 The regions and their implementation

| Region (IEEE 1800-2017) | What runs there | Implementation |
|---|---|---|
| Preponed (§ 4.4.2) | Sampling for concurrent assertions and for `#1step` clocking inputs, the default input skew | A per-slot list of `(source, sampled)` plane pairs; copied in one pass before the active region starts. Other clocking input skews are sampled elsewhere (below) |
| Active (§ 4.4.3) | Blocking assignments, continuous assignment and primitive evaluation, evaluation of non-blocking right-hand sides, `$display` | The run queue: a deque of process indices, pushed by fanout when a variable commits a change, deduplicated by a pending flag |
| Inactive (§ 4.4.4) | `#0` and events scheduled for the current time with zero delay | A second deque, drained when the run queue is empty; anything it wakes goes back to the run queue |
| Non-blocking update (§ 4.4.5) | The updates whose values were sampled in the active region | A bump-allocated list of `(variable, planes)` applied in queue order when active and inactive are both empty; each change wakes its fanout and re-enters the active region |
| Post-NBA, a PLI region (§ 4.4.3.4) | `cbReadWriteSynch` callbacks, once the design updates have settled | A list of pending callbacks, delivered when the active, inactive and update queues are all empty (§3.6) |
| Observed (§ 4.4.6) | Evaluation of concurrent assertions on the sampled values; sampling of `#0` clocking inputs; the clocking block event | The property evaluators run over the preponed samples, and failures enqueue action blocks. A clocking block whose event occurred copies its `#0` inputs here, then triggers its own event |
| Reactive (§ 4.4.7) | Assertion action blocks, checkers, `clocking` outputs, testbench processes | A third deque with the same mechanics as the run queue; a reactive process that changes a design variable re-enters the active region |
| Re-Inactive (§ 4.4.8), Re-NBA (§ 4.4.9) | `#0` and non-blocking updates from the reactive region | The same two structures, keyed by region |
| Postponed (§ 4.4.10) | `$strobe`, `$monitor`, the end-of-slot trace flush | A list of pending outputs written after every other region is empty |

`final` procedures (IEEE 1800-2017 § 9) run once after the last time
slot; `$finish` and `$stop` are simulator control, not regions.

Two rules make the loop terminate and stay observable:

- A time slot iterates active → inactive → update until all three are
  empty, then runs observed, reactive and its two sub-regions, then
  postponed. A design event generated in the reactive region restarts the
  active loop in the same slot.
- The kernel counts the iterations of the inner loop *within one time
  slot*; a count that spans slots would stop a long run of well-behaved
  ones. Past a configurable limit (default 100 000) it reports a zero-delay
  loop with the processes involved, instead of hanging. (The prototype's
  limit is 1 000 000 per slot, kept apart from its lifetime total of
  rounds, which is only reported.)

**Clocking input sampling** follows the signal's input skew
(IEEE 1800-2017 § 14.3, § 14.4, § 14.13), which the elaborated design
records per clocking signal, with the block's default applying where the
signal writes none. One preponed pass for every input would be wrong:
with `q` at 0 and `q <= 1` on the clock edge, Verilator 5.054 reads 1
through an `input #0` clockvar and 0 through an `input #1step` one.

| Input skew | Value the clockvar takes at the clocking event | Kernel |
|---|---|---|
| `#1step` (the default) | the signal's last value before the event's time step | the preponed copy |
| explicit `#0` | its value in the Observed region | copied in the Observed region, after the active and NBA iterations; not copied again in that slot unless the clocking event occurs again |
| `#N`, N > 0 | its value in the Postponed region of the time step N time units before the event | a per-signal history of `(time, planes)` recorded at the end of each slot that changes it, kept back to N |

A skew that names an edge (`input negedge`) takes that edge of the
clocking signal as the sampling instant (§ 14.3). In every case the
clockvars are updated before the block's event is triggered, in the
Observed region, so a process waiting on `@(cb)` reads the new samples.
The prototype implements none of this.

### 3.3 Processes as segments

A process (`always`, `initial`, `always_comb`, `always_ff`, `always_latch`,
a continuous assignment, a primitive, a `final` or `initial` in a program
or checker) is resumable: it runs until a timing control (`@`, `#`,
`wait`) suspends it, and the scheduler resumes it when the event fires.
Three implementations are possible: one OS thread per process, a stackful
coroutine per process, or **segments** — the kernel's choice.

A segment is a straight-line run of IR between two suspension points.
The process state is `(segment index, register file)`; the scheduler
resumes a process by calling the segment's code with its register file.
Loops with delays (`always #5 clk = ~clk;`) are segments that end by
re-enqueueing themselves; `fork`/`join` creates child segments that
signal a join counter; `disable` and `return` are a segment-end with a
jump. Neither threads nor coroutines are used because a design can hold a
million processes and both cost a stack per process.

### 3.4 Wake-up: sensitivity compiled into fanout

Elaboration resolves every explicit and implicit sensitivity list into a
**fanout table** that records the processes that wake when a variable
changes. In particular, `always_comb` includes reads inside called
functions, including module variables that are absent from the argument
list. Its implicit sensitivity excludes local variables and expressions
written by the block or its called functions (IEEE 1800-2017 § 9.2.2.2.1).
`always @*` includes reads in its statement, including function call
arguments, but does not extend sensitivity into the function body (§4.3).
Edge sensitivities (`posedge`, `negedge`, `edge`)
store both bits, `v` and `x`, of the previous digit of the variable's
least significant bit and test the standard's
transitions (IEEE 1800-2017 § 9.4.2): posedge is 0→1, 0→X, 0→Z, X→1 or
Z→1; negedge is 1→0, 1→X, 1→Z, X→0 or Z→0. A change between X and Z is
neither. So `0 → z → 1` is two positive edges and `1 → z → 0` two negative
ones, as the scheduling specification records (`docs/specs/scheduling.md`,
S21). The value plane alone is not enough: 1 and X both have `v=1`, yet
1→Z is a negative edge and X→Z is none, as Icarus Verilog 13.0 observes.

When a variable commits a new value, the kernel walks the variable's
fanout list once and pushes each process that is not already pending.
Deduplication uses a pending lane mask per process (one bit for a single
lane). Each triggering change contributes its lanes to the mask. The queue
is a deque so that the policy can push at either end: a last-in-first-out active region, a
first-in-first-out one, or a priority by declaration order all reduce to
which end a process is pushed to and in what order the fanout list is
sorted. The scheduling specification (#20) decides the default; the
kernel only guarantees the standard's region order.

### 3.5 Time

Time is a 64-bit tick count scaled by the module's time unit and
precision, so `#2.5ns` is an exact integer of ticks and a `#0` never
needs a floating value. Each time slot holds the nine region queues of
§3.2.

The data structure that maps a tick to its slot is chosen in phase 2
from three candidates with the same contract — O(1) insert, O(1) slot
open, memory proportional to the number of scheduled events rather than
to the time range, deterministic for a given insertion order: a
hierarchical timing wheel (Varghese and Lauck, 1987), a calendar queue
(Brown, 1988), or a binary heap with a per-slot ring for the near future.
The prototype's scheduler has one slot and two regions; the production
queue is built in phase 2 of epic #17 (§8, question 4).

The reference simulators' same-time ordering is the scheduling
specification (#20), which this note defers to.

### 3.6 Where the read-write callback runs

The standard places `cbReadWriteSynch` in the Pre-NBA or the Post-NBA
region (IEEE 1800-2017 § 4.10, Table 4-1). iapyx uses Post-NBA, so that
the callback reads the results of the slot's non-blocking updates, as
Icarus Verilog 13.0 does for a callback registered before `q <= 1` is
scheduled: it reads 1. It is not ordinary active work, which would run
before the update region and read the old value.

1. Run the active, inactive and non-blocking update queues until all
   three are empty.
2. Deliver the `cbReadWriteSynch` callbacks pending at that moment.
3. If a callback wrote a value or scheduled an event in the current slot,
   go back to step 1. A callback registered during step 2 is delivered
   after that next settling, not in the same delivery.
4. Otherwise continue to the observed and reactive regions, and last to
   the postponed region, where `$strobe` and `cbReadOnlySynch` read the
   final values and nothing may write.

A design event from the reactive region restarts the loop at step 1, so a
callback still pending then is delivered after that settling.

## 4. The intermediate representation

The front end elaborates source into an **instance graph**: scopes
(packages, modules, interfaces, programs, checkers, generate blocks),
variables and nets with a plane index into the state vector, and
processes. Everything the kernel executes is one instruction set, the IR,
and every back end (interpreter, JIT, ahead-of-time, the reference model
used by the tests) executes the same IR.

### 4.1 Shape

- **Register-based.** Operands are virtual registers, each a vector of
  `w` bits in two planes. The register file of a segment is a flat array
  of plane words; the interpreter indexes it directly and the JIT
  allocates it to machine registers.
- **Single assignment within a segment** makes register allocation
  trivial for the compiled back ends and lets the interpreter skip a
  copy per statement. Across segments the variables are the state.
- **Segments end in a wait.** The last instruction of a segment is
  always a suspension: `Wait(events)`, `Delay(ticks)`, `WaitNamed`,
  `Finish`.
- **State has one home.** Variables live in the state vector at a plane
  index known to the IR; the IR refers to them by index, never by name.

### 4.2 Instruction set

| Group | Instructions |
|---|---|
| Value | `Const`, `Load`, `Store` (blocking), `NbaUpdate` (sample now, apply in the update region), `And`, `Or`, `Xor`, `Not`, `Add`, `Sub`, `Mul`, `Div`, `Mod`, `Shl`, `Shr`, `Asr`, `Lt`, `Le`, `Eq`, `EqCase` (`===`), `Ne`, `NeCase`, `Mux`, `Concat`, `PartSelect`, `RedAnd`, `RedOr`, `RedXor`, `SignExt`, `ZeroExt` |
| Memory | `ArrayLoad`, `ArrayStore`, and the `Nba` variants that apply in the update region |
| Control | `Br`, `CondBr` between segments: a segment is straight-line, so a branch inside a process becomes a branch tree of segments with the register file carried across |
| Calls | `Call` (function: inlined when small and free of side effects, otherwise a jump to a shared segment), `SysTask` (display family, file I/O, time, random, memory loading) |
| Events | `Wait`, `Delay`, `Trigger`, `WaitNamed`, `Fork`, `Join`, `Disable` |

Each instruction is tagged two-state or four-state (§1.3), and with the
vector width in words. The tag is what the JIT specialises on.

### 4.3 Lowering rules

- A continuous assignment is one process with an implicit sensitivity on
  every variable of its right-hand side. Its evaluation delivers the
  target's new value as an *active-region* update event, not a
  non-blocking update: after `assign b = a;` a process woken by `a` in the
  same time slot, or a `#0` observer, already sees the new `b`, whereas a
  non-blocking update would show the old value until the update region
  (`docs/specs/scheduling.md`, S19). A net with several drivers also has its
  resolution step (§2.3) as a process.
- `always_comb` uses the implicit sensitivity rules in §3.4, including
  function-body reads subject to the stated exclusions. It is evaluated
  once at time zero (IEEE 1800-2017 § 9).
- `always_ff` and `always @(posedge …)` are edge-sensitive processes
  whose fanout entry carries the edge test.
- `always @*` waits for a sensitivity event without a time-zero pass.
  Its implicit sensitivity includes function arguments but excludes
  additional variables read only inside a called function. For example,
  if `f(arg)` reads a module variable, changing only that variable wakes
  an `always_comb` using `f(arg)` while an `always @*` using that same
  call waits for a change in an argument or another sensitive signal.
- Functions are inlined when small and side-effect free, otherwise they
  become a shared segment reached by `Call`; tasks always do.
- Generate loops are unrolled at elaboration; the instance graph has no
  loops left.
- Constants are folded at lowering; a constant `Load` disappears.
- Continuous assignments and primitives, whose outputs are delivered as
  active-region update events, are **levelized**: among those already
  ready, the kernel evaluates them in data-flow order, which the standard
  allows for active events (§ 4.4.3). Levelizing only orders the run
  queue. It merges no update events: every change of an intermediate
  signal still commits and wakes its observers. It also never moves work
  across a region boundary. What a woken observer reads further down the
  chain depends on the active-region order, where the references differ
  (`docs/specs/scheduling.md`, S19 and S20).
- A process that delivers by non-blocking assignment is **not**
  levelized, `always_comb` included, because each link is a separate
  update round that the design can observe. With `always_comb b <= a;`,
  `always_comb c <= b;` and `a` rising from a settled 0, an `@(b)` observer
  that then waits `#0` reads `b=1 c=0`, and `$strobe` reads `b=1 c=1` (observed on
  Icarus Verilog 13.0). Processes with blocking assignments to shared
  variables are not reordered either: the active-region order is
  observable through them, so they keep the order the scheduling
  specification (#20) prescribes.

## 5. Execution strategy

The question is which of three strategies runs the IR: an optimized
interpreter, a just-in-time compiler through a permissively licensed code
generator, or ahead-of-time compilation. They differ in two quantities:
**start-up**, the time from "IR in hand" to "the first event can run",
and **run speed**, the time per event. The prototype in
`tools/kernel-exec/` measures both on the same design and the same
scheduler. The historical start-up intervals used for the table are
defined individually in §5.3.

### 5.1 The prototype

- **Design.** A generated netlist: `P` clocked processes, each reading
  three state variables and computing a 32-bit next value through 12 IR
  instructions (3 loads, 1 constant, and, xor, not, or, add, compare,
  4-state mux, 1 non-blocking store), plus `P/4` combinational processes
  of 10 instructions sensitive to the clocked processes' outputs.
  Variable indices are 16 bits wide, so the generator refuses `P` above
  52 428. Every
  clock, the scheduler toggles the clock and runs the active and
  non-blocking regions until quiescent. The prototype commits every
  process's output through the non-blocking update region, including the
  combinational processes' outputs, which §4.3 delivers as active-region
  events; the measurements bound the cost of evaluating and committing a
  process, not which region a commit lands in.
- **Value layout.** The two bit-planes of §1, in two configurations: one
  lane (a 32-bit vector is one word per plane) and 64 lanes (the vector
  is 32 words per plane, one bit of each of 64 stimuli per word).
- **Back ends.** (a) *Interpreter*: register-based bytecode, operands
  pre-resolved to register indices, a jump-table dispatch, and no
  allocation during `Engine::run`, in the interpreter or the scheduler (a
  test counts allocator calls). (b) *JIT*: each process becomes one function through
  Cranelift 0.138.1 (`opt_level = speed`), planes as `i64` values. (c)
  *AOT*: each process becomes one C function, compiled by the system C
  compiler at `-O2` into a shared object that is loaded with `dlopen`.
  The three run the same IR on the same scheduler through the same call
  site, and the tests check that all three, and a bit-at-a-time scalar
  model, agree on the final state for widths 1, 5, 32 and 64 in both lane
  configurations. A compiled engine is built from an object that owns the
  JIT module or the loaded library together with the layout it was
  compiled for (lanes, width, state size, outputs per process); the engine
  refuses a mismatch, keeps the code alive as long as it can call it, and
  holds its state in a fixed-size buffer that callers can read but not
  resize. The JIT checks byte-offset arithmetic and rejects any load or
  store whose displacement exceeds the signed 32-bit immediate range.
  The scheduler carries the triggering lane mask through each evaluation
  and non-blocking commit (§7).
- **What it leaves out.** Control flow, memory, calls, the VPI, waveform
  dumping, and seven of the nine scheduling regions. Its numbers bound
  the *evaluation* cost of a process, not the cost of a real design.

### 5.2 Conditions of the measurement

| Condition | Value |
|---|---|
| Hardware | Intel Xeon Platinum 8488C (Sapphire Rapids), KVM guest, 16 vCPUs, 61 GiB |
| Threads | 1 (the benchmark is single-threaded) |
| Host load | 1-minute load average 2.9 to 7.3 from other jobs during the runs |
| Toolchain | rustc 1.100.0, Cranelift 0.138.1 (from the historical lockfile), gcc 13.3.0 (`cc -O2`), Ubuntu 24.04, Linux 7.0.0 |
| Repetitions | one run per cell; differences under about 10 % are within noise |
| Revision | [`6f3eb97a7306dc4d79bf9ada5b2e80b672b8f4d4`](https://github.com/2AMLogic/iapyx/commit/6f3eb97a7306dc4d79bf9ada5b2e80b672b8f4d4), including its `Cargo.lock` and the original `prototypes/kernel-exec` path |
| Prototype | Historical measurements before the operator, masked-commit, padding and native displacement corrections in #47. Their effects on timing have yet to be measured. The measured scheduler also allocated its update buffers anew in each update round. |
| Date | 2026-12-15 |

To reproduce the historical table, use the measured revision in a
separate checkout and run its locked benchmark with the toolchain above:

```
git worktree add --detach ../iapyx-kernel-measurement 6f3eb97a7306dc4d79bf9ada5b2e80b672b8f4d4
cd ../iapyx-kernel-measurement
cargo run --locked --release -p kernel-exec-proto --features jit,aot --bin bench -- \
  --processes 64,512 --lanes 1,64 --evals 4000000 --repeats 1
cargo run --locked --release -p kernel-exec-proto --features jit,aot --bin bench -- \
  --processes 4096 --lanes 1 --evals 6000000 --repeats 1
```

The historical lockfile pins the Cranelift support crates to 0.138.1.
The current lockfile includes some 0.138.2 support crates, and the
current prototype has corrected semantics. The table reflects the
original measurements only. The historical scheduler could commit
non-triggered lanes, so the per-stimulus figures describe raw execution
work in that prototype. Independent simulation throughput requires a
measurement of the corrected scheduler.

### 5.3 Results

`P` is the number of clocked processes; the design has `P + P/4`
processes in total. Historical *Build* intervals differ by back end.
The interpreter includes engine and scheduler construction and IR
installation. JIT measures native compilation and finalization. AOT
measures source emission, compilation and library loading. The native
intervals exclude engine and scheduler construction. All three omit
initial-state ingestion. The current benchmark times the full build,
including scheduler construction and initial-state ingestion, for each
back end. Historical *Run* is the time per group evaluation divided by
the number of lanes for the ns-per-stimulus column.

| lanes | P | backend | build | run (ns/evaluation) | ns per stimulus |
|---:|---:|---|---:|---:|---:|
| 1 | 64 | interpreter | 0.03 ms | 91.6 | 91.6 |
| 1 | 64 | JIT | 19 ms | 35.5 | 35.5 |
| 1 | 64 | AOT | 525 ms (emit 0.9, cc 524, load 0.1) | 35.3 | 35.3 |
| 1 | 512 | interpreter | 0.25 ms | 93.5 | 93.5 |
| 1 | 512 | JIT | 145 ms | 39.3 | 39.3 |
| 1 | 512 | AOT | 3 965 ms (6.5 / 3 959 / 0.1) | 34.1 | 34.1 |
| 1 | 4096 | interpreter | 1.7 ms | 94.1 | 94.1 |
| 1 | 4096 | JIT | 1 227 ms | 95.9 | 95.9 |
| 1 | 4096 | AOT | 31 763 ms (67 / 31 696 / 0.6) | 81.5 | 81.5 |
| 64 | 64 | interpreter | 0.05 ms | 355 | 5.5 |
| 64 | 64 | JIT | 542 ms | 460 | 7.2 |
| 64 | 64 | AOT | 22 063 ms (50 / 22 013 / 0.1) | 343 | 5.4 |
| 64 | 512 | interpreter | 1.6 ms | 666 | 10.4 |
| 64 | 512 | JIT | 3 915 ms | 1 499 | 23.4 |
| 64 | 512 | AOT | 179 359 ms (195 / 179 163 / 0.2) | 1 280 | 20.0 |

### 5.4 What the numbers say

The following comparisons refer to the historical table and need
remeasurement with the corrected prototype before setting performance
targets.

1. **Start-up.** Interpreter construction takes 0.3 to 0.4 µs per process:
   1.7 ms for 5 120 processes. The JIT costs 0.23 to 0.24 ms per process,
   single-threaded, so a design with 100 000 processes would take about
   24 s on one core and about 1.5 s on the 16 cores of this host if
   compilation were spread across them (both figures are extrapolated
   from the measured cost per process; the parallel one is not measured).
   The ahead-of-time path costs 6 to 7 ms per process at one lane and
   280 ms per process at 64 lanes, nearly all of it in the C compiler:
   26 times the JIT at one lane and 40 times at 64 lanes. The cost per
   process is flat across 80, 640 and 5 120 processes, so the total grows
   linearly with the design.
2. **Run speed, one lane, small design.** Compiled code is 2.4 to 2.6
   times faster than the interpreter at 64 to 512 processes, and the JIT
   and the ahead-of-time path are indistinguishable: 35.5 against 35.3
   ns per evaluation at 64 processes, 39.3 against 34.1 at 512. For this
   IR, Cranelift at `opt_level = speed` produces code as fast as gcc
   `-O2`.
3. **Run speed, one lane, large design.** At 5 120 processes the
   advantage has mostly gone: interpreter 94.1, JIT 95.9, AOT 81.5 ns per
   evaluation — 1.0 and 1.15 times the interpreter. The likely cause
   (not profiled) is that the working set — state, output buffers and,
   for compiled code, the code itself — no longer fits the caches, so
   every back end is memory-bound at about 100 ns per evaluation.
4. **Run speed, 64 lanes.** The interpreter is the fastest of the three
   at 512 processes and level with the ahead-of-time path at 64: 5.5 to
   10.4 ns per stimulus, against 91.6 to 94.1 ns for the same interpreter
   at one lane — 9 to 17 times the throughput per stimulus from batching
   alone. The compiled back ends do not help: the JIT is 1.3 to 2.2 times
   slower than the interpreter, and the ahead-of-time path is 1.9 times
   slower at 512 processes. At 64 processes the ahead-of-time path's 343
   ns and the interpreter's 355 ns differ by 3 %, inside the stated
   noise, so that cell is a tie, not a ranking. The likely cause (not
   profiled) is that the prototype's code generators unroll the word
   dimension, so a process becomes thousands of instructions with
   hundreds of live values. A code generator that emits a loop over the
   word dimension would keep the code small; that variant is not
   measured (§8, question 2).
5. **Where the time goes** (an estimate from the instruction counts, not
   a profile). The interpreter spends about 7.7 ns per IR instruction at
   one lane (92 ns for 12 instructions), of which dispatch and
   register-file traffic are the bulk. If compiled code spends 1.5 to
   2 ns per instruction, the remaining 15 to 20 ns per evaluation is the
   scheduler: the queue pop, the output copy, the update entry and the
   change test. For compiled code the scheduler is therefore about half
   of the time at small designs, and it is the floor that no code
   generator lowers.

### 5.5 Recommendation

1. **Ship the interpreter as the first engine, with batching as the main
   speed lever.** It starts in microseconds, it is the reference the
   other back ends are tested against. The historical 64-lane result of
   5.5 to 10.4 ns per stimulus-evaluation motivates batching for the
   batched-regression target (100 times on a regression, README).
   Remeasure with masked commits before quantifying that speedup.
   The kernel is built so that the interpreter's bytecode is the IR of
   §4, so nothing is thrown away.
2. **Add a Cranelift JIT as a second tier for single-lane runs, behind a
   re-measurement gate.** Compiled evaluation is 2.4 to 2.6 times faster
   than the interpreter when the design fits the cache, and the single-run
   target (10 times Icarus Verilog on a single RTL run) is a single-lane
   target. The gate: the JIT must emit loops over the word dimension, and
   it must beat the interpreter by at least 1.5 times on a design of at
   least 5 000 processes before it becomes the default for large
   designs; until then it is opt-in. Compilation runs on the other cores
   while the interpreter starts, and a process switches to its compiled
   segment at its next suspension, so start-up stays at the
   interpreter's microseconds.
3. **Do not build the ahead-of-time path.** It buys nothing in run speed
   over the JIT (point 2 of §5.4), costs 26 to 40 times more at
   start-up, and adds a dependency on a C compiler at run time. The
   one thing it offers — a cache of compiled code across runs — is better
   had by caching the JIT's output in phase 2, if the batched-regression
   workload (#25) ever shows the JIT's start-up mattering.
4. **Measure the scheduler before optimizing evaluation.** Points 3 and
   5 of §5.4 infer that large designs are memory-bound and that the
   scheduler is half of the compiled time; neither is profiled yet. The
   first profile of the real
   kernel should attribute time to queue management, state traffic and
   evaluation before any of them is tuned.

## 6. Threading

Three levels of parallelism are available; the recommendation uses the
first two and defers the third.

1. **Compilation.** Cranelift compiles functions independently, so JIT
   start-up divides by the number of cores. This is the cheap way to
   make the compiled tier's start-up tolerable; the prototype measures
   only one thread.
2. **Lanes and tests.** A batch of stimuli is independent per lane group
   once the lanes diverge (§7), and a regression is independent per test.
   Each thread runs its own scheduler over its own lane groups, sharing
   only the compiled IR and code, which are read-only. There is no
   synchronization between threads during a run, so this level scales
   linearly until memory bandwidth is the limit. The batched-regression
   target (100 times) rests on this level.
3. **Partitioning one run.** Splitting a single-lane design into shards
   that run on separate threads needs a barrier per region and per time
   slot, and a barrier costs on the order of a microsecond (not measured
   here) — a third or more of a whole time slot of the prototype's
   64-process design (2.8 µs compiled, 7.4 µs interpreted). It pays only
   for designs with many
   thousands of processes active in the same slot, and it makes the
   active-region order depend on thread timing unless the barrier is
   deterministic. Defer it until a profile shows a single run that is
   evaluation-bound and has the parallelism; the single-run target is
   against a single-threaded reference, so nothing forces it.

The foreign-language side (VPI for cocotb, #21) calls into the kernel
from one thread; callbacks are marshalled onto that thread at the region
boundaries the standard assigns to them (`cbReadWriteSynch` after the
design updates settle, §3.6; `cbReadOnlySynch` in the postponed region). The kernel never
calls out from a compilation thread.

## 7. Batching and the value layout

A **lane** is one stimulus: one independent copy of the design's inputs.
A **lane group** is 64 lanes, because the planes are 64-bit words.

The two-plane layout is already the transposed layout that batching
needs. At one lane, bit `i` of a vector is bit `i` of word `i / 64`. At
64 lanes, bit `i` of lane `l` is bit `l` of word `i`: the vector's plane
is `w` words instead of `ceil(w / 64)`. The batch dimension is simply
the word dimension of the plane, and the IR is unchanged: every bitwise
operator of §1.2 is the same instruction applied to `nwords` words,
which is why the prototype's interpreter runs both configurations with
one code path.

| | one lane | 64 lanes |
|---|---|---|
| words per plane for a `w`-bit vector | `ceil(w / 64)` | `w` |
| bytes for a 32-bit vector (two planes) | 16 | 512 |
| bytes **per stimulus** for a 32-bit vector | 16 | 8 |
| bytes per stimulus for a 1-bit scalar | 16 | 0.25 |
| bitwise operator | 1 word op | `w` word ops, 64 stimuli |
| arithmetic (`add`) | native `add` plus the unknown test | `w` steps of the ripple, 64 stimuli |

Three consequences:

- **Memory per stimulus falls.** A one-lane vector pays for whole words:
  a 1-bit `clk` costs 16 bytes. At 64 lanes every bit position is used by
  64 stimuli, and the storage per stimulus per bit is the ideal 2 bits.
- **Bitwise work nearly vanishes per stimulus.** A bitwise operator
  costs `w` word operations for 64 stimuli instead of one for a single
  stimulus: half the word operations per stimulus at 32 bits, with the
  dispatch and register-file overhead divided by 64. This is the source
  of the 9 to 17 times in §5.4.
- **Arithmetic becomes bit-sliced.** A one-lane 32-bit `add` is one
  machine addition; at 64 lanes it is 32 ripple steps of five boolean
  instructions, 160 word operations for 64 additions, or 2.5 per
  addition. Arithmetic-heavy RTL therefore gains less from batching than
  control- and logic-heavy RTL; the value library (#19) measures the
  operator throughput that decides how much less.

A process can be evaluated for all 64 lanes at once when any lane's
sensitivity fires. The scheduler carries a pending lane mask per process,
OR-ing the masks of all triggers before its evaluation. Each output
update carries that mask. Only those lanes may be written, even when an
untriggered lane's computed output would change. At commit, the OR of
the changed bits across both planes produces the next triggering mask.
The prototype implements these masked non-blocking commits. The engine
also needs masked `Store` and `NbaUpdate` instructions, per
[`docs/batching.md`](batching.md) §3.3. Lanes that diverge in time can
split the lane group into two groups, each with its own scheduler.
The batching note (#28) describes which tests can share a lane group,
how a testbench exposes independent tests, and the speedup model.

## 8. Open questions, each with a recommendation

1. **Is the interpreter fast enough for the single-run target, or is the
   JIT tier required from the start?** The prototype shows the compiled
   advantage at 2.5 times for small designs and none at 5 120 processes,
   where the run is memory-bound. *Recommendation:* build the interpreter
   first and profile a real corpus design before starting the JIT; the
   JIT's first task is the loop-shaped code generation of question 2.
   *What would change it:* a corpus profile in which dispatch, not
   memory traffic, dominates a single-lane run.
2. **Can the JIT win at 64 lanes with loop-shaped code?** Unmeasured.
   *Recommendation:* re-run the prototype with a per-instruction loop
   over the words before any JIT work is scheduled; if the looped JIT
   beats the interpreter by less than 1.3 times at 64 lanes, the JIT
   stays a single-lane tier only.
3. **Is Cranelift's licence admitted by the licence gate (#4)?** Yes.
   Its crates are `Apache-2.0 WITH LLVM-exception`, which `deny.toml`
   now lists and `CONTRIBUTING.md` names (the ruling is recorded in #53
   and was admitted by #165). The exception only removes the attribution
   requirement for combined works, so it is more permissive than plain
   Apache-2.0. *Recommendation:* keep it behind the `jit` feature of the
   kernel crate so that no build of iapyx without the JIT carries the
   dependency. *What would change it:* a ruling that withdraws the
   licence, in which case the JIT tier is rewritten over a hand-written
   encoder and the recommendation of §5.5 item 2 stands with a longer
   schedule.
4. **Hierarchical wheel, calendar queue or heap for the time queue?**
   *Recommendation:* start with the binary heap behind the §3.5 contract,
   measure on the corpus, and add the wheel only if the heap shows in the
   profile. A heap is 60 lines, deterministic and easy to verify.
5. **Where does the active-region order come from?** The standard leaves
   it open; the references differ; the specification (#20) decides.
   *Recommendation:* implement the deque with a pluggable push policy and
   ship the order the specification prescribes, with the other policies
   reachable by a flag for differential testing.
6. **Should segments be single-assignment in the IR or only in the
   compiled back ends?** *Recommendation:* single-assignment everywhere;
   it costs the interpreter nothing, makes the reference model and the
   compiled back ends agree by construction, and it is what the
   prototype does.
7. **Does batching pay for arithmetic-heavy designs?** The ripple adder
   costs 2.5 word operations per addition at 32 bits and 64 lanes.
   *Recommendation:* measure the operator mix of the corpus (#9) and,
   if arithmetic exceeds about a third of the operators, add a
   lane-packed arithmetic layout for wide vectors beside the bit-sliced
   one — an open question only the batching note (#28) can settle,
   because it changes the lane mapping.
8. **Is the JIT's compiled code cacheable across runs?** Cranelift does
   not serialize compiled code with its relocations. *Recommendation:*
   not needed for the first release; revisit only if the JIT tier ships
   and a regression of thousands of runs shows its start-up in the
   profile.

## References

- IEEE 1800-2017, *SystemVerilog — Unified Hardware Design, Specification
  and Verification Language*: § 4.4 (scheduling semantics and the event
  regions), § 6 and § 7 (data types; nets and variables), § 9 (processes),
  § 10 (assignments), § 11 (operators), § 12 (procedural statements and
  timing control), § 14 (clocking blocks), § 20 (utility system tasks),
  § 28 (gate and switch level modeling).
- IEEE 1364-2005, *Verilog Hardware Description Language*: § 3 (data
  types and strengths), § 5 (expressions), § 7 (gate and switch level
  modeling), § 9 (assignments).
- Varghese, G. and Lauck, T., "Hashed and hierarchical timing wheels:
  data structures for the efficient implementation of a timer facility",
  *IEEE/ACM Transactions on Networking*, 1997 (first published 1987).
- Brown, R., "Calendar queues: a fast O(1) priority queue implementation
  for the simulation event set problem", *Communications of the ACM*,
  1988.
- Cranelift (bytecodealliance/wasmtime), `Apache-2.0 WITH LLVM-exception`,
  crates.io `cranelift-*` 0.138.1.
- `libloading` (nagisa/rust_libloading), ISC, crates.io 0.9.1.

The IEEE standards and the two timing-queue papers are recorded in
[`sources.md`](sources.md) under its general rows. Cranelift and
`libloading` are crates.io dependencies, so they are not in that register;
their licences are checked where they are declared, under the dependency
rule in `CONTRIBUTING.md`.
