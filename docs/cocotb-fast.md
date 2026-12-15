# Fewer crossings without changing benches

A design note for epic #21. cocotb drives a simulator from Python, and a
bench that crosses between the two on every clock edge can spend more time
crossing than simulating. This note proposes four mechanisms that cut the
cost of the interface without editing a single bench:

1. clock generation inside the simulator;
2. batched value reads and writes;
3. callback coalescing;
4. a fast path for common trigger patterns.

For each one it lists the cocotb behaviour that must be preserved and the
test that pins it, and says whether iapyx can build it alone or needs an
upstream proposal to cocotb.

The note makes no performance claim. Every number here is a **count** of
interface calls, derived by reading cocotb 2.1.0 (see
[Provenance](#provenance)). A test checks that the tables add up, and the
counting harness of §4 re-derives the counts once iapyx has a VPI layer.
How much wall time a crossing costs is measured by the profile (#23); how
much each mechanism saves is measured in epic #21's build phase, with its
design, hardware, thread count, reference versions and command.

Companion documents: `docs/vpi.md` (#22) lists the VPI surface cocotb
needs; `docs/cocotb-profile.md` (#23) measures where bench time goes; the
specification from #20 records how the reference simulators order events
at one simulation time.

## 1. What counts as a crossing

A **crossing** is one call across the boundary between cocotb and the
simulator. There are two directions, and they cost different things.

- **Calls in**: VPI routines that cocotb's C++ layer calls on iapyx, such
  as registering a callback or reading a value. They are synchronous, and
  their cost is iapyx's own: finding the object, doing the work, formatting
  the answer.
- **Callbacks out**: iapyx calling the callback function cocotb registered.
  Each one re-enters Python through cocotb's C++: take the interpreter
  lock, make one Python call, let the trigger react, run cocotb's event
  loop until the awaiting task has moved on. iapyx does little work here;
  cocotb's Python does a lot.

The two are counted separately, and a third column counts the callbacks
that actually reach Python, because cocotb filters some of them in C++
without telling Python (§2).

An **unchanged bench** here means the Python module is byte-identical.
Two things around it may differ, as they already do between simulators
today: the environment the runner sets (cocotb's own runner sets different
variables for different simulators, §2), and orderings that cocotb does
not define. What may not differ is anything cocotb's timing model
promises: at which phase of a time step each trigger returns and what
values are visible there.

## 2. What cocotb does today

The layers are: the bench (Python) → `cocotb.simulator` (a C extension) →
GPI (cocotb's C++ layer, one implementation per interface) → VPI (the
simulator). Every row of Table 1 is one bench operation and the VPI
traffic it causes in cocotb 2.1.0.

| Bench operation | Calls into the simulator | Callbacks out of it | Reaching Python |
|---|---|---|---|
| `await Timer(d)` | 1 `vpi_register_cb` (`cbAfterDelay`) | 1 | 1 |
| cancel a pending trigger (`Task.cancel()`, a timeout) | 1 `vpi_remove_cb` | 0 | 0 |
| `await sig.rising_edge`, one waiter, one clock period | 1 register, 2 `vpi_get_value`, 1 remove | 2 | 1 |
| `await ReadOnly()`, `ReadWrite()` or `NextTimeStep()` | 1 register | 1 | 1 |
| read `sig.value` | 1 `vpi_get_value` | 0 | 0 |
| deposit `sig.value = v`, default mode, per flush | 1 register (`cbReadWriteSynch`), shared by every deposit since the last flush; 1 `vpi_put_value` per handle | 1 | 1 |
| deposit, trusted mode | 1 `vpi_put_value` per handle | 0 | 0 |
| `sig.set(Immediate(v))` | 1 `vpi_put_value` | 0 or more | 0 or more |
| `Clock`, Python implementation, per period | 6 | 4 | 4 |
| `Clock`, C++ implementation, per period | 4 | 2 | 0 |
| first access to `dut.sig` | 1 `vpi_handle_by_name`, then about a dozen property reads | 0 | 0 |

Table 1: interface traffic per bench operation, cocotb 2.1.0.

What lies behind the rows:

- **Triggers are re-armed for every await.** A `Timer` registers a fresh
  `cbAfterDelay` each time it is awaited. An edge trigger registers
  `cbValueChange`, and cocotb's GPI layer reads the signal value on *every*
  firing to decide whether the edge matches: a `RisingEdge` waiter on a
  clock is called on both edges, reads the value twice per period, passes
  once, and then removes the callback. The firing that does not match never
  reaches Python.
- **One trigger object, one registration.** `sig.rising_edge` is the same
  object every time, so many tasks awaiting it share one callback and are
  resumed together in one event-loop drain. cocotb already coalesces this
  case; iapyx must not break it.
- **Deposits are coalesced by cocotb.** In the default mode a deposit is
  queued in Python, keyed by handle, so only the last write to a handle
  before a flush reaches the simulator. The first deposit after a flush
  arms one `cbReadWriteSynch`; at the settle phase cocotb makes one
  `vpi_put_value` per handle from inside that one callback. A time step
  can hold more than one flush, since a write at the settle phase starts
  another evaluation cycle.
- **Trusted mode.** With `COCOTB_TRUST_INERTIAL_WRITES` defined, deposits
  go straight to the simulator as inertial writes with zero delay, the
  ReadWrite callback disappears, and `Clock` picks its C++ implementation,
  which toggles the signal and re-arms a timer without entering Python.
  cocotb's own runner sets the variable for Verilator (and for GHDL and
  NVC) and leaves it unset for Icarus. So the two references already run
  the same bench in different modes.
- **Handles are discovered once.** The first `dut.sig` costs a name lookup
  and about a dozen property reads; cocotb caches the handle afterwards.

Three properties of the simulator are assumptions cocotb's VPI layer makes,
and iapyx has to meet them:

- `cbAfterDelay`, `cbReadWriteSynch`, `cbReadOnlySynch` and
  `cbNextSimTime` are consumed when delivered. cocotb frees its callback
  object after delivering one, so a second delivery would call into freed
  memory.
- `cbValueChange` stays registered until removed. cocotb removes it after
  the first matching edge and leaves it alone after a non-matching one.
- A write made inside a callback may cause value-change callbacks at once
  or only after the callback returns. cocotb's layer queues the first
  kind, so iapyx may choose; §4.3 picks the second.

cocotb's timing model fixes where in a time step each trigger returns,
and that is the behaviour every mechanism below has to preserve:

- `Timer` and `NextTimeStep` return at the beginning of a time step,
  before any HDL has run or any value has changed in it.
- `RisingEdge`, `FallingEdge` and `ValueChange` return when the signal has
  changed but before any HDL reacting to the change has run, so
  downstream signals still hold their old values.
- `ReadWrite` returns at the end of an evaluation cycle, when values have
  settled. A write there starts another evaluation cycle, followed by
  another settle phase.
- `ReadOnly` returns once, at the end of the time step. cocotb refuses
  writes from it before the simulator is called.

## 3. Crossings per clock period

The loop below is the shape of most benches: a clock, and a task that
waits for its rising edge, drives one signal and reads one.

```python
clock = Clock(dut.clk, 10, "ns")
clock.start()

for _ in range(n):
    await RisingEdge(dut.clk)
    dut.en.value = 1
    count = dut.count.value
```

Tables 2a to 2c count one period of that loop, from Table 1.

| Part of one period | VPI calls in | Callbacks out | Into Python |
|---|---|---|---|
| Clock, Python implementation | 6 | 4 | 4 |
| Loop task: edge, deposit, read | 7 | 3 | 2 |
| Total per period | 13 | 7 | 6 |

Table 2a: default mode, which is what the Icarus runner gives.

| Part of one period | VPI calls in | Callbacks out | Into Python |
|---|---|---|---|
| Clock, C++ implementation | 4 | 2 | 0 |
| Loop task: edge, deposit, read | 6 | 2 | 1 |
| Total per period | 10 | 4 | 1 |

Table 2b: `COCOTB_TRUST_INERTIAL_WRITES` defined, which is what the
Verilator runner gives by default.

| Part of one period | VPI calls in | Callbacks out | Into Python |
|---|---|---|---|
| Clock, native to the simulator | 0 | 0 | 0 |
| Loop task: edge, deposit, read | 3 | 1 | 1 |
| Total per period | 3 | 1 | 1 |

Table 2c: trusted mode plus the upstream proposals of §5 that touch this
loop, U1 and U2.

Three things follow from the counts, before any time is measured:

- In default mode the Python clock alone costs more crossings than the
  bench's own task, and every one of its four callbacks reaches Python.
- One environment variable removes five of the six Python entries per
  period and needs no change to the bench or to cocotb (§4.1, §4.2). It
  does need iapyx's inertial writes to behave as cocotb trusts them to.
- The floor for this loop is one Python entry per period, and that entry
  is the bench's own coroutine. Everything above the floor is either
  iapyx's to remove or needs cocotb's help.

## 4. Mechanisms

Each mechanism has a design, the cocotb behaviour it preserves, and the
test that pins that behaviour. The tests share one shape: the bench is run
unchanged on Icarus Verilog, on Verilator and on iapyx, and the result
comparator (#10) compares the waveform of the design, the record the bench
itself prints, the test status and the exit status. Where the two
references disagree, the standard decides and the disagreement is
recorded. A counting harness in iapyx's VPI layer writes one line per
crossing, so a test can assert the counts of §2 and §3 and notice when a
new cocotb release changes them.

### 4.1 Clock generation inside the simulator

#### Design

cocotb's `Clock` already comes in two implementations, and iapyx can make
both cheap; a third that lives in the kernel needs cocotb's help.

- **Serve the Python clock.** It is a coroutine that deposits a value and
  awaits a `Timer` twice per period. Its traffic is fixed by cocotb at
  6 calls and 4 Python entries per period; iapyx can only make each one
  cheap (§4.3, §4.4).
- **Select the C++ clock.** With `COCOTB_TRUST_INERTIAL_WRITES` defined,
  the same `Clock(...)` call picks cocotb's C++ implementation: a timer
  callback in cocotb's layer deposits the next value and re-arms itself,
  and nothing reaches Python. iapyx's runner can set the variable for the
  bench. The condition is that iapyx's inertial writes behave exactly as
  cocotb trusts them to (§4.2).
- **A native clock.** In the kernel, a clock is a periodic update event on
  an ordinary signal, so everything downstream of an edge, the value
  callbacks, the HDL processes and the waveform, sees what a deposit would
  have produced, and no crossing is made per period. cocotb has no way to
  ask a simulator for this today; it is upstream proposal U1 in §5.

#### Preserved behaviour

1. `start(start_high=True)` deposits 1 at the start time; the first
   opposite edge comes `period_high` later, and edges then alternate with
   the two half periods. `start_high=False` deposits 0 and waits the low
   time first.
2. An edge is an inertial deposit by default; `set_action=Immediate` and
   `set_action=Force` keep their own meanings (§4.2).
3. An edge is a normal signal change: edge triggers return in the
   values-change phase of the edge's time step with downstream values
   still old, HDL clocked by the edge runs in that time step, and the
   waveform shows the toggle at the edge time.
4. `stop()` removes the pending toggle at once. No further edge comes,
   the signal keeps its value, and edge triggers on the signal stay
   armed.
5. `start()` after `stop()` begins again from the start value at that
   time.
6. `Clock.cycles(n)` returns after the same n edges whichever
   implementation drives the clock.
7. `period` and `period_high` are exact multiples of the precision and
   `period_high` is below `period`. cocotb checks this before calling the
   simulator, so the simulator only ever sees whole steps.

#### Test

- **Shape.** A monitor records the time of every change of the clock. The
  bench runs both `start_high` values, a symmetric and an asymmetric duty
  cycle, and a `stop()` in the middle of the high phase followed by
  `start()`. The record must equal the expected edge times and must be
  identical on all three simulators.
- **Visibility.** A flip-flop clocked by the generated clock. At
  `RisingEdge(dut.clk)` the bench asserts the output still holds its old
  value; at `ReadOnly()` it asserts the new one.
- **Coincidence.** A `Timer` that expires at an edge time. The bench
  records which coroutine ran first. iapyx must match both references
  where they agree; a disagreement between them is recorded.
- **Modes.** Every bench above runs with the Python clock and with the C++
  clock, on all three simulators, and each mode is compared with the same
  mode on the references. The two implementations apply an edge at
  different points of a time step, the Python one at its settle phase and
  the C++ one when its timer callback returns, so a design event that
  falls on an edge time can see different clock values across modes. A
  cross-mode comparison is not required to match.
- **Counts.** With the counting harness on, one period of the loop in §3
  shows 6, 4, 4 with the Python clock and 4, 2, 0 with the C++ clock.
- **Measurement.** An A/B run per mode under the #23 protocol, published
  with its method, belongs to the build phase.

### 4.2 Batched value reads and writes

#### Design

- **Writes, default mode.** cocotb hands iapyx every deposit of a settle
  phase inside one callback. iapyx turns each `vpi_put_value` into an
  update event and evaluates nothing until the callback returns, so the
  design sees the whole batch together. Nothing has to be built beyond
  the dispatch rules of §4.3.
- **Writes, trusted mode.** `vpi_put_value` with `vpiInertialDelay` and
  zero delay schedules an update at the current time and returns; nothing
  is applied inside the call. One environment variable, set by iapyx's
  runner, removes the register, the callback and the Python entry of the
  flush from every time step in which the bench writes.
- **Reads.** Every read is `vpi_get_value` with `vpiBinStrVal`. iapyx
  keeps the binary-string form of each signal's value up to date when the
  value changes, so a read hands back a pointer and does no work; a
  scalar returns one of four constant strings. The Python-side cost of
  building a `Logic` or `LogicArray` from the string is cocotb's.
- **Bulk transfer.** Reading or writing many handles in one call, with a
  packed two-bit buffer for vectors, would cut Python calls for buses and
  memories. cocotb has no such call; it is upstream proposal U3 in §5.

#### Preserved behaviour

1. Values cross as binary strings of `0`, `1`, `x` and `z`, most
   significant bit first, of length `vpiSize`; integers, reals and strings
   cross in their own formats.
2. A read returns the value as of the current phase: the changed signal's
   new value and old downstream values in the values-change phase, final
   values in the settle and read-only phases.
3. A deposit in default mode is invisible to reads until the settle phase
   that flushes it, is visible from then on in the same time step, and
   reaches the simulator once per handle per flush, the last write before
   the flush winning.
4. A deposit in trusted mode behaves as cocotb's inertial-write benches
   pin down:
   - it does not take effect inside the call, so an edge trigger
     registered right after it still catches the update;
   - the written value reads back in the settle phase;
   - a flip-flop clocked by an edge earlier in the time step does not
     sample a deposit made at that edge;
   - a deposit made in the settle phase is visible in the read-only phase
     of the same time step, even when no other write was pending.
5. `Immediate` is readable back right after the call. `Force` and
   `Release` take effect at once. Which of several competing writers wins
   is undefined by cocotb, but the order iapyx picks is recorded.
6. A bulk call, if it comes, applies every element in the same phase, as
   several deposits in one time step do today.

For behaviour 4, iapyx needs one rule in the kernel: when a signal
changes, first schedule the HDL processes sensitive to it, then deliver
the value-change callbacks. Anything a callback deposits is then queued
behind those processes and is not sampled in the cycle the change
started. The references disagree here: cocotb's benches record that, in
trusted mode, Icarus Verilog lets the flip-flop see the write in the same
cycle and Verilator does not, and cocotb's runner leaves the mode off for
Icarus. The standard leaves the order of active events to the simulator
(IEEE 1800-2017, Clause 4), so iapyx follows the order cocotb's timing
model describes and records the disagreement.

#### Test

- **Visibility matrix.** One bench deposits at each phase, the beginning
  of a time step, an edge, the settle phase, and the read-only phase
  (which cocotb refuses before the simulator is called), and reads back
  at every later phase in the same time step. Run in both modes on all
  three simulators.
- **Last write wins.** Several deposits to one handle in a time step; the
  counting harness shows one `vpi_put_value` for it.
- **Trusted-mode behaviours.** One bench for each of the four behaviours
  in 4, written from the behaviour, not from cocotb's own tests. They
  must pass on iapyx and Verilator in trusted mode; on Icarus Verilog
  the third fails in that mode, and the differential run expects that.
- **Values.** Round-trip of `x` and `z`, of vectors and of unpacked
  arrays, of integers and reals; `Immediate`; `Force` and `Release`.
- **Counts.** No `cbReadWriteSynch` registration in a trusted-mode run;
  one per settle phase that has deposits in a default-mode run.

### 4.3 Callback coalescing

#### Design

- **One pass per point.** The kernel's time-step loop delivers interface
  callbacks at fixed points: at the beginning of a time step, after each
  signal update, at the end of each evaluation cycle while callbacks keep
  writing, and once at the end of the time step. Everything due at a
  point is collected in one walk and delivered in registration order.
  Callback records come from a pool, registering and removing are
  constant time, and a time step that holds nothing but interface
  callbacks evaluates no design and flushes nothing to the waveform.
- **No re-entry.** A `vpi_put_value` made inside a callback returns
  before any consequence of the write is delivered: the update, the
  processes it wakes and the callbacks it causes all run after the call
  returns, in the same time step. cocotb's layer accepts either order,
  and this one keeps its re-entrancy queue empty.
- **What cocotb already coalesces.** Many tasks awaiting one trigger
  object cause one registration and one delivery. iapyx keeps that
  property by making one callback record per registration and no more.
- **One entry per point.** Delivering every callback that fired at one
  point in a single Python call would need GPI to register a set of waits
  at once and the simulator to deliver the set together; the VPI standard
  has no such call. It is upstream proposal U4 in §5, and it only pays
  when several *distinct* triggers fire at one point, for example several
  timers at one time. For the loop in §3 it saves nothing.

#### Preserved behaviour

1. Every registered callback is delivered exactly once per occurrence;
  none is lost and none is repeated. A removed callback is never
  delivered, even if its time or its change had already arrived.
2. Callbacks are delivered at the points of the timing model (§2), and
  in them the triggers return with the values that phase makes visible.
3. Timed and phase callbacks are consumed when delivered; value-change
  callbacks stay until removed (§2).
4. The order of callbacks due at one point is deterministic in iapyx,
  registration order, and is recorded. It matches both references where
  they agree.
5. Many tasks awaiting one trigger object are resumed together, in one
  event-loop drain.
6. A write made inside a callback takes effect after the callback
  returns, in the same time step, and the callbacks it causes are
  delivered then, never inside the write.
7. Cancelling a waiter, by `Task.cancel()`, a timeout or `select()`,
  removes that waiter's registration and nothing else.

#### Test

- **Order.** Tasks awaiting distinct timers at one time, and others
  awaiting one trigger object, print their resume order; iapyx's order is
  compared with both references and recorded.
- **Cancellation.** A waiter is cancelled in three situations: before
  its time, from another callback at the same point after its time has
  arrived, and after it has already fired. In the first two it must never
  run; in the third it has run once and must not run again.
- **No re-entry.** A task deposits into a signal another task is
  awaiting; the second resumes in the same time step, after the first
  has finished its slice, and the bench prints the interleaving.
- **Exactly once.** A stress bench with many concurrent waiters on many
  signals counts resumptions against changes; the counts must match.
- **The one-shot contract.** The corpus benches passing is the check: a
  delivered one-shot callback delivered again would crash cocotb.
- **Counts.** The harness shows one Python entry per callback that
  passes cocotb's filter, and one registration for many tasks on one
  trigger object.

### 4.4 A fast path for common trigger patterns

#### Design

The patterns below are the common shapes of a bench loop. Which of them
dominate the corpus is one of the profile's questions (#23). For each,
iapyx keeps the work per crossing small and, where it can, removes a
crossing.

- **Edge loop**, `await RisingEdge(clk)` in a loop. Per await cocotb
  registers, is called on both edges and reads the value each time, then
  removes. iapyx keeps the callback record on the signal's watcher list,
  so the remove and the next register reuse it, and answers the value
  read from the cached string.
- **Drive**, an edge followed by deposits and reads. Trusted mode removes
  the flush crossing from every time step the task writes in. In default
  mode the flush is served by the one-pass dispatch of §4.3.
- **Monitor**, an edge, then `ReadOnly()`, then reads. The read-only
  point is one walk of one list; the reads come from the cache.
- **Timer chain**, the Python clock's shape. `cbAfterDelay` goes into a
  timing wheel keyed by absolute time; a time step that holds only timer
  callbacks evaluates no design and flushes nothing to the waveform.
- **Timeouts and `select()`.** The losing waiters are removed in constant
  time, with nothing left on any list.
- **Edge-filtered callbacks.** GPI knows which edge a waiter wants but
  has to accept every value change, because VPI has no edge filter. A
  simulator extension that fires only on the requested edge and consumes
  the callback like a timer would remove, per period and per waiter, one
  callback and three calls. It is upstream proposal U2 in §5, with the
  portable `cbValueChange` path as the fallback.

#### Preserved behaviour

1. An edge trigger registered after a change in a time step does not fire
   for that change; it fires at the next matching change, in that time
   step or later.
2. Matching follows cocotb's rule: rising means the value became exactly
   `1`, also from `x` or `z`; falling means it became exactly `0`;
   `ValueChange` means any change, including between `x` and `z`. iapyx
   therefore delivers `cbValueChange` on every four-state change and
   leaves the filtering to cocotb.
3. Timers are exact in precision steps. `Timer(1, "step")` fires one step
   later, never in the current time step, and a timer opens its time step
   even when the design is idle there.
4. `ReadWrite` follows every evaluation cycle in which a callback wrote;
   `ReadOnly` comes once at the end; `NextTimeStep` comes at the start of
   the next time step, however far away that is.
5. A deposit made in trusted mode just before an edge trigger is
   registered on the same signal is caught by that trigger (§4.2,
   behaviour 4).
6. The winner of `select()` resumes once; the losers never do.

#### Test

- **Per pattern.** One bench per pattern, run for n cycles with the
  counting harness on. The counts per cycle must equal the rows of
  Table 1 and the totals of Table 2, and the observations must match the
  references.
- **Edges.** A signal that steps through `0`, `x`, `1`, `z`, `0`; tasks
  awaiting each kind of edge record which steps woke them. The record
  must be identical on all three simulators.
- **Idle timers.** A design with no activity between two timer expiries;
  the timers must still fire, at the beginning of their time steps, and
  the waveform must show no change there.
- **Timeouts.** `select()` and `with_timeout()` where the timeout wins
  and where it loses; the harness shows the loser's registration removed.

## 5. Which parts need no cocotb change and which need an upstream proposal

| Part | What it is | cocotb change |
|---|---|---|
| 4.1 Serve the Python clock | cheap register, fire and put for the coroutine clock | No cocotb change |
| 4.1 Select the C++ clock | runner sets `COCOTB_TRUST_INERTIAL_WRITES`; iapyx's inertial writes must be correct | No cocotb change |
| 4.1 Native clock | the kernel drives the signal; GPI asks whether the simulator can (U1) | Upstream proposal |
| 4.2 One-pass flush | default-mode deposits served in one callback | No cocotb change |
| 4.2 Trusted deposits | runner sets the variable; deposits skip the flush | No cocotb change |
| 4.2 Cached reads | `vpiBinStrVal` answered from a kept string | No cocotb change |
| 4.2 Bulk reads and writes | many handles in one call, packed buffers (U3) | Upstream proposal |
| 4.3 One-pass dispatch | pooled callbacks, no re-entry, cocotb's coalescing kept | No cocotb change |
| 4.3 One entry per point | a set of waits delivered in one Python call (U4) | Upstream proposal |
| 4.4 Cheap hot paths | edge re-arm, timing wheel, phase lists | No cocotb change |
| 4.4 Edge-filtered callbacks | fire only on the requested edge, consumed on delivery (U2) | Upstream proposal |

Every mechanism has a part iapyx builds alone. The proposals, in a
suggested filing order:

- **U1, native clock.** GPI gains a capability question, "can the
  simulator drive this signal as a clock with these half periods and this
  action", and cocotb's `Clock` uses it when the answer is yes, falling
  back to its C++ implementation. Everything in §4.1's preserved
  behaviour list is unchanged for the bench.
- **U2, edge-filtered callbacks.** A simulator extension, found by
  capability, that registers a value-change callback for one edge and
  consumes it on delivery; GPI uses it when present and otherwise keeps
  the portable path.
- **U3, bulk value transfer.** A GPI call that reads or writes a list of
  handles in one Python call, with a packed two-bit buffer for vectors so
  that `LogicArray` is built in C.
- **U4, one entry per point.** A GPI call that registers several waits
  together, and a simulator extension that delivers all that fired at one
  point in one call.

## 6. Order of work, and what the profile must answer

iapyx can take these in order, and nothing in the list depends on
cocotb:

1. **The dispatch rules and cheap paths** of §4.3 and §4.4. They are part
   of the first VPI implementation anyway (#22).
2. **Trusted inertial writes**, gated by the four behaviour benches of
   §4.2, then offered by iapyx's runner in both modes. The differential
   corpus runs in the mode each reference's runner uses, so that like is
   compared with like; which mode iapyx's runner defaults to is an
   operator decision, because cocotb documents that the trusted mode
   changes behaviour as well as cost.
3. **The counting harness**, in the same pull request as the first VPI
   implementation, with the tests that assert the counts. It is re-run
   when the pinned cocotb version moves, and Table 1 and Table 2 are
   corrected from its output.
4. **The upstream proposals**, filed with the profile's evidence behind
   them. Each is small and independent, and iapyx works without any of
   them.

Three questions for the profile (#23) decide where effort goes next:

- With six Python entries per period in default mode and one in trusted
  mode, what share of a period's wall time is Python's? If it is the
  larger share, the trusted mode and U1 are the levers and kernel speed
  is secondary, which is the risk epic #21 named.
- Do the corpus benches fire several distinct timers at one time, or
  drive many handles per transaction? The first decides whether U4 is
  worth proposing, the second whether U3 is.
- Do any corpus benches touch every signal in the design? Discovery costs
  about a dozen calls per handle, once; whether that shows up at all is a
  measurement, not a guess.

Two risks are worth naming. cocotb's implementation details can change
between releases; the counts are pinned to 2.1.0 and the counting test
flags a change. And the trusted mode changes observable timing relative
to the default mode, so it is offered, not imposed.

**Siblings first.** The batched values and coalesced callbacks of §4.2
and §4.3 are the same shape a mixed-signal crossing needs. capsaicin has
no interface layer yet (read at commit `55d109b`, 2026-12-15), so there
is nothing to take; the kernel's interface-event layer should stay
general enough that a later mixed-signal interface uses it rather than
growing a second one.

## Provenance

- **cocotb 2.1.0**, tag `v2.1.0`, commit
  `e85fae957d5c93894740b164ea9cc6567015b954`, BSD-3-Clause, read on
  2026-12-15 for design ideas under the licence boundary in
  `CONTRIBUTING.md`. Nothing in this note is copied or translated from
  it; the counts were derived from its scheduler, trigger, handle, clock
  and GPI sources, and from its inertial-write conformance benches.
- **IEEE 1800-2017**: Clause 4 (scheduling semantics) and Clauses 36 to
  38 (VPI overview, routine definitions and object model), cited by
  clause and by routine or constant name. Subclause citations belong with
  the implementation and with `docs/vpi.md`.
- **Icarus Verilog and Verilator** source was not opened. Their behaviour
  at one simulation time is to be recorded through the spec route (#20),
  and their interface modes are as cocotb's runner configures them.

The shape of this note is checked by `iapyx/tests/docs_cocotb_fast.rs`:
every mechanism must keep its *Preserved behaviour* and *Test* sections,
every mechanism must appear in the classification table of §5 with a
valid class, and every table in §3 must add up.
