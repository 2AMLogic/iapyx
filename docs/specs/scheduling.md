# Event scheduling and same-time ordering in the reference simulators

```
Source:    Icarus Verilog (https://github.com/steveicarus/iverilog) and
           Verilator (https://github.com/verilator/verilator)
Revision:  Icarus Verilog v13_0 (dfeee909ed9f20b4870dd93423156c0170c0e1ff);
           Verilator v5.050 (848d926ebd4addacacd294dc84e35d9d4ae8078c)
Licence:   Icarus Verilog GPL-2.0-or-later; Verilator LGPL-3.0-only OR
           Artistic-2.0
Read on:   2026-12-15
Scope:     The order in which the two reference simulators run events that
           the standard leaves implementation-defined: the regions of a time
           step, the order among processes active at one time, non-blocking
           update order, continuous assignment propagation, zero-delay loops
           and `#0`. Also the time-zero start-up order, edge detection,
           delays on nets and continuous assignments, named events,
           `$finish` and `$stop`, and `$display`, `$strobe` and `$monitor`,
           where the references disagree with each other or with the
           standard.
```

This specification describes behaviour. It was written under the spec
route in [`CONTRIBUTING.md`](../../CONTRIBUTING.md#the-spec-route-for-copyleft-sources):
the reading session opened the two simulators' source at the revisions
above, ran the installed binaries of the same versions on small probes
written for the purpose, and wrote down what they do in prose. It
contains no code, identifiers, messages or structure from either
source. A session that implements the engine reads this file and never
opens that source. Provenance is recorded in
[`docs/sources.md`](../sources.md).

## 1. How to read this

**Vocabulary.** The terms are those of IEEE 1364 and IEEE 1800. A
*process* is an `initial`, `final` or `always` block (including
`always_comb`, `always_latch` and `always_ff`). A process is *running*
from the moment it is resumed until it *blocks* at a delay, an event
control, a `wait`, or its end. An *update event* changes a net or a
variable. An *evaluation event* runs a process or computes the output of
a continuous assignment or gate. A *time step* is everything that
happens at one value of `$time`. The standard's *regions* order a time
step: active, inactive, non-blocking assign update (NBA), then monitor
(read-only sync); a `#0` delay is what puts a process in the inactive
region and `$strobe` is what reads in the monitor region.

**Standard references.** "The standard" below means IEEE 1364-2005 and
IEEE 1800-2017, which agree on everything cited here. The relevant
clauses of IEEE 1800-2017, by heading so that they can be found in any
edition: clause 4 *Scheduling semantics* (the event queue and simulation
cycle, the regions, determinism and nondeterminism); clause 9 *Processes*
(the procedural blocks, timing controls, edge expressions); clause 10
*Assignment statements* (continuous, blocking and non-blocking
assignments, intra-assignment timing controls); clause 21 *Input/output
system tasks and functions* (`$display`, `$strobe`, `$monitor`,
`$finish`, `$stop`). IEEE 1364-2005 covers the same material under its
own numbering.

**Rule format.** Each rule has a number (S1, S2, ...), a statement of
the behaviour, a small example, and the result observed on each
reference. The *status* line says who decides:

| Status | Meaning |
|---|---|
| standard | The IEEE standard fixes the behaviour; iapyx must match it. A reference that does not is noted. |
| reference | The standard leaves it open and the references agree; iapyx matches them unless the kernel note says otherwise. |
| differs | The standard leaves it open and the references disagree. iapyx picks one; a differential test must not depend on it. |

**Versions.** Observed results are for Icarus Verilog 13.0 (stable, tag
`v13_0`) and Verilator 5.050 (tag `v5.050`, run with its default timing
support). Commands: `iverilog -g2012 -o p.vvp p.v && vvp -n p.vvp`, and
`verilator --binary --timing -Wno-fatal --top-module top p.v` followed by
the built model. Every example was run twice on each simulator with
identical output. Examples are complete designs with `module top` and
the needed `initial #N $finish;` omitted.

**Limits of Verilator as an oracle.** Verilator stores two states, so an
`x` or `z` prints as `0` and an uninitialised variable reads `0`. It
also rewrites the design at compile time (merging signals that are
always equal, merging or reordering processes), so an ordering it shows
depends on what survived that rewrite. Icarus is the oracle for
four-state behaviour and for per-delta ordering; Verilator is the
oracle for the order of a compiled, cycle-based engine.

