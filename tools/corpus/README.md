# Design corpus tool

One script that fetches, verifies and runs the designs of
[`corpus/manifest.toml`](../../corpus/README.md) under the pinned reference
simulators.

| Path | What it is |
|---|---|
| [`corpus`](corpus) | The one script: `fetch`, `verify`, `list`, `sizes`, `run`, `ci`, `measure`, `compare` |
| [`../pinned.py`](../pinned.py) | The pinned-archive download, digest check and safe unpack that the fetching tools share; [`tools/tests`](../tests) tests it |
| [`../module_loader.py`](../module_loader.py) | The loader that runs a tool script as a module, by path; every tool that needs another one takes it from here, and [`tools/tests`](../tests) tests it |
| [`../timed_process.py`](../timed_process.py) | The simulator command run under its time limit, in a session of its own and killed with the processes it started when the limit passes; [`tools/conformance`](../conformance/README.md) runs through it too, and [`tools/tests`](../tests) tests it |
| [`cocotb_run.py`](cocotb_run.py) | Runs one cocotb bench through `cocotb_tools.runner`, unchanged; writes a dump when the recipe asks |
| [`../cocotb_build.py`](../cocotb_build.py) | What `cocotb_run.py` and [`tools/cocotb-profile`](../cocotb-profile/README.md) share: the cocotb build call, with the recipe's sources, includes, defines, parameters and top, Verilator's `--timing`, and the build directory, rebuild policy and wave setting the caller names; and the reading of the `tests`, `failures` and `errors` a run leaves in `results.xml`; [`tests/`](tests) checks the call both runner entry points make through it, and that one reading |
| [`requirements.txt`](requirements.txt) | What the cocotb benches need, at the versions the manifest was measured with |
| [`../corpus_fixture.py`](../corpus_fixture.py) | The corpus fixtures that the tools' tests share: a design's archive, a manifest entry, a manifest and the fake-simulator install; [`tools/bench`](../bench/README.md)'s tests load it too |
| `tests/` | Unit and end-to-end tests for the script; they need no network and no real simulator |

## Requirements

Python 3.11 or newer (`tomllib`). `fetch` needs the network; `run` and `ci`
need the pinned references of [`tools/oracle`](../oracle/README.md) on the
PATH the oracle resolves, and the cocotb benches need a Python with
`requirements.txt` installed (`--python` or `IAPYX_CORPUS_PYTHON`).

## Usage

```sh
tools/corpus/corpus list [--ci|--level rtl|--testbench cocotb|--completes] [--json]
tools/corpus/corpus fetch [DESIGN...] [--json]    # download, verify, extract
tools/corpus/corpus verify [DESIGN...] [--json]    # pins, files and sizes on disk
tools/corpus/corpus sizes [DESIGN...]              # lines or cells to write into the manifest
tools/corpus/corpus run [DESIGN...] [--sim icarus|verilator|both] [--ci] [--repeat N] [--timeout S] [--json]
tools/corpus/corpus ci [--min N]                   # the ci subset, requiring N under both
tools/corpus/corpus measure                        # everything, as JSON
tools/corpus/corpus compare [DESIGN...] [--ci] [--strict|--intersection] [--python PATH] [--json]
                                                    # the two references on a design, compared
```

A design **completes** under a reference when the simulator exits with
status 0 after the bench finished: a Verilog testbench reached `$finish`,
or a cocotb bench ran at least one test with no failure and no error. `run`
exits 1 when a selected design does not complete and names the log.
`--manifest PATH` (or `IAPYX_CORPUS_MANIFEST`) reads another manifest; the
tests use it.

`compare` runs a design under both references and compares the two runs
with [`tools/result-compare`](../result-compare/README.md): the dumps
signal by signal, the logs and the `$finish` time, under the rules of
[`docs/comparison.md`](../../docs/comparison.md). `--known-only` is
passed unless `--strict`, because Verilator's two-state start differs
from Icarus's; `--intersection` compares only the signals both dumps
declare. `compare` exits 1 when a reference did not complete or the runs
differ, and prints every design first.

