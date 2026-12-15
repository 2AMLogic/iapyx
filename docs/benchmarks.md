# Benchmarks

The rules every published performance number follows. They start from one
line of [`CONTRIBUTING.md`](../CONTRIBUTING.md#everything-else): a
performance claim names the design, the hardware, the thread count, the
reference version and the command that reproduces it. This document makes
that line a record, a method and a place to publish, and defines the three
benchmarks every result is measured on.

**The baselines are published; no iapyx result is yet.** iapyx does not
simulate (see the [README](../README.md)), so every record in the
[results](#results) table is a reference-side baseline: what Icarus Verilog
and Verilator take on the three benchmarks below, under the conditions each
record names. The targets in the [README](../README.md#targets) remain
goals: each becomes a result when a record in the table supports it with an
iapyx number beside the reference's.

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
this list, when a cell is empty, or when a benchmark has records for fewer
than two designs.

## Results

The records below are the baselines of 2026-12-15, produced by
[`tools/bench/bench`](../tools/bench/README.md). A cell names a condition
that is shared by giving its key, and the keys are these:

- **B1**: Intel(R) Xeon(R) Platinum 8488C, 8 cores and 16 hardware threads
  shared with other jobs, 61 GiB, Ubuntu 24.04 on Linux 7.0.0-1018-aws; the
  governor is not exposed to the job; the one-minute load average was 3.8
  when the session began and 8.4 after the regression's eight workers ran.
- **T1**: iapyx `efe3058`, no iapyx build (a reference baseline runs no
  iapyx code); the runner is `tools/bench/bench`, recipe 1, on CPython
  3.12.3.
- **R-i**: `Icarus Verilog version 13.0 (stable) (v13_0)`, built by
  [`tools/oracle`](../tools/oracle/README.md) from
  [`pins.toml`](../tools/oracle/pins.toml); `iverilog -g2012` with the
  options the cell names, then `vvp`.
- **R-v**: `Verilator 5.054 2026-11-01 rev vUNKNOWN-built20261215`, built
  by [`tools/oracle`](../tools/oracle/README.md) from
  [`pins.toml`](../tools/oracle/pins.toml); `verilator --binary --timing -j
  2` with the options the cell names, then the model.
- **R-v8**: R-v with the model built by `verilator --binary --timing -j
  8`: the regression compiles with as many jobs as it runs processes, so
  its Verilator compile span is a `-j 8` build.
- **1**: one thread for every simulation.
- **8**: one thread for every simulation; in the regression, eight
  processes at a time, one per test, on the eight physical cores of B1.
- **S5**: five samples after one warm-up run, discarded; the median, with
  the smallest and the largest beside it. Compile is one cold sample.
- **B2**: the machine of B1, in a later session that day; the one-minute
  load average was 2.1 when the session began and 2.3 after the run.
- **T2**: iapyx `1b749be`, otherwise T1.

The Stimulus cells are written by hand from the design's testbench: the
runner prints only the seed (`seed 1`) or the test count, and the cell adds
what that seed drives, read from the testbench.

| Design | Stimulus | Hardware | Toolchain | Reference | Threads | Command | Timed span | Samples | Result | Date |
|---|---|---|---|---|---|---|---|---|---|---|
| rtl-run: picorv32-ez | testbench_ez, a six-instruction program in the testbench's memory | B1 | T1 | R-i | 1 | `tools/bench/bench run rtl-run --md` | compile 0.0141 s; start-up 0.0023 s; simulate 0.0247 s (0.0233 s to 0.0256 s); end to end 0.0411 s (0.0397 s to 0.042 s) | S5 | Icarus: simulate 0.0247 s, end to end 0.0411 s; iapyx not yet measured, no ratio | 2026-12-15 |
| rtl-run: picorv32-ez | testbench_ez, a six-instruction program in the testbench's memory | B1 | T1 | R-v, `-Wno-lint` | 1 | `tools/bench/bench run rtl-run --md` | compile 3.89 s; start-up 0.0013 s; simulate 0.0009 s (0.0007 s to 0.0011 s); end to end 3.89 s (3.89 s to 3.89 s) | S5 | Verilator: simulate 0.0009 s, end to end 3.89 s; iapyx not yet measured, no ratio | 2026-12-15 |
| rtl-run: mulacc-pipelined | seed 1: 40000 operations from a 32-bit xorshift generator, a bubble when the low byte of the generator is zero, about one in 256 | B1 | T1 | R-i | 1 | `tools/bench/bench run rtl-run --md` | compile 0.0058 s; start-up 0.0023 s; simulate 0.301 s (0.29 s to 0.322 s); end to end 0.309 s (0.299 s to 0.33 s) | S5 | Icarus: simulate 0.301 s, end to end 0.309 s; iapyx not yet measured, no ratio | 2026-12-15 |
| rtl-run: mulacc-pipelined | seed 1: 40000 operations from a 32-bit xorshift generator, a bubble when the low byte of the generator is zero, about one in 256 | B1 | T1 | R-v, `-Wno-fatal` | 1 | `tools/bench/bench run rtl-run --md` | compile 3.94 s; start-up 0.0013 s; simulate 0.0237 s (0.0235 s to 0.0265 s); end to end 3.96 s (3.96 s to 3.97 s) | S5 | Verilator: simulate 0.0237 s, end to end 3.96 s; iapyx not yet measured, no ratio | 2026-12-15 |
| gate-level-sdf: gate-bank | seed 1: 2000 cycles of a 10 ns clock, the enables from a 64-bit xorshift generator every eighth cycle | B2 | T2 | R-i, `-gspecify -ginterconnect` | 1 | `tools/bench/bench run gate-level-sdf` | compile 0.0478 s; start-up 0.002 s; simulate 1.57 s (1.55 s to 1.6 s); end to end 1.62 s (1.6 s to 1.65 s) | S5 | Icarus: simulate 1.57 s, end to end 1.62 s; iapyx not yet measured, no ratio | 2026-12-15 |
| gate-level-sdf: gate-counter | the corpus testbench: reset, 20 enabled cycles, 2 idle | B1 | T1 | R-i, `-gspecify -ginterconnect` | 1 | `tools/bench/bench run gate-level-sdf --md` | compile 0.0053 s; start-up 0.0021 s; simulate 0.002 s (0.0016 s to 0.0024 s); end to end 0.0094 s (0.009 s to 0.0098 s) | S5 | Icarus: simulate 0.002 s, end to end 0.0094 s; iapyx not yet measured, no ratio | 2026-12-15 |
| regression: mulacc-pipelined | 100 tests, seeds 1 to 100, one process per test: each 40000 operations | B1 | T1 | R-i | 8 | `tools/bench/bench run regression --jobs 8 --md` | compile 0.005 s; start-up 0.0022 s; regression wall 4.85 s (4.76 s to 4.96 s), 0.0485 s per test (0.0476 s to 0.0496 s); 37.9 s for the same tests one after another; end to end 4.86 s (4.77 s to 4.97 s) | S5 | Icarus: end to end 4.86 s, 0.0485 s per test; iapyx not yet measured, no ratio | 2026-12-15 |
| regression: mulacc-pipelined | 100 tests, seeds 1 to 100, one process per test: each 40000 operations | B1 | T1 | R-v8, `-Wno-fatal` | 8 | `tools/bench/bench run regression --jobs 8 --md` | compile 4.05 s; start-up 0.0013 s; regression wall 0.464 s (0.449 s to 0.469 s), 0.0046 s per test (0.0045 s to 0.0047 s); 3.56 s for the same tests one after another; end to end 4.51 s (4.5 s to 4.52 s) | S5 | Verilator: end to end 4.51 s, 0.0046 s per test; iapyx not yet measured, no ratio | 2026-12-15 |
| regression: crc32-stream | 100 tests, seeds 1 to 100, one process per test: each 8000 bytes | B1 | T1 | R-i | 8 | `tools/bench/bench run regression --jobs 8 --md` | compile 0.0054 s; start-up 0.0022 s; regression wall 9.24 s (8.95 s to 10.2 s), 0.0924 s per test (0.0895 s to 0.102 s); 71.4 s for the same tests one after another; end to end 9.25 s (8.95 s to 10.2 s) | S5 | Icarus: end to end 9.25 s, 0.0924 s per test; iapyx not yet measured, no ratio | 2026-12-15 |
| regression: crc32-stream | 100 tests, seeds 1 to 100, one process per test: each 8000 bytes | B1 | T1 | R-v8, `-Wno-fatal` | 8 | `tools/bench/bench run regression --jobs 8 --md` | compile 4.09 s; start-up 0.0013 s; regression wall 0.769 s (0.754 s to 0.787 s), 0.0077 s per test (0.0075 s to 0.0079 s); 5.93 s for the same tests one after another; end to end 4.86 s (4.84 s to 4.88 s) | S5 | Verilator: end to end 4.86 s, 0.0077 s per test; iapyx not yet measured, no ratio | 2026-12-15 |

The commands were run with `IAPYX_CORPUS_HOME` pointed at a scratch
directory; the default location gives the same records, since every design
of the three benchmarks is vendored except `picorv32-ez`, which `run` fetches
at its pin.

The `gate-bank` record is from a second session (B2, T2). Its testbench's
generator seeding changed after the first one
([`gen.py`](../corpus/designs/gate-bank/gen.py): the seed had been truncated
out of its own seeding), so the record was measured again at that commit
instead of being left to describe the earlier stimulus; its command prints
the JSON report, conditions included, that the row was read from.

## What is timed

The spans are those of the Timed span field, and the reference runner
([`tools/bench/bench`](../tools/bench/README.md#what-is-timed)) measures
each one on its own clock:

1. **Compile**: the reference's compile command from an empty build
   directory, so the compile is always cold. For Verilator this is the
   whole model build, the C++ compile included; for Icarus it is the
   elaboration to the `vvp` program. A compiled simulator pays at compile
   what an interpreter pays at run, which is why the end-to-end span is
   always published and a ratio is stated for the span it was taken over.
2. **Start-up**: the same recipe on an empty top module that calls
   `$finish` at time zero. It is the simulator's fixed cost per process, and
   the number that multiplies in a regression of short tests. It is
   measured once per reference and used by every record of that run.
3. **Simulate**: the simulator process alone, less the start-up median.
   For a design whose simulate span is at the resolution of the clock, as
   `gate-counter`'s 2 ms is here, the simulate span says so and the record
   is read on its end-to-end span.
4. **End to end**: the compile added to one run. For a regression, the
   compile added to the wall time of the whole regression, from the first
   process started to the last result written; the per-test time and the
   time the same tests take one after another are published beside it.

Every span is wall-clock time of the simulator process as the operating
system reports it to the runner, which starts the clock before it spawns the
process and stops it when the process has exited and its output is written.
A cocotb bench, when one enters a benchmark, times the Python interpreter
and the cocotb import inside its start-up, which is where they belong.

## Method

1. **Correct before fast.** A run counts only when its results agree with
   the reference under the result comparison in force, which the record
   names. A faster wrong answer is not a result. For the benchmarks here
   the comparison is the bench's own check: the testbench's model of the
   design, its final checksum, and agreement of every checksum between the
   references that ran the design.
2. **One machine, interleaved.** Both sides run on the same machine in one
   session, alternating reference and iapyx, so that heat, background load
   and frequency drift fall on both.
3. **Quiet and pinned.** Record the governor, fix the frequency where the
   machine allows it, and run nothing else. A disturbed run is discarded.
   A machine that shares its cores with other jobs says so in its Hardware
   cell, with the load average before and after; the runner records both.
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
8. **A baseline is not a comparison.** A record with no iapyx number is a
   baseline: it fixes the reference's time and the conditions, and carries
   no ratio. The first iapyx run of a benchmark is measured beside a fresh
   reference run in the same session, not against an older baseline.

## Benchmark: rtl-run

One design, one testbench, one simulator process: the unit of an edit loop.

- **Design set**: `picorv32-ez`, the PicoRV32 core under its `testbench_ez`
  (ISC, fetched at the pin in [`corpus/manifest.toml`](../corpus/manifest.toml));
  and `mulacc-pipelined`, a pipelined multiply-accumulator written here (MIT,
  vendored). Both complete under both references.
- **Stimulus**: the design's own testbench. A design whose testbench takes a
  `+seed=N` plus argument runs seed 1; the single run is the first test of
  the [regression](#benchmark-regression) on the same design.
- **Reference arrangements**: Icarus compiles with `iverilog -g2012 -s <top>`
  and runs `vvp`; Verilator builds with `verilator --binary --timing` and
  runs the model, in each case with the design's `build_args` from the
  manifest. One thread for the simulation, `-j 2` for a Verilator model
  build. The two references are the oracles, so both are run and their
  checksums must agree.
- **What counts**: the process exits with status 0 after the bench finished:
  a `$finish` for a plain testbench, a `PASS seed=1 ... checksum=` line for
  a seeded one.

## Benchmark: gate-level-sdf

A gate-level netlist simulated with its SDF delays annotated: the slowest
job in an open flow.

- **Design set**: `gate-bank`, 64 of the enabling counters of `gate-counter`
  side by side as one flat netlist of 768 cells with one SDF file, written
  here by [`gen.py`](../corpus/designs/gate-bank/gen.py) (MIT, vendored);
  and `gate-counter`, 12 cells (MIT, vendored). Both carry the delays of a
  generic gate library, [`corpus/designs/README.md`](../corpus/designs/README.md):
  interconnect, gate, clock-to-Q and recovery delays as whole picoseconds
  against a 10 ns clock. Any corpus entry with `level = gate` and an `sdf`
  file joins the set by being named in
  [`benchmarks.toml`](../tools/bench/benchmarks.toml).
- **Stimulus**: the testbench annotates the SDF file onto the design with
  `$sdf_annotate` and clocks it for 2000 cycles (`gate-bank`, the enables
  from a seeded generator, seed 1) or through its reset and 22 cycles
  (`gate-counter`). The first counter's outputs are logged with the time
  they changed, so the annotated delays show in the log.
- **Reference arrangements**: Icarus with `-gspecify -ginterconnect`, which
  applies the `IOPATH` and interconnect delays and reports the timing checks
  as unsupported. It is the only reference: Verilator 5.054 has no SDF
  annotation and ignores `$sdf_annotate` and the specify blocks, so its run
  of these designs carries no timing and is not one of this benchmark.
- **What counts**: the bench completes and the log carries no `SDF ERROR`
  line, since Icarus drops a delay it cannot annotate, exits 0 and says so
  only there.

`gate-counter` is in the set as the small end: its simulate span is at the
resolution of the clock, where start-up and compile are the whole of the
end-to-end time. `gate-bank` is the workload a ratio on this benchmark is
taken over.

## Benchmark: regression

One design under many tests, each its own simulator process, with every core
busy: how a test suite runs today, and the arrangement the batched runner
of the epic is measured against.

- **Design set**: `mulacc-pipelined` and `crc32-stream`, a byte-stream
  CRC-32 with a Galois scrambler; both written here (MIT, vendored), both
  with a self-checking testbench whose `+seed=N` plus argument selects the
  stimulus from a xorshift generator, so one seed is one test and the same
  seed gives the same stimulus in any simulator.
- **Stimulus**: 100 tests, seeds 1 to 100, on one design.
- **Reference arrangements**: the design is compiled once; then one process
  per test, `--jobs` at a time with a worker taking the next seed as it
  frees, every core the machine has busy. The record names the number of
  workers and what a core is on that machine; on B1 it is eight workers on
  the eight physical cores. Both references run it, one thread each, and
  every test's checksum must agree between them. The time the same 100
  tests take one after another is published beside the parallel time, as
  the serial cost of the arrangement.
- **What counts**: every test exits with status 0 after its `PASS seed=N
  ... checksum=` line, and each seed keeps its checksum across the samples.

## Fairness between the references

Icarus Verilog and Verilator are the oracles, and a record says which one
it compares against. Where a reference cannot run a workload, the record
names the one that could and says why the other could not, as the
gate-level records do for Verilator. A reference is a pinned build, the
same build that CI and local runs use, and its version text goes in the
record. Neither reference is run with a thread count or an option it would
not have in a user's own flow: the options are the design's own recipe and
the pinned defaults, and the record names them.

## Reporting the hardware

Copy what the machine says rather than its marketing name: the CPU model
and core count, the memory, the operating system and kernel, and the
governor setting during the run. For iapyx, copy `rustc -Vv`. The runner
gathers these from `/proc` and from the references' own version commands,
so a record's cells are what the machine reported at the time of the run
and not what was remembered afterwards.

## The reference runner

[`tools/bench/bench`](../tools/bench/README.md) runs the three benchmarks
as they are defined in [`tools/bench/benchmarks.toml`](../tools/bench/benchmarks.toml):
the designs, the references and the test count of the regression. It
compiles through the corpus recipe, times the spans above, checks that a
run counts, and prints a record as JSON with its conditions or as a row
for the results table with `--md`. A baseline is reproduced by running the
record's command on the record's kind of machine: the spans agree within
the spread the record names, and the checksums agree exactly.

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

A benchmark is defined twice, and the two must agree: here, in a section of
its own with the design set, the stimulus, the reference arrangements and
anything else a reader needs to reproduce it; and in
[`tools/bench/benchmarks.toml`](../tools/bench/benchmarks.toml), which the
runner reads. Its designs are entries of
[`corpus/manifest.toml`](../corpus/manifest.toml), and a design written
here for it is vendored under `corpus/designs/` with its licence. The
records it produces go in the results table, for at least two designs;
`iapyx/tests/docs.rs` fails on a benchmark without its section or with
records for fewer designs.