**What is not covered.** Strength resolution, charging and falling time,
delays on gate primitives and module paths, SDF, `force` and `release`,
`wait fork`, `disable fork`, clocking blocks, program blocks, and the
SystemVerilog regions (preponed, observed, reactive, postponed) are out
of scope.

## 2. Regions of a time step

### S1. Region order — standard

A time step runs in the standard's region order. Active events run
until none remain, then inactive events, then NBA update events, then
the monitor region. An event executed in a later region that creates an
event for an earlier region sends the time step back to that earlier
region, and the regions after it are re-entered in order.

```verilog
reg q;
initial begin $display("A1"); #0 $display("A4"); end             // active, inactive
initial begin q <= 1; $display("B2 q=%b", q); #0 $display("B5"); end
always @(q) begin $display("W6 q=%b", q); #0 $display("W8"); end  // woken by the NBA update
initial $strobe("S9 q=%b", q);                                     // monitor region
```

Observed, both, in one time step:

```
A1
B2 q=x        (Icarus; Verilator prints q=0)
A4
B5
W6 q=1
W8
S9 q=1
```

Reading: the two `#0` processes park in the inactive region and resume
in the order they parked (A4 before B5). The update `q <= 1` lands in
the NBA region; the process it wakes runs in the active region of the
next round, and its own `#0` (W8) opens a second inactive round before
the strobe.

### S2. `#0` and zero-delay intra-assignment delays — standard

`#0` blocks the running process and resumes it in the inactive region of
the current time step, after every active event has run. A blocking
assignment with a zero intra-assignment delay (`b = #0 v`) samples now
and performs the store as an inactive event, in the same order as `#0`
resumes. A process parked earlier resumes earlier.

```verilog
reg b;
initial begin
  b = #0 1;                        // the store lands in the inactive region
  #0 $display("inactive: b=%b", b);
end
always @(b) $display("woken by b");
```

Observed, both: `woken by b` (b=1), then `inactive: b=1`, both in the
inactive region and before any non-blocking update of the time step.
Verilator prints one start-up `woken by b` line first (S23).

### S3. No preemption — standard

A running process is never interrupted. It runs until it blocks, and
only then does any event it created run. A process that assigns a signal
therefore continues before any process waiting on that signal resumes.

```verilog
reg clk = 0;
always @(posedge clk) $display("waiter");
initial begin clk = 1; $display("assigner continues"); end
```

Observed, both: `assigner continues`, then `waiter`.

## 3. Start-up at time zero

### S4. Initial values before any process — standard

Variable initialisers (`reg x = 5;`) are applied, and continuous
assignments fed only by initialised values settle, before the first
process runs.

```verilog
reg [7:0] x = 8'd5; wire [7:0] y = x + 8'd1;
initial $display("x=%0d y=%0d", x, y);
```

Observed, both: `x=5 y=6`.

### S5. Order in which processes start — differs

Icarus starts every process in textual order within a module,
`initial` and `always` alike, and starts the processes of an
instantiated module before those of the instance's parent (children in
instantiation order first). Verilator runs the `initial` blocks that
contain no timing control at all before anything else, the parent's
before the children's, each set in textual order; then it starts every
process that has a timing control, in the same parent-first, textual
order.

```verilog
module child; initial $display("child"); endmodule
module top;
  initial $display("parent 1");
  child u();
  initial $display("parent 2");
endmodule
```

| | Output |
|---|---|
| Icarus | `child`, `parent 1`, `parent 2` |
| Verilator | `parent 1`, `parent 2`, `child` |

With timed and untimed initial blocks mixed:

```verilog
initial $display("1 untimed");
initial begin $display("2 timed"); #100; end
initial $display("3 untimed");
```

Icarus prints `1, 2, 3`; Verilator prints `1, 3, 2`.

### S6. Single any-edge sensitivities start waiting first (Icarus) — differs

In Icarus an `always` process whose only event control is a single
any-edge sensitivity (`always @*`, `always @(a or b)`, `always_comb`)
is started and reaches its event control before any other process runs,
wherever it appears in the text. It therefore observes every change
made at time zero by an `initial` block. An edge-sensitive process
(`always @(posedge clk)`) is started in textual order and does not
observe a change that precedes its start (S9). Verilator starts
processes in the order of S5; its start-up trigger (S23) and its
late-waiter rule (S9) make the distinction unnecessary.