A Verilog testbench runs under the dump wrapper, written into
`build/<name>/compare/<sim>/`: it instantiates the testbench as
`iapyx_top.tb_i` and dumps from it. A cocotb bench names the design as
the top module, so it runs unchanged through
[`cocotb_run.py`](cocotb_run.py) with `"dump": true` in its recipe, and
each reference writes `build/<name>/compare/<sim>/dump.vcd`: Verilator
through the trace main cocotb links into every model (the runner's
`waves` option), Icarus through a dump root added to the design. Both
references run the bench with `COCOTB_RANDOM_SEED=0`, so they drive the
same stimulus. The log compared is the simulator's own log
(`simulator.log`, copied to `output.log`), with `--ignore-line` for the
line that names the simulator and for the rows of the result table,
which carry wall-clock times. The cocotb benches need the Python that
`run` needs (`--python`).

## How a design is run

A Verilog testbench is compiled and simulated the way the design's own
recipe does it, with the pinned binaries: `iverilog -g2012 -s <top>` then
`vvp`, and `verilator --binary --timing -j <jobs>` then the model, with the
entry's `defines`, `includes` and `build_args`. A cocotb bench is built and
run by `cocotb_tools.runner` with the entry's `parameters`, from a recipe
the script writes; the build call is the one of
[`../cocotb_build.py`](../cocotb_build.py), which
[`tools/cocotb-profile`](../cocotb-profile/README.md) makes too, so a
profiled bench is built as the corpus builds it. The bench is never edited,
only the environment around it is set. Every `run` starts from an empty
build directory, so a build time is always a cold build. Every run's log is
kept at `$IAPYX_CORPUS_HOME/build/<name>/<sim>.log` and every build at
`$IAPYX_CORPUS_HOME/build/<name>/<sim>/`.

Every command runs under a time limit taken from `--timeout`. One that
outlives it is killed together with the processes it started, and the design
does not complete. Cancelling the runner with SIGTERM, SIGHUP or SIGINT
also kills its active simulator process groups before the runner exits.
SIGINT then unwinds the runner, so its staging and scratch directories are
removed and it exits with SIGINT's status.

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `IAPYX_CORPUS_HOME` | `$XDG_CACHE_HOME/iapyx/corpus`, else `~/.cache/iapyx/corpus` | Where archives (`dist/`), designs (`designs/`) and builds (`build/`) live |
| `IAPYX_CORPUS_MANIFEST` | `corpus/manifest.toml` | Another manifest |
| `IAPYX_CORPUS_PYTHON` | `python3` | The Python that runs the cocotb benches |
| `IAPYX_CORPUS_JOBS` | `2` | Verilator's parallel build jobs (`-j`) |
| `IAPYX_CORPUS_SIM_BIN` | unset | A directory holding `iverilog`, `vvp` and `verilator` instead of the oracle's; the tests use it |
| `IAPYX_RESULT_COMPARE` | unset | The `result-compare` command for `compare`; else the binary on the PATH, else `cargo run -p result-compare` |

A stamp inside each design directory records a digest of the entry's
source, revision, URL, digest and paths. A changed pin makes the next
`fetch` download and extract again; `verify` fails when a file is missing
or a design's measured size differs from its entry.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | A selected run did not complete, `ci` found fewer than `--min` designs under both references, or `compare` found a reference that did not complete or two runs that differ |
| 2 | Usage error, or an unknown design name |
| 3 | The manifest is missing or malformed (the message names the entry or line) |
| 4 | An archive could not be downloaded, its SHA-256 differs, or a fetched design is not at its pin |
| 5 | The environment lacks something: no oracle script, a Python without cocotb, or a `result-compare` that prints no report |

## CI

[`.github/workflows/corpus.yml`](../../.github/workflows/corpus.yml) runs on
every pull request and on `main`. It restores the pinned references with the
oracle's cache key, installs `requirements.txt`, runs the tests, fetches the
corpus and runs `tools/corpus/corpus ci`, which fails unless at least ten
designs run to completion under both references.

## Licence boundary

The designs are fetched at their pins into `IAPYX_CORPUS_HOME` and never
committed; [`corpus/manifest.toml`](../../corpus/manifest.toml) records each
one's licence from its own notice. The script reads the designs to run them
and writes nothing into the repository. See
[`CONTRIBUTING.md`](../../CONTRIBUTING.md).
