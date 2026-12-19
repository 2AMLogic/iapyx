# Benchmark runner

The reference side of the benchmark protocol in
[`docs/benchmarks.md`](../../docs/benchmarks.md): one script that times the
pinned reference simulators on the benchmark designs and reports every span
and condition a published record needs.

| Path | What it is |
|---|---|
| [`bench`](bench) | The one script: `list` and `run` |
| [`benchmarks.toml`](benchmarks.toml) | The benchmarks as the script runs them: the designs, the references and, for the regression, the number of tests |
| [`../corpus_fixture.py`](../corpus_fixture.py) | The corpus fixtures that the tools' tests share: a design's archive, a manifest entry, a manifest and the fake-simulator install; [`tools/corpus`](../corpus/README.md)'s tests load it too |
| [`../module_loader.py`](../module_loader.py) | The loader that runs a tool script as a module, by path: `bench` loads `tools/corpus/corpus` with it; [`tools/tests`](../tests) tests it |
| [`../timed_process.py`](../timed_process.py) | The simulator command run under its time limit, in a session of its own and killed with the processes it started when the limit passes: `bench` reaches it through `tools/corpus`; [`tools/tests`](../tests) tests it |
| `tests/` | Unit and end-to-end tests for the script; they need no network and no real simulator |

## Requirements

Python 3.11 or newer (`tomllib`). `run` needs the corpus and the pinned
references: the designs it names at their pins
([`tools/corpus`](../corpus/README.md)) and the builds of
[`tools/oracle`](../oracle/README.md). The benchmark designs are vendored,
so nothing is downloaded for them.

## Usage

```sh
tools/oracle/oracle ensure                                   # the pinned references, if not built yet
tools/bench/bench list                                       # the benchmarks, their designs and what runs them
tools/bench/bench run rtl-run                                 # both references, five samples after one warm-up
tools/bench/bench run gate-level-sdf gate-bank              # one design of a benchmark
tools/bench/bench run regression --jobs 8                     # one process per test, eight at a time
tools/bench/bench run rtl-run --md                            # rows for the results table of docs/benchmarks.md
```

`run` prints a JSON report by default: one record per design and reference
with the spans below, and a `conditions` object with the date, the host, the
toolchain, each reference's version banner and options, the thread count, the
command line, the sample count and the load average before and after. With
`--md` it prints the same as rows in the columns of the results table, to be
copied into [`docs/benchmarks.md`](../../docs/benchmarks.md#results).
`--benchmarks PATH` (or `IAPYX_BENCH_BENCHMARKS`) reads another benchmark
table and `--manifest PATH` another corpus manifest; the tests use both.

## What is timed

For each design and reference, in this order:

1. **compile**: the reference's compile command, from an empty build
   directory, through the corpus recipe
   ([`tools/corpus/README.md`](../corpus/README.md#how-a-design-is-run)).
   One sample: a compile is always cold.
2. **start-up**: the same recipe on an empty top module that calls `$finish`
   at time zero, which is the reference's fixed cost per process. Measured
   once per reference and shared by every design of the run.
3. **run**: the simulator process alone, once per sample after the warm-up
   runs are discarded.
4. **simulate**: each run less the start-up median.
5. **end to end**: the compile added to each run. For the regression the
   report also holds `wall`, the time of the whole regression from the first
   process started to the last result written; `per_test`, the wall time over
   the number of tests; and `serial`, the time the same tests take one after
   another. The end-to-end time is the compile added to the wall time.

The regression runs its tests as one process each, `--jobs` at a time (every
core the operating system offers by default), each with `+seed=N` for N from
1 to the number of tests.

A run **counts** only when the bench completed: the simulator exits with
status 0, a seeded bench ends with its `PASS seed=N ... checksum=` line for
the seed it was given, any other ends with `$finish`, and an annotated
gate-level run under Icarus prints no `SDF ERROR` line. A design must keep
one checksum across every sample of a run, the warm-up ones included, and
when two references run the same design their checksums must agree;
otherwise `run` exits 1: a faster wrong answer is not a result.

## Environment

The runner reads the corpus script's variables (`IAPYX_CORPUS_HOME`,
`IAPYX_CORPUS_MANIFEST`, `IAPYX_CORPUS_SIM_BIN`, `IAPYX_CORPUS_JOBS`); the
builds go under `$IAPYX_CORPUS_HOME/build/<design>/<reference>/` and every
log of a run that did not complete beside them. `IAPYX_BENCH_BENCHMARKS`
names another benchmark table.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | A run did not complete, a design's checksum changed between samples, or two references disagree on a design's results |
| 2 | Usage error: an unknown benchmark, a design outside it, or a reference that does not run it |
| 3 | A table or manifest is malformed, or the benchmark table names a design the corpus lacks |
| 4 | An archive could not be downloaded or its SHA-256 differs (from the corpus script) |
| 5 | The environment lacks something: no oracle script, or a reference that does not resolve |

## CI

The runner is not run in CI: a baseline is a measurement on one named
machine, and a shared runner's numbers would be records of that runner. The
tests run there instead (`python -m unittest discover -s tools/bench/tests`),
against fake simulators.

## Licence boundary

The runner only runs the references as external programs, which
[`CONTRIBUTING.md`](../../CONTRIBUTING.md) allows, and reads the designs to
find a `+seed` plus argument. Nothing in iapyx is copied or translated from
either. The benchmark designs written in this repository are under the
repository's MIT licence; see [`corpus/designs/README.md`](../../corpus/designs/README.md).