```verilog
reg a;
initial begin a = 1; $display("initial: after a=1"); end
always @(*) $display("always @* sees a=%b", a);      // declared after the initial
```

Observed, both: `initial: after a=1`, then `always @* sees a=1`.

### S7. `always_comb` runs once at time zero — differs

An `always_comb` process executes its body once at time zero whether or
not its inputs changed; `always @*` does not. In Icarus that pass runs
in the inactive region, after every active event of time zero and
before the non-blocking updates of time zero, so a body whose input
changed in the active region runs twice at time zero. In Verilator the
pass is the first evaluation, in the active region, and `always @*`
gets the same start-up run (S23).

```verilog
reg a = 0;
always_comb $display("always_comb a=%b", a);
initial a <= 1;
```

| | Output at time zero |
|---|---|
| Icarus | `always_comb a=0` (inactive region), `always_comb a=1` (after the NBA update) |
| Verilator | `always_comb a=0`, `always_comb a=1` |

With a blocking `a = 1` in the initial block Icarus prints `a=1` twice.

## 4. Order among processes active at one time

### S8. One wake-up per change; no self-trigger — standard

When a signal changes, every process suspended on a sensitivity that
covers that signal is resumed as an active event; each runs to its next
blocking point before the next resumes. Event control reacts to a
change made while the process is waiting (or earlier in the same pass,
S9), never to a change the process makes itself before it suspends.

```verilog
reg a = 0; integer n = 0;
always begin @(a); n = n + 1; a = ~a; end
initial begin #1 a = 1; #1 $display("n=%0d a=%b", n, a); end
```

Observed, both: `n=1 a=0`.

### S9. A change made before a process waits — differs

Icarus loses a change that happens before the process is suspended on
it: the only exception is the early start of S6. Verilator compares
each event control with the value at the start of the current pass, so
a change made earlier in the same pass is still seen by a process that
reaches its event control later.

```verilog
reg clk = 0;
initial begin clk = 1; #1 $finish; end
always @(posedge clk) $display("posedge t=%0t", $time);   // started after the initial
```

| | Output |
|---|---|
| Icarus | (nothing) |
| Verilator | `posedge t=0` |

### S10. Order among waiters on the same event — differs

- Icarus: processes whose event expressions are identical within one
  scope share one detector and are kept as a most-recently-parked-first
  list. They resume in reverse order of
  parking and, as each re-parks when it runs, the order reverses again
  at every trigger: it alternates.
- Verilator: processes suspended on the same trigger resume in the
  order they suspended, so the order is the same at every trigger. In
  the probes that is textual order, but it is a compile-time order that
  depends on dependencies and can differ from textual order (S12).

```verilog
reg clk = 0;
always @(posedge clk) $display("A");
always @(posedge clk) $display("B");
// clk rises at t=0, 2 and 4
```

| | Edge 1 | Edge 2 | Edge 3 |
|---|---|---|---|
| Icarus | `B A` | `A B` | `B A` |
| Verilator | `A B` | `A B` | `A B` |

The same holds for `always @(a)` and for `always @(e)` on a named
event.

### S11. Order among waiters on different expressions — differs

When several processes are sensitive to the same signal through
different event controls, Icarus resumes them in the order their
detectors were attached to the signal's fan-out when the design was
compiled. That order is neither textual nor its reverse and changes
with unrelated edits. Verilator's order is also a compile-time order.

```verilog
reg a;
always @(a)         $display("A anyedge");
always @(posedge a) $display("B posedge");
always @(negedge a) $display("C negedge");
always @(a or a)    $display("D or");
// a: x -> 1 at t=0, 1 -> 0 at t=1, 0 -> 1 at t=2
```

| | a=1 | a=0 | a=1 |
|---|---|---|---|
| Icarus | `B A D` | `C D A` | `B A D` |
| Verilator | `A D B` | `A D C` | `A D B` |

### S12. Order of processes woken by non-blocking updates — differs

After an NBA round, the processes woken by the updates resume in the
active region of the next round. Icarus resumes them in the order the
updates ran, which is the order the non-blocking assignments were
executed. Verilator resumes them in its compile-time order, which is
not the order of the updates and can change with the contents of the
processes: in this example it is the reverse of Icarus, and it stays
the reverse with the `s <= 1;` removed. Only with `s` removed from both
processes is the order the same as Icarus (S15).

```verilog
reg [3:0] q, r, s;
initial begin q <= 1; r <= 1; end
always @(q) begin $display("after q: r=%b s=%b", r, s); s <= 1; end
always @(r) $display("after r: s=%b", s);
```

