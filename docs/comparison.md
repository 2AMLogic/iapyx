# Comparing two simulation runs

The result comparator, [`tools/result-compare`](../tools/result-compare/README.md),
decides whether two simulation runs of one design gave the same result: a
run of iapyx against a run of a reference, or the two references against
each other. It compares three artifacts, names the first divergence and
exits non-zero:

```
result-compare --vcd reference.vcd actual.vcd --log reference.log actual.log --exit 0 0
```

| Artifact | What is compared | Where the rule comes from |
|---|---|---|
| The waveform | Two value change dumps, signal by signal at each time, with four-state values | The VCD file format of IEEE 1364-2005 clause 18 and IEEE 1800-2017 clause 21; the scheduling semantics of IEEE 1364-2005 clause 11 and IEEE 1800-2017 clause 4 |
| The output text | The `$display` output, line by line, under the normalisation list below | The display tasks of IEEE 1364-2005 clause 17.1 |
| The end of the run | The exit status of each simulator and the time at which `$finish` ran | `$finish` ends the simulation after the current time step ([`scheduling.md`](specs/scheduling.md), S29) |

A missing artifact is not compared; an unreadable or malformed one stops
the comparison with exit status 2. Exit status 1 means a divergence was
found and the first one is printed.

## The waveform rule: the end of each time step

The standard orders a time step into regions, and within the active
region it leaves the order in which the processes that are ready run to
the implementation (IEEE 1364-2005, clause 5.4.2 *Nondeterminism* and
clause 11; IEEE 1800-2017, clause 4). Two consequences follow for two
simulators that both implement the standard:

- **Intermediate values.** A signal assigned twice in one time step may
  hold its intermediate value when another process reads it, or not,
  depending on the order the implementation chose. A dump that writes
  each change as it happens shows the intermediate value; one that
  writes each signal once per time step does not. Icarus Verilog does
  the first, Verilator the second.
- **The order of changes at one time.** Two signals that change at the
  same time may be written in either order, and what the standard
  guarantees about them is only what holds once every event of that
  time has run.

The comparator therefore compares **the value each signal holds after
every change at one time has been applied**, never the sequence of
changes within that time:

> Two dumps agree when, at every time at which either dump records a
> change, every signal compared holds the same value in both once all
> the changes of that time are applied.

The times compared are the union of both dumps' times. A signal holds
its last value until it changes, so a change present in one dump and
absent from the other is seen at that time as a value the other dump
does not reach, or reaches at another time. The first divergence is the
earliest such time; at that time, the first signal in the reference
dump's declaration order.

What the rule tolerates is exactly what the standard leaves open. What
it does not tolerate:

- a signal whose value differs at the end of any time step, including
  the value a design's own process observed;
- a change that one dump makes at a different time than the other;
- a signal declared in one dump and not the other (the first one is
  named), unless `--intersection` restricts the comparison to the
  signals both declare;
- a signal declared with another width, or as a real where the other
  declares bits.

The same-time differences the two references show are written down in
[`scheduling.md`](specs/scheduling.md), sections S5 to S13 and S19 to
S22: the order processes start at time zero, the order among waiters on
one event, the order non-blocking updates wake processes, how far
combinational logic propagates per active event, and glitches within
one pass. All of them are differences the rule above compares away when
the end of the time step agrees, and none when it does not.

### The start of a two-state run

The standard gives a variable that nothing has assigned the value `x`.
A two-state simulator has no `x`: Verilator reads the initial value of
such a variable as `0`, so every design starts with a difference at
time 0 between it and a four-state simulator. `--known-start` starts
comparing a signal at the first time the reference dump holds a known
bit, `0` or `1`, in it; while the reference value is all `x` and `z`,
the actual is not compared. Once the reference knows one bit, every
later time step is compared strictly. The option is for a two-state
run against a four-state one; a comparison of two four-state runs
leaves it off, and the start-up values are compared like any other.

### Time units

Two dumps may declare different `$timescale`s. Every time is converted
to femtoseconds before the two are merged, so `#5000` in a dump at 1 ps
and `#5` in one at 1 ns are the same time. A divergence is printed in
the reference dump's own ticks and timescale (`25000 (1ps)`), or in
femtoseconds when the reference's ticks do not divide it.

## Reading a dump

The reader is written from the format description of IEEE 1364-2005
clause 18: the layout of clause 18.2.3 (a declaration part, then the
value changes), the keyword commands of clause 18.2.4 (`$timescale`,
`$scope`, `$upscope`, `$var`, `$comment`, `$enddefinitions`) and the
value changes of clause 18.2.5 (scalars, vectors and real numbers), with
the string value change of IEEE 1800. Beyond the letter of the format,
it reads what the two references write, observed on dumps produced by
the pinned versions:

