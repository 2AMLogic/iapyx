# Result comparator

Compares two simulation runs of one design and exits non-zero naming the
first divergence: the value change dumps signal by signal at each time
with four-state values, the `$display` output line by line under a
normalisation list, and the exit status and the `$finish` time. The
rules, and the record of what the two references do with the corpus
designs, are in [`docs/comparison.md`](../../docs/comparison.md).

| Path | What it is |
|---|---|
| [`src/vcd.rs`](src/vcd.rs) | The reader for the four-state VCD format of IEEE 1364-2005 clause 18 |
| [`src/waveform.rs`](src/waveform.rs) | Two dumps compared under the end-of-time-step rule |
| [`src/text.rs`](src/text.rs) | Two logs compared under the normalisation list |
| [`src/finish.rs`](src/finish.rs) | The `$finish` time, read from what the simulators print |
| [`src/main.rs`](src/main.rs) | The `result-compare` command |
| `tests/` | The rules on dumps and logs written here, and the two references on one design |
| `tests/designs/` | That design: a counter, its testbench and the dump wrapper both references run |

It takes no part in a run. It has no dependency outside the standard
library; its tests add `rustix` on Unix, for the execute check of the
`PATH` lookup they share with the differential suites.

## Usage

```sh
cargo run -p result-compare -- --vcd reference.vcd actual.vcd --log reference.log actual.log --exit 0 0
cargo run -p result-compare -- --list dump.vcd
```

```
usage: result-compare [options] --vcd <reference.vcd> <actual.vcd>
                     [--log <reference.log> <actual.log>] [--exit <reference> <actual>]
       result-compare --list <file.vcd>

  --vcd <reference.vcd> <actual.vcd>  the value change dumps, compared signal by signal at
                                      each time with four-state values
  --log <reference.log> <actual.log>  the $display output, compared line by line under the
                                      normalisation list; the $finish time is read from both
                                      logs when the simulator prints it
  --exit <reference> <actual>         the exit statuses of the two runs
  --intersection                      compare only the signals both dumps declare, instead of
                                      requiring every signal of either dump in the other
  --known-only                        compare a signal only at the times the reference value has
                                      no x or z bit, for a two-state run beside a four-state one
  --no-normalise                      compare the logs byte for byte
  --no-simulator-lines                keep the lines the simulators print themselves
  --ignore-line <text>                drop the log lines that contain <text> (repeatable)
  --replace <from>=<to>               replace <from> with <to> in every log line (repeatable)
  --all                               name every divergence, not only the first
  --list <file.vcd>                   list the signals and the time span of one dump
  --json                              print the report as JSON
  -h, --help                          print this help
```

A run that compares equal prints one line:

```
equal: 3 signals over 6 time steps over 0 fs to 25000000 fs; 2 log lines; $finish at 82000 (1ps) and 82ns; exit status 0 and 0
```

A perturbed copy names the signal and the time:

```
divergence: waveform: tb.dut.q at time 25000 (1ps): reference 0010, actual 0011
```

## Exit codes

| Code | Meaning |
|---|---|
| 0 | The runs compare equal |
| 1 | A divergence was found; the first one is named (`--all` names every artifact's) |
| 2 | Usage error, or a file that cannot be read or parsed |

## Getting a dump from the references

Neither reference dumps a design whose testbench does not call
`$dumpvars`, and a testbench of the corpus is never edited. The wrapper
in [`tests/designs/counter/top.v`](tests/designs/counter/top.v) is the
way around it: a top module written here instantiates the testbench
without ports and calls `$dumpfile` and `$dumpvars` on itself. Compiled
as the root by both references, it gives the two dumps the same
hierarchy (`iapyx_top.tb_i...`), under the design's own testbench.
`tools/corpus/corpus compare` writes one per design.

## Tests

```sh
cargo test -p result-compare
```

`tests/oracle.rs` runs the two references on the counter design when
`iverilog`, `vvp` and `verilator` are executable on the PATH, and prints
`SKIP` otherwise. To run it against the pinned builds:

```sh
PATH="$PWD/tools/oracle:$PATH" cargo test -p result-compare --test oracle -- --nocapture
```

The other test files need no simulator.

Each directory of fixtures a test writes is `result-compare-<tag>-<pid>`
under the system temporary directory, owned for the length of the test by
the `Scratch` of [`tools/oracle/scratch.rs`](../oracle/scratch.rs), which
[`tests/common/mod.rs`](tests/common/mod.rs) includes: a directory an
earlier run left there is removed first, and the directory is removed when
the test ends, unless `IAPYX_DIFF_KEEP` is set to any value, which keeps it
for inspection and prints `keeping <path>`. The directory the two
references are built in is made once per test process and is not removed.

## Licence boundary

The reader is written from the standard's format description and from
dumps the references produced as external programs. Nothing is copied
or translated from the source of Icarus Verilog, Verilator or GTKWave
([`CONTRIBUTING.md`](../../CONTRIBUTING.md)). The design and the wrapper
under `tests/designs/` are written in this repository.