| | Output |
|---|---|
| Icarus | `after q: r=0001 s=xxxx`, `after r: s=xxxx` |
| Verilator | `after r: s=0000`, `after q: r=0000 s=0000` (start-up, S23), then `after r: s=0001`, `after q: r=0001 s=0001` |

### S13. `fork` blocks — differs

The children of a `fork` block are scheduled and the parent continues;
the parent is not preempted at the `fork`. After `join_none` the
parent's next statement runs before any child. After `join_any` the
parent resumes when the first child completes, before children that are
merely delayed. Icarus runs the children in reverse textual order,
Verilator in textual order. A child that starts with `#0` runs in the
inactive region, after a parent that also executed `#0` first.

```verilog
initial begin
  fork
    $display("child 1");
    $display("child 2");
    begin #0 $display("child 3"); end
  join_none
  $display("parent");
  #0 $display("parent after #0");
  #1 $finish;
end
```

| | Output |
|---|---|
| Icarus | `parent`, `child 2`, `child 1`, `parent after #0`, `child 3` |
| Verilator | `parent`, `child 1`, `child 2`, `parent after #0`, `child 3` |

`join_any` agrees on both: an undelayed child, then the parent, then a
`#0` child, then a `#1` child.

## 5. Non-blocking assignments

### S14. Update order and last write — standard

A non-blocking assignment evaluates its right-hand side and left-hand
side index when it executes and schedules the store as an NBA update
event of the time step (or of a later time step, S27). Updates scheduled
for one time step are applied in the order the assignments executed, so
the last assignment to a variable wins. A blocking assignment executes
at once, whatever non-blocking updates are pending.

```verilog
reg [3:0] a = 0;
initial begin
  a <= 1; a = 2; $display("now a=%0d", a);
  a <= 3; a <= 4;
  #1 $display("t=1 a=%0d", a);
end
```

Observed, both: `now a=2`, `t=1 a=4`.

### S15. The whole NBA round lands before any process it wakes — reference

Every update event of an NBA round is applied before any process woken
by one of them resumes. A process woken by a non-blocking update
therefore sees every other non-blocking update of the same time step
already applied; its own non-blocking updates are not visible to it
until the next round (S17).

```verilog
reg [3:0] q, r;
initial begin q <= 1; r <= 1; end
always @(q) $display("after q: r=%b", r);
always @(r) $display("after r: q=%b", q);
```

Observed, both: after the NBA round, `after q: r=0001` and
`after r: q=0001` (Verilator prints two start-up lines with `0000`
first, and in this example resumes the two processes in the same
order as Icarus).

### S16. Non-blocking assignment with event control — differs

`a <= @(posedge clk) v;` samples `v` at once; the store waits for the
event. The standard puts the store in the NBA region of the time step
in which the event occurs, so processes sensitive to `clk` read the old
value of `a`. Verilator does that. Icarus performs the store in the
active region, before resuming any process waiting on the same event;
they read the new value.

```verilog
reg clk = 0, a = 0, b = 0;
initial begin a <= @(posedge clk) 1'b1; #5 clk = 1; end
initial b <= @(posedge clk) 1'b1;
always @(posedge clk) $display("posedge: a=%b b=%b", a, b);
```

| | Output |
|---|---|
| Icarus | `posedge: a=1 b=1` |
| Verilator | `posedge: a=0 b=0` |

iapyx follows the standard and Verilator.

### S17. Reads during the time step — standard

`$display` in the active region reads the values as they are at that
point; a non-blocking update scheduled earlier in the same process is
not yet visible. `$strobe` reads in the monitor region, after every
update of the time step.

```verilog
reg a; wire y = a; wire z = y;
initial begin
  a <= 1;
  $display("display: y=%b z=%b", y, z);
  $strobe("strobe : y=%b z=%b", y, z);
end
```

Observed, both: `display: y=x z=x` (Verilator `0`), then
`strobe : y=1 z=1`.

### S18. `disable` and pending updates — standard

Disabling a block cancels what its process was waiting to do: a
blocking assignment with an intra-assignment delay, and a non-blocking
assignment whose event control has not fired. A non-blocking assignment
whose delay is running is already an event in the queue and still
lands.

