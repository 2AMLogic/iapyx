# Benchmarks

The rules every published performance number follows. They start from one
line of [`CONTRIBUTING.md`](../CONTRIBUTING.md#everything-else): a
performance claim names the design, the hardware, the thread count, the
reference version and the command that reproduces it. This document makes
that line a record, a method and a place to publish.

**No result has been published.** The targets in the
[README](../README.md#targets) are goals, not measurements.

## A number is published only as a record

A performance number, whether a time, a rate or a ratio, appears in the
README, in the docs, in an issue or in a pull request only as part of a
record that fills in every field below, or beside a link to one. A number
on its own is not a result.

| Field | What it records |
|---|---|
| Design | The design under test: its name, where it comes from, the pinned revision and its licence. |
| Stimulus | What drives it: the testbench, and for a regression the number of tests. |
| Hardware | The machine: CPU model, cores and threads, memory, and the CPU frequency governor or scaling state during the run. Both sides run on the same machine. |
| Toolchain | The iapyx commit, the `rustc` version, the target triple, and the build profile and flags. |
| Reference | The reference simulator, the exact text of its version command, how it was built, and the options it ran with. |
| Threads | The thread count each side used, and the setting that produced it. |
| Command | The command line, run from the repository root, that reproduces the record. A committed script where one exists. |
| Timed span | What the clock covers. Compilation, start-up and simulation are timed separately, and the end-to-end time, from command invoked to results written, is always among them. |
| Samples | How many runs, how many warm-up runs were discarded, and the statistic reported. |
| Result | Both sides' numbers in one unit, then the ratio. |
| Date | The day the runs were made. |

A record is one row of the results table, with these fields as its
columns. `iapyx/tests/docs.rs` fails when the table's columns differ from
this list or when a cell is empty.

## Results

| Design | Stimulus | Hardware | Toolchain | Reference | Threads | Command | Timed span | Samples | Result | Date |
|---|---|---|---|---|---|---|---|---|---|---|

No record has been published.

## Method

1. **Correct before fast.** A run counts only when its results agree with
   the reference under the result comparison in force, which the record
   names. A faster wrong answer is not a result.
2. **One machine, interleaved.** Both sides run on the same machine in one
   session, alternating reference and iapyx, so that heat, background load
   and frequency drift fall on both.
3. **Quiet and pinned.** Record the governor, fix the frequency where the
   machine allows it, and run nothing else. A disturbed run is discarded.
4. **Warm-up runs are discarded.** The first runs fill caches and page
   files. Discard them, and say how many.
5. **Report the median.** With the smallest and the largest sample beside
   it. A mean alone hides a tail.
6. **Each side at its best.** Each side runs with the options that make it
   fastest for the workload, and every option is recorded. A side run with
   a handicap, fewer threads or a debug build, is named as such, and its
   numbers are not compared with an unhandicapped one.
7. **State the span.** A ratio is a ratio for the span it was measured
   over, and says which.

## Fairness between the references

Icarus Verilog and Verilator are the oracles, and a record says which one
it compares against. Where a reference cannot run a workload, the record
names the one that could and says why the other could not. A reference is
a pinned build, the same build that CI and local runs use, and its version
text goes in the record.

## Reporting the hardware

Copy what the machine says rather than its marketing name: the CPU model
and core count, the memory, the operating system and kernel, and the
governor setting during the run. For iapyx, copy `rustc -Vv`.

## Goals and models are not results

The targets in the README are goals. A speedup model in a design note is a
model: it states its assumptions and is never quoted as a measurement.
Each becomes a result when a record in the table supports it.

## Profiles before optimization

SIMD, threading and GPU work follows a committed profile that shows where
the time is. An optimization pull request links the profile or the record
that motivated it and carries the same measurement after the change. An
optimization without a before number has no after number either.

## Adding a benchmark

A benchmark is defined here, in a section of its own: the design set, the
stimulus, the reference arrangements and anything else a reader needs to
reproduce it. The records it produces go in the results table.