- **Tokens, not lines.** A keyword and its words may share a line or
  sit on lines of their own; Verilator writes `$version Generated by
  VerilatedVcd $end` on one line, Icarus one word per line.
- **Scope types.** The type word of `$scope` (`module`, `begin`,
  `fork`, `task`, `function`) is read and not interpreted; a signal's
  name is its scope path joined with dots.
- **The index after a name.** A `$var` may carry a range after the
  name (`q [3:0]`) and, with port dumping, more words; the name is the
  word before them.
- **One code, several names.** A net seen under two names (a port and
  the net connected to it) is declared twice under one identifier code;
  a change on the code changes both.
- **A short vector.** A vector shorter than its declared width is padded
  on its left: with its leading `x` or `z` when it starts with one, and
  with `0` otherwise. Icarus drops leading zeros and collapses a leading
  run of `x` or `z` to one character (`8'bxxxx_xxxx` is written `bx`,
  `4'b00x1` as `b0x1`, `4'b0001` as `b1`); Verilator writes the full
  width. A vector wider than its declaration is refused.
- **Dump blocks.** `$dumpvars`, `$dumpall`, `$dumpon` and `$dumpoff`
  are read as the value changes they contain; a value written before
  the first time is refused.
- **Reals and strings.** A real is compared by its value, so `r1.50`
  and `r1.5` agree; a string by its text.

What is refused, with the line and column: the extended format's
upper-case `X` and `Z` (the four-state format writes them lower-case),
a keyword the reader does not know, a time earlier than the one before
it, a value change for an undeclared code, a variable declared twice
under one path, and a dump with no `$timescale`.

## The normalisation list for output text

Two logs are compared line by line after the normalisations that are on
by default have been applied to both. Each entry names what it removes
and why that is not the design's output.

| Normalisation | Default | What it does | Why |
|---|---|---|---|
| Line endings | on | A carriage return before a line feed is dropped | The same text written through a different pipe |
| Trailing whitespace | on | White space at the end of a line is dropped | Invisible in the text a `$display` wrote |
| Trailing blank lines | on | Empty lines at the end of the log are dropped | How many follow the last line is the simulator's choice |
| Simulator lines | on | The lines the simulators print themselves are dropped (the list is below) | They are the simulator's output, not the design's |
| `--ignore-line <text>` | off | Every line containing `<text>` is dropped | For a line the design prints that the run makes differ: a build path, a wall-clock time |
| `--replace <from>=<to>` | off | `<from>` becomes `<to>` in every line | The same, for a word inside a line |
| `--no-normalise` | off | Every default entry is switched off | To compare the logs byte for byte |

The simulator lines are those Icarus Verilog 13.0 and Verilator 5.054
print around a dump file and a `$finish`:

| Line contains | Printed by | What it is |
|---|---|---|
| `VCD info:` | Icarus | The dump file was opened |
| `$finish called at ` | Icarus | Its `$finish` message, with the time |
| `: Verilog $finish` | Verilator | Its `$finish` message, with the file and line |
| `- Verilator:` | Verilator | The lines of its simulation report |
| `- S i m u l a t i o n` | Verilator | The report's banner |

A `$display` that happens to print one of these is dropped too;
`--no-simulator-lines` keeps every line when that matters. A time the
design prints with `$time` is never normalised: it is the design's
output, and a difference in it is a divergence to explain, not to hide.
The first differing line is named by its number in the reference, with
both lines; a log that ends early is named as `the end of the log`.

## The end of the run

**Exit status** is given with `--exit <reference> <actual>`; two
different statuses are a divergence. The corpus tool passes the status
each simulator returned.

**The `$finish` time** is read from both logs when `--log` is given.
Icarus Verilog 13.0 prints `<file>:<line>: $finish called at <time>
(<unit>)` and Verilator 5.x prints `- Verilator: $finish at
<time><unit>;`; the two are compared as times, so `82000 (1ps)` and
`82ns` agree. A log that prints it in one run and not the other is a
divergence; when neither prints it, the time is not compared. The end
of a dump is compared in any case: the last time at which anything
changes is a time like any other.

## What the references do with the corpus designs

The record of comparing the two references on the designs of
[`corpus/manifest.toml`](../corpus/README.md) is produced by
`tools/corpus/corpus compare` ([`tools/corpus`](../tools/corpus/README.md)),
which runs a design under both references with a dump wrapper written
in this repository and compares the results with the rules above. Each
difference it finds is explained here or the design does not count as
compared.

| Design | Outcome | The difference, and why |
|---|---|---|
| | | |

## Licence boundary

The reader is written from the standard's description of the format and
from dumps the references produced when run as external programs, which
[`CONTRIBUTING.md`](../CONTRIBUTING.md) allows. Nothing is copied or
translated from the source of Icarus Verilog, Verilator or GTKWave. The
dump wrapper, the designs under `tools/result-compare/tests/designs/`
and every dump quoted in the tests are written in this repository.