```verilog
reg clk = 0, a = 0, b = 0, c = 0;
initial begin
  fork : blk
    begin a <= #2 1; b = #2 1; @(posedge clk) c <= 1; end
  join_none
  #1 disable blk;
  $display("t=%0t disabled: a=%b b=%b c=%b", $time, a, b, c);
  #5 $display("t=%0t later   : a=%b b=%b c=%b", $time, a, b, c);
end
initial #3 clk = 1;
```

Observed, both: `t=1 disabled: a=0 b=0 c=0`, then
`t=6 later   : a=1 b=0 c=0`.

## 6. Continuous assignment propagation

### S19. Icarus propagates one level of logic per active event — differs

In Icarus the assignment to a variable or net delivers the new value
at once to everything attached to it: event detectors record the edge
and schedule the waiting processes, delayed assignments schedule their
update, and a plain connection (`wire y = a;`, or a chain of them)
passes the value on within the same event. Any other
continuous assignment or gate is a separate active event. One level of
logic costs one pass through the active region.

```verilog
reg a, b; wire t = a & b; wire u = t ^ b; wire y = u & b;
always @(t) $display("woken by t: u=%b y=%b", u, y);
initial begin b = 1; #1 a = 1; #1 $finish; end
```

| | Output |
|---|---|
| Icarus | `woken by t: u=x y=x` at t=1 |
| Verilator | `woken by t: u=1 y=1` at t=0 (the start-up line, S23), then `woken by t: u=0 y=0` at t=1 |

Consequences in Icarus:

- The assigning process reads the old value of every computed signal
  and the new value of a plain connection (S17).
- A process woken by a signal runs before or after the assignments fed
  by that signal have been evaluated, depending on the fan-out order of
  S11.
- A gate or assignment with several inputs is evaluated once for any
  number of input changes made before its evaluation runs, and only
  when an input value actually changed.
- At time zero the constant inputs of gates and assignments are
  delivered as active events before any change made by an `initial`
  block, so a process woken at time zero reads a settled chain where
  the same process at a later time reads the previous level.

With plain connections the levels collapse in both simulators:

```verilog
reg a; wire t = a; wire u = t;
always @(a) $display("woken by a: t=%b u=%b", t, u);
initial begin a = 1; #0 $finish; end
```

Observed, both: `woken by a: t=1 u=1`.

### S20. Verilator settles combinational logic per pass — differs

Verilator evaluates every continuous assignment and combinational
process in a compile-time order within one pass over the design. A
process resumed by a change runs in the pass after the change has been
fully propagated, so it reads every downstream value settled. A
computed value written by a resumed process is visible in the following
pass, so the process reads the old value of any computed signal it
caused, unless Verilator merged that signal with the variable it wrote.

```verilog
reg a, b; wire t = a & b; wire y = t & a;
initial begin
  a = 1; b = 1; $display("after stores: t=%b y=%b", t, y);
  #0 $display("after #0    : t=%b y=%b", t, y);
end
```

| | Output |
|---|---|
| Icarus | `after stores: t=x y=x`, `after #0    : t=1 y=1` |
| Verilator | `after stores: t=0 y=0`, `after #0    : t=1 y=1` |

Intermediate delta cycles are not observable on Verilator. It also
rewrites the design: signals that are always equal are merged into one
variable, and processes with the same sensitivity may be merged and
their output emitted from one place.

For both simulators a test must not read an intermediate value of a
combinational chain. Read after a delay, in the NBA region, or with
`$strobe`.

## 7. Edge detection

### S21. Posedge and negedge — differs

The standard's posedge is a transition `0→1`, `0→x`, `0→z`, `x→1` or
`z→1`; negedge is the mirror image. Icarus implements exactly that and
starts every signal at `x`. Verilator has no `x`: its posedge is "was 0,
is 1" and its negedge "was 1, is 0", compared with the value at the
previous pass. An uninitialised signal reads `0`, so the first
assignment of `0` to it is not a negedge; Verilator's `--x-initial-edge`
option turns those initial transitions into edges and is off by
default.

```verilog
reg rst_n;                 // no initialiser
always @(negedge rst_n) $display("negedge t=%0t", $time);
always @(posedge rst_n) $display("posedge t=%0t", $time);
initial begin #1 rst_n = 0; #1 rst_n = 1; #1 $finish; end
```

| | Output |
|---|---|
| Icarus | `negedge t=1`, `posedge t=2` |
| Verilator | `posedge t=2` |

### S22. Glitches within one pass — differs

