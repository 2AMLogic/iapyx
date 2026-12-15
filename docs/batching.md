# Batched simulation of many stimuli

*Design note for epic #25, written 2026-12-15. Nothing described here is
implemented, and no number in this note is a measurement: each figure is
either arithmetic on stated assumptions or a published result quoted with
its source. The benchmark protocol (#26) owns measurement. Its lane-affinity
report (§4.4) is the gate the Phase 2 build waits for.*

## 1. The job

A regression runs one design under many stimuli. Today every test is its own
process: the reference arrangement runs one process per test with every core
busy (#26). Each process elaborates the same design, initialises it, runs
one stimulus and throws it away.

iapyx runs the regression as one job: **compile once, then simulate many
tests as lanes of one simulation.** A *lane* is one test's simulation. Lanes
share the compiled design and, within a lane group, the time axis. They never
share values. The contract every decision below serves is:

> **Equivalence.** For every lane, a batched run produces what running that
> test alone produces: the same values at the end of every time slot, the
> same output text, the same end time and the same exit status.

Lane width and thread count are performance knobs only (the epic's success
criterion). Sections 3 and 4 make that hold by construction; §5.5 says how
it is tested.

## 2. Which tests share a compiled design

The batcher has no notion of a testbench. A batch is **one elaborated design
simulated in W lanes**. A test is what gives a lane its run-time inputs:
plus arguments, files, seeds and, for cocotb, the Python test that drives
it.

Two tests share a compiled design when elaboration gives the same design for
both. The *elaboration key* is:

- the source text and its includes;
- compiler directives that change elaboration: `define`, `ifdef` and the
  rest of the conditional group, `timescale`, `default_nettype`,
  `unconnected_drive`;
- the top-level module;
- parameter values, including overrides on the command line;
- library and binding configuration: `config`, `bind`, the library search
  order;
- the SDF annotation: file, corner and options.

What may differ per test, because it is read at run time:

- plus arguments, through `$test$plusargs` and `$value$plusargs`;
- seeds, through whatever plus argument or file the test reads to seed
  `$random`, `$urandom` and `std::randomize`;
- memory images and vectors, through `$readmemb`, `$readmemh` and file
  input;
- the expected-output files a test compares against;
- for cocotb, the test function and `COCOTB_RANDOM_SEED`.

What cannot: a different parameter value, top, define set or SDF corner
makes a different design. Tests that need one go in another batch. Annotating
lanes of one batch with different delays is possible in an event-driven
engine (a delay becomes a per-lane vector), but it is not in the first
version (§9, Q4).

**Grouping rule.** The manifest is sorted by elaboration key. Each key is
compiled once and run as one or more batches.

**Independence.** A lane starts at time zero in the initial state, as a
one-process-per-test run does. A test that relies on state left by an earlier
test in the same process is not an independent test. The batcher cannot see
this in the sources, so two things catch it: the equivalence test (§5.5),
and a rule in the runner: **a lane that fails in a batch is re-run alone
before its failure is reported.** The re-run costs what the reference
arrangement would have paid for that test anyway, and it separates "the test
failed" from "the test was not independent, or the engine got it wrong".

**Lane-scoped process state.** In the reference arrangement a test owns a
process: a working directory, an environment, standard output, open files,
random state and an exit status. In a batch each lane owns the same things,
scoped to the lane:

- **Plus arguments** are per lane.
- **Random state** is per lane, seeded from the manifest.
- **Files** resolve relative paths against the lane's directory,
  `results/<test>/`, so two lanes writing `trace.vcd` do not collide. That is
  the arrangement the reference runner gives each process.
- **Output**: `$display`, `$write`, `$strobe`, `$monitor` and warnings go to
  the lane's log. A combined log interleaves them with a lane prefix when
  asked for.
- **Dumps** are per lane, and a lane's dump equals its single-run dump.
- **Finish and status**: `$finish`, `$fatal` and the time limit end the
  lane, not the batch (`$stop` is refused in batch mode, §5.4). The
  batch's exit status is 0 only if every lane passed; the per-lane
  records say which did.
- **Environment and subprocesses**: `$getenv`, `$setenv` and `$system` act
  in the lane's scope. A construct whose effect the engine cannot scope to a
  lane is refused in batch mode (§5.4).

One saving falls out of this: when many lanes read the same memory image
file, it is read once and broadcast into their slices.

## 3. Lanes on bit-planes

### 3.1 Lane groups and words

A four-state value is two bits. The kernel note (#18) fixes the encoding:
two bit-planes per vector, plus strength planes for nets. Batching adds a
lane axis to every plane.

Lanes are processed a **lane group** at a time: W lanes that share one time
axis and one instruction stream. W is the width in bits of the kernel's
vector register for 1-bit values: 64 on scalar code, 256 with AVX2, 512 with
AVX-512. More lanes than W make more groups; a partial last group leaves bits
unused, masked off and never written.

### 3.2 Two lane layouts, chosen by width

**Packed** (bit-sliced): each plane of a k-bit signal is k words. Word i
holds bit i of the signal, and bit ℓ of every word belongs to lane ℓ. One
register operation evaluates W lanes of a 1-bit gate.

**Strided** (lane-major): each plane of a k-bit signal is stored lane by
lane, a lane's value contiguous. A vector register holds V/k′ complete
k′-bit values, where V is the register width and k′ the signal width rounded
up to the register's lane width (8, 16, 32 or 64 bits). One register
operation evaluates V/k′ lanes of a k-bit operation.

```
             lane 0   lane 1   lane 2   lane 3      (W = 4 for the picture)

packed   p  [   0   |   1    |   1    |   0   ]     one word per plane per bit
         m  [   0   |   0    |   1    |   0   ]     bit l of a word is lane l

strided     [ lane 0: 0x2A ] [ lane 1: 0x1F ] ...   one value per lane, contiguous
             [ plane p   ][ plane m   ]
```

Why both. Packed is at its best on 1-bit values: a two-input gate is two or
so register operations for all W lanes. It is poor on arithmetic, because a
k-bit ripple add carries along the bit positions and costs about 5k register
operations before the four-state rule is applied. Strided does the same add
in one operation per V/k′ lanes. For bitwise operations the two tie: both
fill every register bit. Strided also makes one lane's value a plain load,
which matters wherever lanes diverge and the engine works on one lane at a
time (§4.1).

The four-state rule costs more than the arithmetic. The standard makes the
whole result of an arithmetic operator unknown when any operand bit is
unknown (IEEE 1364-2005, arithmetic operators). Strided pays for that check
per lane: about ten register operations per register, against one for a
two-state add. Packed pays for it per plane. Hand counts for 256 lanes with
256-bit registers:

| Operation on 256 lanes | Packed | Strided | One lane at a time (word-level) |
|---|---|---|---|
| 1-bit AND | 2 | 2 (same layout) | about 500 |
| 32-bit bitwise AND | 64 | 64 | about 500 |
| 32-bit add | about 380 | about 320 | 1,500–2,000 |
| 32 × 32 multiply | over 10,000 | about 320 | about 2,000 |
| Read one lane's 32-bit value | about 64 | 1 | 1 |

These are counts of register operations, to be replaced by the value
library's measured counts (#19). They already settle the layout:

- **Packed for 1-bit values and narrow vectors.** This is the gate-level
  case and all control logic, and it is where lanes earn the full W.
- **Strided for wider vectors.** Arithmetic gains roughly V/(10k′) lanes per
  operation, not W: with 512-bit registers a 32-bit add serves about 1.6
  lanes per operation, against about six operations per lane one at a time.
  A fast path for registers with no unknown bit anywhere roughly doubles
  that; both paths compute the same values, so the choice cannot change a
  result.
- **The exact crossover width is measured, not assumed** (#19). Until then,
  the default is packed up to 4 bits and strided above.

**Arrays and dynamic state.** Elements of unpacked arrays are indexed per
lane, and the addresses diverge as soon as the seeds do. A sliced array then
costs one gather or scatter per lane per access, which is what a per-lane
copy costs, without the copy's cheap writes. So arrays are stored per lane,
each lane's array whole. The bits are the same either way. Objects created
at run time (class instances, dynamic arrays, queues, associative arrays,
mailboxes, semaphores) belong to a lane by nature and are never shared.
Automatic variables of a process are lane-layout state like any other
variable of the design.

The rule in one line: **state of the static hierarchy is in lane layout
except arrays, which are per lane; dynamic state is per lane.**

### 3.3 Events carry lane masks

An event in a batch is a change to some lanes' slices of a signal.

- **Change detection is the mask.** Comparing old and new plane words gives
  the changed lanes: for packed values, the XOR of the words.
- **An event carries lane values.** Besides time, region and sequence
  number, a pending update carries the value words to apply and the mask of
  lanes that scheduled it. Lanes that scheduled a different value for another
  time have their own entries.
- **Fanout runs once per group.** A gate whose input changed in any lane is
  evaluated once, for all lanes; the mask says which lanes' outputs may
  have changed.
- **Inertial delay is per lane.** When lane ℓ's input changes before its
  pending output event fires, ℓ is removed from that event's mask and a new
  event is scheduled for ℓ. An event whose mask empties is dropped.
- **Nonblocking assignments** update in the nonblocking-update region for
  the lanes that executed them.
- **Force and release** are a per-lane mask on the target, with the forced
  slices in lane layout. Resolution of a multi-driver net runs per lane.
- **Writes are masked.** A process writes only the lanes it is running for.
  Unused and finished lanes are never written.

### 3.4 Invariants

The engine keeps these, and the equivalence test checks them:

- **I1, independence.** No value flows between lanes. The only cross-lane
  operations are reductions over observation (§3.5), never over design
  state.
- **I2, order.** The order in which a lane's events are processed is a
  function of each event's own attributes (time, region, sequence number,
  signal), never of what other lanes have queued. A lane therefore sees the
  order it would see alone.
- **I3, masked writes.** Nothing writes a lane it is not running for.
- **I4, lane width.** W changes no value. Layout, fast paths and evaluation
  schedule (§4.3) are choices between ways of computing the same thing.
- **I5, start and end.** A lane starts at time zero in the initial state
  and ends at its own `$finish`, `$fatal` or time limit.

### 3.5 Cross-lane observation

Coverage is collected per lane and merged into one database; that is what a
regression wants from many seeds. Assertions, `$display` and dumps stay per
lane. No other reduction crosses lanes.

## 4. Divergence

Lanes diverge in three ways, and each costs something different: in control
flow (§4.1), in time (§4.2) and in which signals change (§4.3 and §4.4).

### 4.1 Control flow

Semantically every process of every lane is its own thread of control: a
batch of W lanes runs W simulations. The engine saves work by running
together the lanes of a process that are at the same control point, under a
lane mask. This is *mask-partitioned execution*.

- **Gates and continuous assignments** have no control flow. They are always
  uniform: one instruction stream for the whole group.
- **Processes** (`initial`, `always`, `always_comb`, task and function
  bodies) are kept as a set of lane groups, each at one control point: a
  statement plus, if suspended, the trigger it waits for.
- **Branches** run both arms, each under the mask of the lanes that took it.
- **Loops** run while any lane continues; lanes that exit leave the loop's
  mask. A loop whose bound is a lane value runs to the largest bound.
- **Event controls and delays** split a group: the lanes whose trigger fired
  continue, the rest stay waiting. `@(posedge clk)` fires for exactly the
  lanes whose slice of `clk` rose.
- **Reconvergence** merges groups that reach the same control point.

The cost of a process is proportional to the number of its groups, so the
worst case is W groups: plain replication. A group of one lane runs in
scalar mode on extracted values, which is cheaper than masked word
operations on one live bit. When more than half of a process's live lanes
are in singleton groups, the engine runs the rest the same way. Semantics do
not change with the choice.

What this means in practice: a clocked process without inner timing
controls, the common synthesisable shape, is one group whenever the lanes'
clocks tick together, and it is evaluated for W lanes at once. A process
with inner `@` or `#`, or with data-dependent waits such as `@(valid)`,
splits into as many groups as the lanes' timings differ.

### 4.2 Time

- **Within a lane group, time is shared.** The group visits every time slot
  in which any of its lanes has an event, and processes each slot in the
  standard's region order (IEEE 1800-2017 Clause 4; IEEE 1364-2005 Clause 11
  for the Verilog subset): active, inactive, read-write, nonblocking-update,
  read-only, reactive, postponed, for all lanes at once. A lane with nothing
  at a slot idles through it at no cost beyond the slot's advance.
- **A finished lane contributes nothing.** Its events are gone and its
  slices are frozen; its results are written when it ends.
- **Lane groups do not wait for each other.** A thread runs one group at a
  time with its own queue and its own time. There are no barriers between
  threads, so thread count cannot change a result, and a slow group delays
  nothing but itself.
- **Groups start together.** A group is admitted as a whole, and its lanes
  all start at time zero. That keeps the lanes' common prefix (reset, boot,
  the same first transactions) in lockstep, where every lane does the same
  thing at the same slot and costs one lane's work for all of them. A new
  group starts when a thread is free. Tests are sorted by expected duration,
  longest first, so the groups of a batch end together.

The time axis is the batch's, and a lane's `$time` is relative to its
group's start, so a group admitted later is exact as well.

### 4.3 Event-driven against oblivious evaluation

Once a group reaches a slot, there are two ways to run the design's gates,
continuous assignments and combinational processes:

- **Event-driven.** Evaluate only what changed: the union over lanes of the
  gates with a changed input. Per slot it costs the active gates times the
  event-driven cost per gate.
- **Oblivious.** A levelised sweep of the whole design at every active
  slot, repeated until no slice changes. Delayed results are scheduled as
  usual. Per slot it costs all gates times the compiled cost per gate, which
  is lower: no queue, no fanout bookkeeping, straight-line code.

**The crossover.** Levelised compiled evaluation was 1.5 to 3.4 times faster
than levelised event-driven evaluation on the combinational circuits LECSIM
was tested on [S9], so the sweep wins once more than about a third to two
thirds of the gates are active at a slot. One lane alone is rarely that
dense. A batch is: with independent lanes of density d each, the union's
density is 1 − (1 − d)^W. At d = 2% it is 28% at 16 lanes, 48% at 32 and 73%
at 64. **The wider the batch, the more the sweep wins**, and it wins
precisely when event-driven evaluation is losing to divergence:

- Event-driven work is the union of signal changes. It erodes with *signal
  divergence* (§4.4): with W uncorrelated lanes it can approach W times the
  work for one lane, so the slicing gain falls from W towards 1.
- Oblivious work is per slot, whatever changed. It erodes only with *time
  divergence*: whether the lanes have their events in the same slots.
  Tests that share a clock have little time divergence (§4.4), so the sweep
  keeps nearly the full W.

**When the sweep is allowed.** It reschedules work; it may not change what
a lane can observe. A zero-delay combinational cone may be swept when it is
*collapsible*:

1. it is acyclic;
2. no process reads any net inside the cone, only its outputs;
3. no system task reads a net inside it (`$display`, `$strobe`, `$monitor`,
   file output);
4. no dumped signal is inside it: asking for a trace of a signal opts its
   cone out.

Inside such a cone the intermediate values of a slot are unobservable, so
reaching the settled value in one sweep is the same simulation. Delayed
gates need no such care: their results land in later slots, and a sweep that
evaluates every gate at the current slot and schedules what changed is
event-accurate by construction.

**Decision.** The engine has both schedules and meets one invariant with
them (I4), so a result never depends on which ran.

- The front end marks collapsible cones statically.
- Per slot, the group counts its active gates and sweeps a collapsible cone
  when the count passes a fraction of its size; otherwise it follows
  events. The fraction starts at the LECSIM ratio and is measured (#18's
  prototype, #26's baselines).
- The engine never applies the sweep where the conditions fail, so a
  testbench that watches a cone's insides with `#0`, `$display` or `@(net)`
  runs event-driven and sees every intermediate value an event-driven
  scheduler produces.
- The single-lane engine offers the same switch. The runner uses the same
  setting for a lane's confirmation run (§2) as the batch used.

Ravel's waveform algebra is the published alternative for compiled,
delay-accurate simulation of synchronous circuits [S10]. It is not chosen
for the first version: it changes the evaluation model, where the sweep only
reschedules it.

### 4.4 Quantifying divergence

The epic's risk is that divergence erodes batching on control-heavy tests.
Three numbers say how much, for a given design and a given word of W lanes.
All three come from single-lane runs, so they can be measured before any
batched engine exists.

For lane k, let E_k be the set of (slot, gate) pairs it evaluates, and T_k
the set of slots at which it evaluates anything.

- **Signal divergence** ρ_S = |∪E_k| ÷ mean |E_k|: how many more gate
  evaluations the batch does than one lane. Between 1 (every lane evaluates
  the same gates at the same slots) and W (no two lanes ever share one).
- **Time divergence** ρ_T = |∪T_k| ÷ mean |T_k|: how many more slots the
  batch visits. Between 1 and W.
- **Lane-invariant share** f: the fraction of a lane's evaluations that
  every other lane makes at the same slot: clocks, resets, shared control.

A two-class estimate connects them. If a fraction f of a lane's evaluations
is shared and the rest independent and sparse, then ρ_S ≈ f + (1 − f)·W, and
the number of lanes per shared evaluation, W/ρ_S, is:

| f | W = 64 | W = 256 | W = 512 |
|---|---|---|---|
| 0.5 | 2.0 | 2.0 | 2.0 |
| 0.9 | 8.8 | 9.7 | 9.8 |
| 0.99 | 39 | 72 | 84 |

The lesson is that in event-driven mode **widening the word stops helping
once W is large, and only f matters**: the lane gain W/ρ_S saturates at
1 ÷ (1 − f), as the f = 0.99 row climbing toward 100 shows. The gain to
the kernel's own time saturates lower still, at 1 ÷ (a·(1 − f) + b),
because the share b that slicing cannot touch is paid per lane whatever
the width (§7.2).
In oblivious mode the erosion is ρ_T, which is near 1 for synchronous tests
sharing a clock.

Where each risk bites, so the report can name it:

- **Data-dependent control flow** (branchy testbenches, `@(valid)` waits,
  different clock periods) splits processes into groups and raises the
  non-sliceable share b (§7). Control-heavy *designs* with little arithmetic
  are otherwise the best case for lanes: their work is 1-bit logic at the
  full W.
- **Signal divergence** erodes the event-driven schedule; it is the one that
  bites in timed gate-level netlists, where activity is data-dominated.
- **Time divergence** erodes the sweep; it is why lanes are grouped by clock.

**The lane-affinity report** is the measurement, and it belongs in the
benchmark protocol (#26) for each regression benchmark design:

1. Run the regression's tests once, single-lane, with an event log: the
   set E_k per test. A VCD's (time, signal) changes are an approximation
   good enough to start.
2. For the intended W and a candidate grouping, compute ρ_S, ρ_T and f.
3. Feed them, with the other measured inputs of §7, to the speedup model and
   publish the predicted speedup next to the baselines.
4. Group lanes to minimise them: same clock period and phase, same harness
   module, same stimulus family (the seeds of one test).

Phase 2 builds the batched runner against those numbers. If the report says
a design gives little, that is a result the epic wants before the build, not
after.

## 5. The testbench interface

### 5.1 The contract

- **Input: a manifest.** One entry per test: a name; the elaboration key, or
  the design to take it from; plus arguments; a seed; a simulated-time
  limit; the directory its files resolve against; for cocotb, the module and
  test function.
- **A lane is one test and stands for one process.** §2 lists what it owns.
- **Output: one record per test**, in manifest order: status (passed,
  failed, timeout, error, stopped), the simulated time it ended at, its exit
  code, where its log and dump are. The batch's exit status is non-zero if
  any lane's is. The record's format belongs to the results layer, which is
  shared with capsaicin where they overlap, and is not designed here.
- **Two modes, one answer.** `batch` and the single-test run take the same
  manifest entry and must agree (§5.5).

### 5.2 Verilog and SystemVerilog testbenches

A Verilog testbench is part of the design being simulated, so it is handled
by the engine like the rest of it: in lane layout, mask-partitioned, under
§3 and §4.

- **The harness is the batch's top.** The common shape is one testbench
  module that instantiates the design under test and selects the test with a
  plus argument (`+TEST=reset_sequence`), the shape UVM's `+UVM_TESTNAME`
  made standard. All of a harness's tests share one elaboration key and
  batch together. Testbenches that are different modules go in different
  batches.
- **Discovery is explicit.** Verilog has no reflection, so the manifest
  names the tests: a test list file, or a `+TEST=` value per entry. The front
  end checks that each named top exists.
- **Uniform harnesses co-schedule.** A harness whose reset and boot are the
  same for every test, with the test's vectors read from a file, is one
  process group through the shared prefix and splits only where the tests
  differ. That is a cost, never a semantic difference: a lane's harness is
  logically its own.
- **Hierarchical references** into the design are lane-scoped reads and
  writes of the target's slices.
- **Testbench side of the cost model.** A heavy reference model written in
  Verilog is evaluated once per lane where the lanes diverge; it lands in b
  (§7). A reference model shared in lane layout where the lanes agree is
  sliced like the design.

### 5.3 cocotb testbenches

cocotb moves the testbench out of the simulator into Python, and that changes
the interface. The facts, from the cocotb documentation [S32]:

- Tests are functions decorated `@cocotb.test` in the modules named by
  `COCOTB_TEST_MODULES`; they are selected by `COCOTB_TEST_FILTER`, a regular
  expression, or by `COCOTB_TESTCASE`, an exact list (`TESTCASE` is a
  deprecated alias).
- `COCOTB_LIST_TESTS` lists the tests in their running order without running
  them; `COCOTB_RANDOM_SEED` seeds Python's `random` for each test.
- One `RegressionManager` runs the tests one after the other in one simulator
  process, and `start_regression()` must be called exactly once. So a test
  begins from the state the previous test left.

**Discovery.** `COCOTB_LIST_TESTS` gives the test names; the manifest gets
one entry per test, or per test and seed. cocotb tests already share one
compiled design (`COCOTB_TOPLEVEL`), so all of a test module's tests have
one elaboration key.

**The lane context.** Every call cocotb makes into the simulator goes through
iapyx's implementation of the VPI surface (#22). The host keeps a *current
lane* for the running coroutine and applies it to every value read, value
write and callback registration. Handles are the same objects for every
lane; the context selects the lane's slices. A trigger registered by lane k
fires when lane k's slices meet it, and the coroutine resumes with lane k
current. The engine callbacks cocotb schedules from (value change, timed,
read-write, read-only, next step) are registered per lane.

**What runs unchanged:** test modules, the handle API, triggers, logging,
assertions and results, as long as each lane has its own Python view.

**What needs a change in cocotb.** Lanes run concurrently and cocotb runs
tests in sequence, so the live path needs:

1. **A concurrent regression loop.** A documented way to start the
   discovered tests as concurrent coroutines instead of a sequence. This is
   an upstream proposal. Until cocotb has it, the host supplies the loop
   pinned to one cocotb version, built from `discover_tests()`,
   `add_filters()` and the `Test` objects in place of `start_regression()`.
2. **Per-lane seeds.** cocotb seeds the global `random` module once per
   test; concurrent lanes need one state each. The host saves and restores
   the state at every lane switch, so no test changes.
3. **Per-lane module state.** Tests of one module share its globals. The
   host imports the module once per lane under a lane-qualified name, so
   module-level scoreboards and lists are per lane.

A test the host cannot isolate (it changes process-wide state: the
environment, signal handlers, files outside its directory) runs alone: one
process, one lane, which is what it does today.

**Python time is serial.** One interpreter runs one lane's Python at a time,
where the reference arrangement runs N interpreters on P cores. Batching
removes none of it. The runner therefore shards a cocotb regression into
processes, each with its own interpreter and its own lane groups, and the
model carries the process count π (§7). Reducing Python time itself is the
subject of #23 and #24. Subinterpreters with independent locks may replace
the processes later; they are not assumed.

**Recorded lanes: no cocotb change.** For a testbench that does not react to
the design (it drives inputs on a timer or a clock and checks outputs
afterwards), the sequence of input changes at the design's boundary is data
independent of the design's responses. Record it once per test and the lane
needs no Python: the host replays the recorded primary-input changes into
the lane's slices and the batch runs as Verilog-level lanes. Replay is exact
only for such open-loop testbenches; a reactive one's later inputs depend on
responses the replay cannot consult. The trace is keyed by test, testbench
source and seed, not by the design, so a recorded suite can be replayed
against a revised design. The trace format belongs to the results layer
(§5.1).

**Shared prefix as an extension.** Vogls runs its setup once and forks the
simulation at a point of interest [S31]. In lane terms a group may start
from a snapshot instead of time zero, provided the snapshot is a state a
single-lane run reaches at that time. Lanes admitted together already share
their prefix by lockstep (§4.2); a snapshot helps a suite whose tests boot
the same way but run too long for one word. Extension, not first version.

### 5.4 Refused in batch mode

The runner rejects, naming the lane and the construct:

- `$stop` and anything interactive: batch mode is not a debugger session.
  The lane runs alone if it needs one.
- A test whose elaboration key differs from the batch's: it is refused for
  that batch and reported as belonging to another.
- A test the host cannot isolate (§5.3).

A rejected entry is reported with the batch's results; the other lanes run.

### 5.5 The equivalence test

For every lane, compare the batch with the single-test run on output text,
dump, end time and exit status, and repeat for several W and thread counts.
This is part of the differential harness, which also compares both against
Icarus Verilog and Verilator as the repository's rules require. It runs on
the design corpus (#9) and on every regression benchmark, and the single-test
run of a failed lane (§2) is its continuous form.

## 6. Memory per lane

Let S be the number of bits of four-state state in the static hierarchy:
nets, variables and array elements, at their declared widths.

- **Sliced and strided state** costs two bits per value bit per lane (two
  planes), plus a strength plane for nets that need strengths. Packed wastes
  nothing; strided pads to the lane width (a 5-bit vector in an 8-bit lane).
- **Arrays** cost the same bits per lane, stored whole.
- **Dynamic state** costs what it costs in a single run, per lane.
- **Events** cost what they cost in a single run, plus W/8 bytes of mask per
  pending entry per word.
- **Traces** cost what they cost in a single run, per lane, which is why
  dumping is selective: a lane's trace is kept in a ring and written only if
  the lane fails.

Per lane, the state is about S/4 bytes: 2.5 MB for a design with 10 Mbit of
state, 25 MB for 100 Mbit. A 1 MB memory is 8 Mbit, so 2 MB per lane.

| State in the design | 64 lanes | 512 lanes | 4096 lanes |
|---|---|---|---|
| 10 Mbit | 0.16 GB | 1.3 GB | 10 GB |
| 100 Mbit | 1.6 GB | 13 GB | 100 GB |

Memory is linear in lanes and stepwise at word boundaries: the 65th lane
costs a whole word per plane. It bounds the lane count at
N ≤ RAM ÷ (S/4 bytes): a design with large memories takes fewer lanes per
job.

## 7. Speedup model

### 7.1 Inputs

Per test, in time units; all measured, none assumed, once #26's baselines
and a single-lane profile exist:

| Symbol | Meaning | Measured by |
|---|---|---|
| N | tests in the regression | the manifest |
| P, π | cores; processes hosting Python (π ≤ P; π = P when the runner shards one process per core) | the runner |
| t_start | per-process start-up and elaboration, reference arrangement | #26 |
| t_ref | reference simulator time per test | #26 |
| t_py | Python time per test (0 for a Verilog testbench) | #23 |
| β | slowdown of one lone process when all P cores are busy | #26 |
| a_c | iapyx single-lane time in sliceable work of class c: 1-bit and bitwise logic; vector arithmetic | kernel counters |
| b | iapyx single-lane time that slicing cannot touch: divergent process groups, array gathers, I/O, dumps | kernel counters |
| G_c | slicing gain of class c: lanes served per unit of single-lane work | #19's op counts |
| ρ | divergence ratio for the schedule in use: ρ_S event-driven, ρ_T ÷ (d·r) oblivious | the lane-affinity report |
| d | single-lane density: fraction of gates evaluated at an active slot | the lane-affinity report |
| r | event-driven cost per gate ÷ compiled cost per gate | #18's prototype |
| T_compile | one compile per elaboration key | the front end |

G for 1-bit and bitwise logic is W. G for arithmetic is about 10 for a
32-bit add on 512-bit registers by the counts in §3.2 (ten register
operations per 16 lanes, against about six operations per lane one at a
time), about 5 on 256-bit registers, and roughly double on the no-unknown
fast path.

### 7.2 The model

Reference arrangement, all cores busy:

```
T_ref   = (N/P) · β · (t_start + t_ref + t_py)
```

Batch, P threads each running lane groups one after another:

```
T_batch = T_compile + (N/P) · ( Σ_c a_c·ρ_c/G_c + b ) + N · t_py/π
S       = T_ref ÷ T_batch
```

With ε = t_ref ÷ (Σ_c a_c + b), the ratio of the reference simulator to
iapyx's single-lane kernel, and T_compile amortised over N:

```
S = β·(t_start + ε·(Σ a_c + b) + t_py) ÷ ( Σ_c a_c·ρ_c/G_c + b + P·t_py/π )
```

Three things follow directly:

- **Each class is bounded by its own gain.** Logic can reach W ÷ ρ;
  arithmetic about 10 ÷ ρ on 512-bit registers, whatever W is.
- **Event-driven saturates with f, not W.** With ρ_S ≈ f + (1 − f)·W, the
  term a·ρ_S/W tends to a·(1 − f) as W grows.
- **b and Python do not shrink with W.** They are paid once per lane
  whatever the width. Python is paid P/π times over unless the runner shards.

### 7.3 Assumptions

1. Lanes are independent tests with one elaboration key (§2).
2. Each test's single-lane profile is near the mean. The model ignores the
   makespan tail; sorting by duration (§4.2) is what keeps it small.
3. ρ, d and f are the lane-affinity report's values for the grouping the
   runner uses.
4. Lanes in one group have one clock. Different periods raise ρ_T towards W.
5. β ≥ 1: a lone process is not slower than a busy one. It favours the batch
   and must be measured, not assumed.
6. The reference is the one the benchmark names. ε is 10 against Icarus
   Verilog on an RTL run if the README's target is met; against Verilator
   expect ε near 1, and the batch must carry the whole factor.
7. T_compile is paid once per elaboration key and is small ("start simulating
   in seconds"); for a short regression it is divided by few tests.

### 7.4 What 100× requires

The README's target is 100× on a batched regression. With ε = 10,
t_start = 0.1 and β = 1.2 (all assumed), the numerator is 12.1, so the
per-lane cost must be at most 0.12 in units of iapyx's single-lane time:

```
Σ_c a_c·ρ_c/G_c  +  b  +  P·t_py/π  ≤  0.12
```

Every term has to be small at once.

### 7.5 Worked examples

Assumed inputs, in units of iapyx's single-lane kernel time per test = 1:
ε = 10, t_start = 0.1, β = 1.2, T_compile amortised, P = π, a Verilog
testbench unless stated. They are arithmetic on the model, not predictions.

**A. Timed gate-level netlist, event-driven, AVX-512.** a = 0.95, b = 0.05,
W = 512.

| | f | ρ_S | Per-lane cost | S |
|---|---|---|---|---|
| A1 | 0.5 | 257 | 0.95·257/512 + 0.05 = 0.53 | 23 |
| A2 | 0.9 | 52 | 0.15 | 83 |
| A3 | 0.99 | 6.1 | 0.061 | 198 |
| D | 0.9 | 27 | 0.15 | 82 |

D is A2 on AVX2 (W = 256).

**B. RTL, oblivious sweep, AVX-512.** b = 0.05, ρ_T = 1.5, d = 0.1, r = 2
(so ρ_T ÷ (d·r) = 7.5), G_logic = 512, G_arith = 10.

| | a_logic | a_arith | Per-lane cost | S |
|---|---|---|---|---|
| B1, little arithmetic | 0.85 | 0.10 | 7.5·(0.85/512 + 0.10/10) + 0.05 = 0.14 | 88 |
| B2, datapath-heavy | 0.50 | 0.45 | 7.5·(0.50/512 + 0.45/10) + 0.05 = 0.39 | 31 |
| C, B1 with cocotb, t_py = 0.5 | 0.85 | 0.10 | 0.14 + 0.5 = 0.64 | 20 |

Reading the tables:

- A1–A3: in event-driven mode the lane-invariant share decides everything,
  and D shows the word width does not: at f = 0.9, AVX2 and AVX-512 give the
  same speedup.
- B1 against B2: vector arithmetic's low gain caps a datapath-heavy RTL
  regression near 30×, where a design of mostly control logic is near 90×.
- C: half a unit of Python per test caps the same batch at 20×. Sharding and
  the work in #24 are what move it.
- On these inputs only the netlist with a lane-invariant share of 0.99
  passes 100×, and only a design of mostly control logic under the sweep
  approaches it. That is the honest content of the target: it is reachable,
  and only for regressions whose profile the lane-affinity report confirms.

### 7.6 How the inputs get measured

Before Phase 2 builds the runner, #26's protocol produces t_start, t_ref and
β for the reference arrangements; the single-lane engine produces a_c, b and
d from kernel counters; the lane-affinity report produces ρ_S, ρ_T and f;
#19's benchmarks produce G_c; #18's prototype produces r. The model then
predicts S for each regression benchmark, and the prediction is published
next to the measured batch, with the design, hardware, thread count,
reference version and reproducing command the repository's rules require.

## 8. Literature

Speedups quoted here are the authors' reports, as stated in the abstracts
read (the [sources register](sources.md) records what was read of each
paper). They were obtained under each paper's own conditions and are not
comparable with the README's targets.

### 8.1 Bit-parallel and data-parallel simulation on processors

Bryant's COSMOS results are the direct ancestor of this note [S1], with the
switch-level model surveyed in [S2]. *Data-parallel simulation* simulates a
circuit "over a number of test sequences simultaneously"; Bryant credits it
with less synchronisation and communication overhead than other parallel
simulations and with allowing higher parallelism. Two implementations: one
exploiting the bit parallelism of machine words on a conventional machine,
20–30 times faster than sequential simulation on the same machine (per its
abstract); one on a 32,768-processor SIMD machine with a test per processor.

HSS compiled a gate-level circuit to machine code and simulated "16 or 32
test patterns in parallel", one bit per pattern [S3]. Its authors' estimate
was 240 million gate simulations per second in two-valued simulation on an
IBM 3081/K, and "for 3-valued simulation, divide by 2.9": the unknown value
has always been the expensive part.

The idea is older than both: Armstrong's 1972 paper expects his deductive
method to be faster than the "parallel" fault simulators of the day, at the
price of far more memory [S6]. A 2026 tutorial [S4] builds a bit-parallel
simulator on 64-bit and 128/256/512-bit SIMD registers with bit-sliced
arithmetic and population counts, for exhaustive input assignment. Kai et
al. vectorise the netlist's own evaluation on a SIMD processor [S5]:
structural parallelism, the axis §8.4 returns to.

*What this note takes:* lanes are Bryant's test sequences and HSS's test
patterns. The full gain is on 1-bit logic; the four-state rule has a
measurable price; memory per lane is small compared with the alternatives.

### 8.2 Many nearly identical machines: fault simulation

Fault simulation faced the same problem, many copies of one machine that
differ slightly, and solved it without bit parallelism. The deductive method
simulates the good machine once and derives each fault's effects as lists
[S6]. The concurrent method observes that a fault-free network and its
faulty variants produce activity sequences that are "often identical,
normally almost identical", and runs them together [S7]. Eichelberger's
ternary algebra introduced the unknown value to logic simulation, for hazard
detection [S8].

*What this note takes:* the lane-masked event queue (§3.3) is the same idea
in bit-parallel form: lanes share every evaluation, and the mask records
where they differ. Armstrong's memory remark is why this note prefers bits
to lists: a lane costs one bit per plane, a list entry costs a record.

### 8.3 Compiled, levelised and oblivious evaluation

LECSIM combined levelised compiled code with event-driven scheduling and
measured the ratio this note uses as its crossover [S9]. Ravel extended
compiled code to assigned delays with a waveform algebra [S10]. Zhang, Ren
and Khailany demonstrated an "oblivious two-value cycle gate-level simulator"
built from a machine-learning framework's APIs, reporting a speedup above
20× for it [S11]. The Yorktown Simulation Engine brought hardware parallelism
to gate-level simulation before any of these [S12].

*What this note takes:* compiled evaluation is cheaper per gate, and batching
raises the density at which it wins (§4.3).

### 8.4 Parallel discrete event simulation

The conservative and optimistic synchronisation protocols partition one
simulation across processors and pay in messages or in rollback: Chandy and
Misra's deadlock-avoiding distributed simulation [S13], Jefferson's Time Warp
with antimessages [S14], Fujimoto's survey [S15]. For logic: Soule and Gupta
classified Chandy–Misra's deadlocks by circuit structure to avoid them [S16];
Chung and Chung developed a global-clock schedule, a hybrid of it with
Chandy–Misra, and a lookahead variant for the Connection Machine, all three
ahead of Time Warp in their experiments [S17]; Seth et al. found that on an
SIMD machine each method of reducing message traffic slowed the simulation
down, the decision about which messages to send costing more than the
messages it saved [S18]; Avril and Tropper
clustered Time Warp and traded checkpoint memory against speed [S19].
Fujimoto's survey records that vectorisation on supercomputers gave
single-run discrete event simulation little benefit. Kim et al. partition one
run in time instead [S20].

*What this note takes:* lanes need none of these protocols, because tests are
independent; what they need is the lockstep within a word, which is the
global-clock schedule's discipline. Seth et al.'s result is what the model
predicts for structural parallelism on one simulation: little work per
synchronisation. Time-parallel partition of one run is the alternative this
note does not take: it needs the boundary state, by speculation and rollback
or by iteration, where lanes are parallel from time zero.

### 8.5 GPU gate-level and batch-stimulus simulation

Chatterjee, DeOrio and Bertacco mapped event-driven gate-level simulation
onto GPUs with netlist partitioning, reporting a 13× average speedup over
commercial event-driven simulators [S21], extended in a journal paper [S22].
GATSPI runs delay-aware gate-level simulation with SDF conditional delays on
GPUs for power estimation [S23]. Fang et al. accelerate four-value,
timing-aware gate-level simulation with waveform-based GPU parallelism [S24],
the closest of these to the gate-level-with-timing goal.

Batch stimulus is where the GPU results grow: RTLflow transpiles RTL into
CUDA kernels that each simulate a partition across multiple stimuli at once
and reports 40× against an 80-thread CPU baseline on NVDLA with 65,536
stimuli on one A6000 [S25]. Gavier et al. report throughput three orders of
magnitude above Verilator's with circuits compiled to neural-network
operations [S30]. On the divergence problem itself, GEM maps RTL to a
virtual VLIW architecture to avoid thread divergence under SIMT [S26].
BatchSim batches cycles, not stimuli, to give a CPU's threads enough work
[S27]. Sen et al. ran cycle-based simulation of AND-inverter graphs on GPUs
[S28]. GSIM speeds up single-stimulus RTL simulation on a CPU [S29], the
arrangement a batch is compared with. Vogls runs setup once and forks at a
point of interest, for suites of short runs with small input variants [S31].

*What this note takes:* data parallelism across stimuli is the axis that
scales on GPUs as on CPUs, for the reason Bryant gave: least synchronisation.
A GPU thread is a lane and a warp a lane group; strided values live in the
threads' registers and packed ones span a warp's 32 threads. The invariants
of §3 carry over unchanged. Whether to build it is the Phase 2 GPU study's
question; the lane model does not pre-empt it.

## 9. Decisions and open questions

### Decisions

| # | Decision | Where |
|---|---|---|
| D1 | A batch is one elaborated design in W lanes. The batcher has no notion of a testbench. | §2 |
| D2 | Tests share a compiled design exactly when their elaboration keys match. | §2 |
| D3 | Equivalence with the single-test run is the contract; a failed lane is re-run alone before its failure is reported. | §1, §2 |
| D4 | Each lane owns its plus arguments, random state, files, log, dump, finish and status. | §2 |
| D5 | Packed layout for 1-bit and narrow values, strided for wider vectors; arrays and dynamic state per lane. | §3.2 |
| D6 | Events carry lane masks; writes are masked; inertial delay, nonblocking updates and force are per lane. | §3.3 |
| D7 | Processes run by mask-partitioned groups with reconvergence and a scalar fallback for singletons. | §4.1 |
| D8 | Lane groups share time and are admitted whole; groups are independent across threads. | §4.2 |
| D9 | Both evaluation schedules, chosen per cone and per slot; a result never depends on which ran. | §4.3 |
| D10 | ρ_S, ρ_T and f are the divergence metrics; the lane-affinity report gates the build. | §4.4 |
| D11 | The manifest is the interface. A Verilog harness is the batch top; cocotb tests are lanes through a current-lane context, a concurrent regression loop and per-lane isolation; open-loop tests may run as recorded lanes. | §5 |
| D12 | The speedup model has per-class gains; arithmetic and Python are its limits. | §7 |

### Open questions, each with a recommendation

| # | Question | Recommendation |
|---|---|---|
| Q1 | The width at which strided beats packed. | Measure in #19's prototype; until then, packed up to 4 bits. |
| Q2 | Arrays with uniform access across lanes (a shared instruction memory, say). | Per-lane copies first; add a sliced layout for arrays the profile shows uniformly accessed. |
| Q3 | Concurrent cocotb tests: upstream or shim. | Propose upstream first, with the lane context as the reference host; keep the version-pinned loop until it lands. |
| Q4 | Lanes with different SDF corners, by making delays per-lane vectors. | Defer. Per-lane delays turn shared signal divergence into time divergence; measure whether multi-corner regressions want it. |
| Q5 | Python parallelism: processes or subinterpreters. | Processes, one interpreter per shard; revisit with independent-lock subinterpreters. |
| Q6 | A trace format that indexes lanes. | Results layer, shared with capsaicin: check there before designing one. |
| Q7 | The density fraction at which a group switches schedules. | Start at the LECSIM ratio; tune from #18's prototype and #26's baselines. |
| Q8 | Starting a group from a shared snapshot. | Extension after lanes, with the snapshot taken from a single-lane run at that time. |

### Not decided here

The GPU target, the kernel's plane encoding and the VPI surface are owned by
the GPU study, the kernel note (#18) and #22. This note states what each must
preserve: the invariants of §3.4.