Icarus sees every value a signal takes between two statements of a
process, so two assignments in a row with no delay between them can
produce an edge. Verilator compares the value at the end of a pass with
the value at the previous pass, so a pulse that rises and falls between
two passes is invisible.

```verilog
reg clk = 0;
always @(posedge clk) $display("posedge t=%0t", $time);
initial begin clk = 1; #1 clk = 0; clk = 1; #1 $finish; end
```

| | Output |
|---|---|
| Icarus | `posedge t=0`, `posedge t=1` |
| Verilator | `posedge t=0` |

### S23. Any-edge sensitivities fire once at time zero in Verilator — differs

In Verilator every any-edge event control (`always @(a)`,
`always @*`, `always_comb`) fires at the first evaluation, whether or
not the value changed and whether or not the variable has an
initialiser. Edge-sensitive controls do not. Icarus has no such
start-up trigger.

```verilog
reg u; reg i = 0; wire w = u;
always @(u) $display("@(u) t=%0t", $time);
always @(i) $display("@(i) t=%0t", $time);
always @(posedge u) $display("@(posedge u) t=%0t", $time);
```

| | Output at time zero |
|---|---|
| Icarus | (nothing) |
| Verilator | `@(u) t=0`, `@(i) t=0` |

## 8. Named events

### S24. No memory; a trigger with no waiter — differs

A named event holds no state: a trigger is delivered to the processes
suspended on it and is then gone. Icarus loses a trigger issued before
a waiter is suspended, even within the same time step. Verilator keeps
a trigger for the rest of the pass in which it was issued, so a process
that starts waiting later in the same pass still runs.

```verilog
event e;
initial begin $display("trigger"); -> e; #1 $finish; end
always @(e) $display("waiter fired");     // started after the initial block
```

| | Output |
|---|---|
| Icarus | `trigger` |
| Verilator | `trigger`, `waiter fired` |

Waiters suspended on the same named event resume as in S10.

## 9. Delays on nets and continuous assignments

### S25. One pending update per delayed assignment — reference

A delay on a continuous assignment or on a net (`assign #5 y = a;`,
`wire #5 y = a;`) is inertial in the strongest sense in both
simulators: the delayed object keeps at most one pending update. When
the input changes, a pending update that has not landed is discarded and
the new value is scheduled to land after the delay. The delay is chosen
by the transition of the output: rise for anything→1, fall for
anything→0, the turn-off delay for anything→z, and the smallest of the
given delays for anything→x. With one delay given, it is used for every
transition.

```verilog
reg a = 0; wire y;
assign #5 y = a;
always @(y) $display("t=%0t y=%b", $time, y);
initial begin
  a = 1;     // due t=5
  #2 a = 0;  // due t=7; discards the t=5 update
  #1 a = 1;  // due t=8; discards the t=7 update
  #20 $finish;
end
```

Observed, both: `t=8 y=1` is the only change of `y` after Verilator's
start-up line `t=0 y=0` (S23). A first landing of `0` is a change on
Icarus (`x→0`) and no change on Verilator.

Rise, fall and turn-off delays:

```verilog
assign #(2, 3, 4) y = a;
// a: 0 -> 1 at t=1, 1 -> 0 at t=6, 0 -> z at t=11, z -> x at t=16, x -> 1 at t=21
```

Icarus: `y=1` at t=3, `y=0` at t=9, `y=z` at t=15, `y=x` at t=18,
`y=1` at t=23. Verilator has no `z` or `x` to delay; with `#(2, 3)` and
only 0 and 1 transitions its changes land at the same times as Icarus.

### S26. Vector transitions — differs

The standard gives each bit of a delayed net its own transition delay.
Icarus moves the whole vector after the largest of the delays of the
bits that change. Verilator also moves the whole vector at one time;
in the probe it used the rise delay although one bit fell:

```verilog
reg [3:0] a = 4'b0000; wire [3:0] y;
assign #(2, 5) y = a;
always @(y) $display("t=%0t y=%b", $time, y);
initial begin #1 a = 4'b0001; #3 a = 4'b1110; end
```

| | Output |
|---|---|
| Standard | `0001` at t=3; bits 3..1 change at t=6 and bit 0 at t=9 |
| Icarus | `1110` at t=9 (the first update, due at t=6 with the fall delay measured from `x`, is discarded by the second change) |
| Verilator | `0000` at t=0 (start-up line, S23), `0001` at t=3, `1110` at t=6 |

iapyx follows the standard. A differential test with a vector delay
must use transitions whose changed bits all share one delay.

### S27. Delays in procedural assignments — standard

`#d a = b;` waits, then evaluates `b`. `a = #d b;` and `a <= #d b;`
evaluate `b` now and store after `d`. `a <= repeat (n) @(event) b;`
evaluates `b` now and stores after the n-th occurrence of the event.
Both references agree. Verilator 5.050 does not accept `repeat` with an
event control and reports an unsupported construct.

```verilog
reg a = 0, b = 0;
initial begin
  fork begin #1 a = 1; end join_none
  #5 b = a;   $display("b=%b", b);   // a sampled at t=5
  #10 a = 0; b = #10 a;
  #3 a = 1;   $display("b=%b", b);   // still the old b
  #7 $display("b=%b", b);            // a sampled at t=15
end
```

Observed, both: `b=1`, `b=0`, `b=0`.

## 10. Zero-delay loops

### S28. Zero-delay loops — differs

A zero-delay loop is a cycle of events at one time step that never
ends: an `always` with no delay but `#0`, two processes that trigger
each other through event controls, or combinational logic that feeds
back on itself. Time never advances. The simplest form:

```verilog
reg clk = 0;
always #0 clk = ~clk;
initial #1 $finish;
```

Icarus refuses to compile it; Verilator aborts at time zero. The
references handle the three forms differently.

| Form | Icarus | Verilator 5.050 |
|---|---|---|
| `always #0 clk = ~clk;`, `always clk = #0 ~clk;` | Rejected at compile time: an `always` process whose only delays are zero is reported before simulation starts. | Runs and aborts with a fatal error after 10000 passes through the inactive region. |
| `always begin @(a) b = ~b; end` with `always @(b) a = ~a;` | Neither process ever runs: nothing starts the cycle (S8). | The start-up trigger (S23) starts the cycle; aborts with a fatal error after 10000 passes through the NBA region. |
| `assign y = ~y;`, `always_comb y = ~y;` | Terminates normally. The first form leaves `y` at `z`; in the second the process's own change does not re-trigger it (S8) and `y` settles at `x`. | Aborts with a fatal error after 10000 passes through the settle region, for both forms, before any time step runs. |

Verilator's limit is `--converge-limit` (default 10000), applied to each
of its region loops; the error names the region that failed. A process
that executes `#0` during the inactive region is resumed again by a
further inactive pass, which is how the limit is reached. Verilator
generates support for `#0` only when the source uses it, and
`--no-sched-zero-delay` makes `#0` a runtime failure; differential runs
leave both at their defaults.

A test must not rely on a combinational loop either settling or
looping.

## 11. Ending the simulation

### S29. `$finish` — differs

`$finish` ends the simulation after the current time step. Events of
the current time step still run: the remaining active events, the
inactive region, the NBA region and the monitor region. Events at later
times are discarded and `final` blocks run last. The references differ
on the process that calls it: Icarus stops that process at the call and
prints the `$finish` message there; Verilator lets it continue to its
next blocking point.

```verilog
reg a;
initial begin
  #1 a <= 1; $display("finishing"); $finish;
  $display("after $finish");
end
initial #1 $display("other process at t=1");
initial #2 $display("later time");
always @(a) $display("a=%b", a);
final $display("final");
```

| | Output |
|---|---|
| Icarus | `finishing`, `$finish called at 1`, `other process at t=1`, `a=1`, `final` |
| Verilator | `a=0` (start-up line, S23), `finishing`, `after $finish`, `other process at t=1`, `a=1`, `final` |

Neither prints `later time`. iapyx stops the calling process at the
call, as Icarus does.

### S30. `$stop` — differs

`$stop` ends a batch run on both simulators, before the rest of the time
step. Run non-interactively (`vvp -n`), Icarus treats it as `$finish`
except that the pending events of the current time step are dropped;
`final` blocks run. Verilator reports `$stop` as an error, exits with
status 1 and does not run `final` blocks. Tests do not use `$stop`.

```verilog
reg a;
initial begin #1 a <= 1; $display("stopping"); $stop; $display("after $stop"); end
initial #1 $display("other process at t=1");
always @(a) $display("a=%b", a);
final $display("final");
```

| | Output |
|---|---|
| Icarus (`vvp -n`) | `stopping`, `$stop called at 1`, `final` |
| Verilator | `a=0` (start-up line, S23), `stopping`, then an error naming the `$stop`; exit status 1 |

## 12. Display tasks

### S31. `$display`, `$strobe` and `$monitor` — differs

`$display` writes at once. `$strobe` writes in the monitor region of
the current time step with the end-of-step values. Both simulators
agree on these; with several strobes in one time step Icarus writes
them in the order they were issued and Verilator in its compile-time
order.

`$monitor` writes its arguments at the end of a time step in which an
argument changed, at most once per time step. The references differ on
what counts as a change:

- Icarus prints once per time step in which any argument changed at any
  point, with the values at the end of the step. A value that changes
  and changes back within one step still causes a line.
- Verilator compares the values at the end of the step with those it
  last printed, so a pulse within a step prints nothing. When an
  argument changes in the NBA region of the step in which `$monitor`
  was called, Verilator prints twice in that step, with the values
  before and after the update.

```verilog
reg a = 0, b = 0;
initial begin
  $monitor("monitor t=%0t a=%b b=%b", $time, a, b);
  a = 1; #1 b = 1; b = 0; #1 b = 1; #1 $finish;
end
```

| | Output |
|---|---|
| Icarus | `monitor t=0 a=1 b=0`, `monitor t=1 a=1 b=0`, `monitor t=2 a=1 b=1` |
| Verilator | `monitor t=0 a=1 b=0`, `monitor t=2 a=1 b=1` |

## 13. Summary of disagreements

| Rule | Icarus 13.0 | Verilator 5.050 | iapyx follows |
|---|---|---|---|
| S5 process start order | textual; children before parents | untimed initial blocks first; parents before children | either; tests must not depend on it |
| S6 any-edge processes start first | yes | no | either |
| S7 `always_comb` start-up pass | inactive region | first evaluation | either; tests must not depend on the region |
| S9 change before the process waits | lost | kept within the pass | standard: lost |
| S10 order of waiters on one event | alternating | suspension order | either |
| S11 order of waiters on one signal | fan-out order | compile-time order | either |
| S12 order after an NBA round | update order | compile-time order | either |
| S13 `fork` children | reverse textual | textual | either |
| S16 `a <= @(e) v` region | active | NBA | standard: NBA |
| S19, S20 propagation granularity | one level per active event | settled per pass | kernel note decides |
| S21 edges | four-state set | two-state; no initial edge | standard: four-state set |
| S22 glitches between statements | visible | invisible | standard: visible |
| S23 start-up any-edge trigger | none | once at time zero | standard: none |
| S24 trigger before waiter | lost | kept within the pass | standard: lost |
| S26 vector delays | whole vector, largest delay | whole vector, one transition | standard: per bit |
| S28 zero-delay loops | compile-time error for `always #0` | runtime error after 10000 passes | clear error in both cases |
| S29 `$finish` in the calling process | stops at the call | continues | Icarus: stops at the call |
| S30 `$stop` | like `$finish`, drops the time step | error exit | standard: pause; batch mode ends the run |
| S31 `$monitor` | any change in the step | end-of-step comparison; may print twice | standard: once per step with end values |

## 14. Rules for differential tests

1. Print from at most one process per time step unless an ordering
   delay separates them.
2. Never read a combinational result in the process that produced its
   inputs, nor in a process woken by an intermediate signal. Read after a
   delay, after a non-blocking assignment, or with `$strobe`.
3. Use `@(posedge clk)` rather than `@(clk)` or `always @*` for
   processes that print: edge controls have no start-up trigger on
   Verilator.
4. Do not assign a clock twice without a delay between the assignments
   when an edge-sensitive process watches it.
5. Give uninitialised signals an explicit value before an edge-sensitive
   process must see their first change, unless the `x→0` edge itself is
   under test and Verilator is expected to differ.
6. Trigger named events only after every waiter has had a chance to
   suspend: after a delay, or in a later time step.
7. Prefer `#1` or another non-zero delay over `#0` as the ordering delay:
   `#0` needs Verilator's optional support and puts the read in the
   inactive region, before non-blocking updates.
8. Expect one extra line at time zero from every any-edge process on
   Verilator, or suppress it with a level-sensitive guard.
9. Do not let a test depend on the order of `fork` children.
10. Treat a pulse inside one time step as invisible on Verilator: do
    not `$monitor` it or detect it with an edge.
11. Where a rule in this specification says the references disagree,
    the comparator excludes that output or the test avoids the
    construct.
