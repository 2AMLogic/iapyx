# Conformance runner

Runs the public SystemVerilog conformance suite,
[sv-tests](https://github.com/chipsalliance/sv-tests), against a simulator
command line and records an outcome per test, tagged with the IEEE 1800
clause the test covers. The suite is fetched at a pinned revision into a cache
directory outside the tree; no test file is ever committed here. Both
reference simulators have a committed baseline under [`baselines/`](baselines),
so a feature lands against a known pass rate per clause.

| Path | What it is |
|---|---|
| [`conformance`](conformance) | The one script: fetch, select, run, summarise |
| [`../pinned.py`](../pinned.py) | The pin-file line reader, and the pinned-archive download, digest check and safe unpack, that the fetching tools share; [`tools/tests`](../tests) tests it |
| [`../module_loader.py`](../module_loader.py) | The loader that runs a tool script as a module, by path; every tool that needs another one takes it from here, and [`tools/tests`](../tests) tests it |
| [`../timed_process.py`](../timed_process.py) | The simulator command run under its time limit, in a session of its own and killed with the processes it started when the limit passes; [`tools/corpus`](../corpus/README.md) runs through it too, and [`tools/tests`](../tests) tests it |
| [`suite.toml`](suite.toml) | The one file the suite's revision lives in: `revision`, `url`, `sha256` and `licence` |
| [`baselines/`](baselines) | A summary per reference simulator, produced by the commands below |
| `tests/` | Unit and end-to-end tests for the script; they need no network and no real simulator |

## Requirements

Python 3.8 or newer. The `iverilog` and `verilator` presets run the pinned
references through [`tools/oracle`](../oracle/README.md), so they need
`tools/oracle/oracle ensure` to have built them. A simulator given as command
templates needs nothing from this repository but the script.

## Usage

```sh
tools/conformance/conformance pin                        # the pinned revision
tools/conformance/conformance fetch                      # download, verify, unpack
tools/conformance/conformance path                       # where it was unpacked
tools/conformance/conformance list                       # the tests a run selects
tools/conformance/conformance list --json                # the same, with what a run gives a simulator
tools/conformance/conformance run --simulator iverilog   # run them, print the table
tools/conformance/conformance run --simulator verilator \
    --summary tools/conformance/baselines/verilator.json # and write a summary
tools/conformance/conformance summarize results.json     # the table of a results file
```

`run` fetches the suite first when it is not cached yet, so one command runs
the suite against a simulator. Progress goes to stderr, one line per test;
the table goes to stdout, one row per IEEE chapter (illustrative rows):

```
| Chapter | Title | Tests | Pass | Fail | Unsupported | Timeout | Pass rate |
|---|---|---|---|---|---|---|---|
| 7 | Aggregate data types | 92 | 90 | 0 | 2 | 0 | 97.8% |
| 9 | Processes | 6 | 5 | 0 | 1 | 0 | 83.3% |
| All | | 98 | 95 | 0 | 3 | 0 | 96.9% |
```

Pass rate is passes over tests run.

### Selecting tests

Every option below applies to `list` and `run` alike.

| Option | Effect |
|---|---|
| `--type STAGE` | Tests whose `:type:` names the stage. The default is `simulation`, the tests the suite marks for simulators; `all` runs every test; several stages may be given. |
| `--tag TAG` | Tests carrying the tag. A clause number (`5.7.1`) is a tag; so is a topic (`uvm`). |
| `--chapter N` | Tests of one IEEE chapter. |
| `--match REGEX` | Tests whose name matches. |
| `--shard I/N` | The I-th of N equal parts of the selection, in path order, so a long run spreads over jobs. |

A test with no `:type:` line is treated as `parsing` and `elaboration`, so
it is not in the default `simulation` selection; `--type all`, `--type
parsing` or `--type elaboration` selects it.

`list --json` prints the same selection as one JSON array, a record per test
with the columns of the listing and what a run gives a simulator for it: the
files, the include directories, the defines, the top module (`null` when the
test declares none) and each tool's `runner_<tool>_flags`, as the runner
resolved them. A harness that runs the selection itself reads the records
instead of reading the suite's metadata a second time.

Tests that need a library the suite archive does not carry are not run; the
selection line on stderr says how many and which library. At the pinned
revision that is the UVM library, which the suite keeps in a submodule: those
tests run once a checkout with its submodules is passed as `--suite DIR`.

### Presets and templates

`--simulator iverilog` and `--simulator verilator` are presets: the pinned
references with the flags a simulation of these tests needs. Icarus Verilog is
compiled with `-g2012` and run with `vvp`; Verilator builds a model with
`--binary --timing -Wno-fatal -j <build-jobs>` and runs it. Both pass each
test's `-I`, `-D` and `runner_<name>_flags` metadata, and Verilator takes the
top module from the test's `:top_module:`, else a module named `top`, else
the first module.

Any other simulator is given as command templates; `--build` is optional:

```sh
tools/conformance/conformance run \
    --build 'mysim -o {work}/a.out {sources}' \
    --run '{work}/a.out' --name mysim
tools/conformance/conformance run --run 'mysim {file} +incdir+{include}' --name mysim
```

| Placeholder | Expands to |
|---|---|
| `{sources}` | Every file of the test |
| `{file}` | The test's own file |
| `{include}` | Its include directories; write `-I{include}` to flag each |
| `{defines}` | Its defines as `NAME=VALUE`; write `-D{defines}` |
| `{tool_flags}` | The test's `runner_<name>_flags`, given `--name` |
| `{top}` | The top module, `top` when none is declared |
| `{name}` | The test's name |
| `{work}` | A scratch directory for the test |

A placeholder that lists several values becomes one argument per value, and
an empty list drops the argument. Templates are split by shell quoting rules
and never passed through a shell; an executable named relative to the
repository root is looked up from where the runner was started, not from the
test's scratch directory. `--version-command` records the simulator's
version in the results; `--unsupported-regex` adds a pattern that marks a
failing step as unsupported. `--unsupported-exit STATUS` names an exit
status, from 1 to 255, that marks one: a step that exits with it is
unsupported whatever it printed, and any other nonzero exit is read as
without the option. A simulator that keeps one exit status for what it does
not support yet then needs no pattern, which would follow the wording of its
messages and could match a file name or text quoted from the source. The
results record both under `options`, the patterns as `unsupported` and the
status as `unsupported_exit`, `null` when none is named.

### What an outcome means

| Outcome | The simulator |
|---|---|
| `pass` | Did what the test asks of it: a test that should pass was accepted and its simulation ended cleanly; a test that `:should_fail_because:` declares illegal was rejected. |
| `fail` | Ran a test that should pass and it did not end cleanly: a nonzero exit, a `$stop`, or an `:assert:` line that read false. Also a test that should fail and was accepted. |
| `unsupported` | Could not build the test, or said it cannot support it: in what a failing step printed, or by the exit status `--unsupported-exit` names. |
| `timeout` | Exceeded `--build-timeout` or the test's `:timeout:` (`--timeout` when it names none). |

A simulator that is killed by a signal never passes a test, whichever phase
it died in. The results also record what was *observed*: `accepted`,
`rejected`, `stopped`, `asserted-false`, `unsupported`, `timeout` or
`crashed`, with the phase and exit status that decided it, so a pass by
rejection can be told from a pass by simulation.

### Results and summaries

`--out FILE` writes the results document, `--summary FILE` the summary:
the same without the host, the elapsed time and each test's command and
output tail. `summarize FILE` prints either one's table, or `--json` for the
summary. Both are JSON:

| Field | What it holds |
|---|---|
| `suite` | The suite's name, revision, archive digest and licence |
| `simulator` | Its name, version text and command shapes |
| `command`, `selection`, `options`, `date` | What was run, on which tests, how |
| `counts` | Tests in the suite, selected, and excluded by type, library or filter |
| `outcomes`, `observed` | Totals per outcome and per observation |
| `chapters`, `clauses` | Counts per IEEE chapter and per clause, with titles where the suite names them |
| `tests` | One record per test: path, clause, tags, type, expectation, outcome |

The summary carries nothing that varies between two runs of the same
revision, so a committed baseline diffs cleanly.

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `IAPYX_CONFORMANCE_HOME` | `$XDG_CACHE_HOME/iapyx/conformance`, else `~/.cache/iapyx/conformance` | Where archives and unpacked suites live |
| `IAPYX_CONFORMANCE_PIN` | `suite.toml` next to the script | Another pin file; the tests use it |
| `IAPYX_CONFORMANCE_JOBS` | `2` | Tests run at once (`--jobs`) |
| `IAPYX_CONFORMANCE_IVERILOG`, `IAPYX_CONFORMANCE_VVP`, `IAPYX_CONFORMANCE_VERILATOR` | The `tools/oracle` wrappers | Other binaries for the presets |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Every selected test has a result; with `--strict`, every one passed |
| 1 | `--strict` and a test did not pass |
| 2 | Usage error: an unknown stage, simulator, placeholder or shard |
| 3 | The pin file is missing or malformed (the message names the line) |
| 4 | The archive could not be downloaded, its SHA-256 differs, or one of its members is unsafe to unpack |
| 5 | The simulator cannot be run |

## Baselines

[`baselines/iverilog.json`](baselines/iverilog.json) and
[`baselines/verilator.json`](baselines/verilator.json) are the summaries of
the default `simulation` selection (`selection.types` is `["simulation"]` in
each) against each pinned reference, produced from the repository root with:

```sh
tools/conformance/conformance run --simulator iverilog --summary tools/conformance/baselines/iverilog.json
tools/conformance/conformance run --simulator verilator --summary tools/conformance/baselines/verilator.json
tools/conformance/conformance summarize tools/conformance/baselines/iverilog.json
```

Each records the suite revision, the simulator's version text, the command
and the day it ran. `tests/test_baselines.py` fails when a baseline names
another revision than `suite.toml`, so moving the pin regenerates both.

### The preprocessor's tests

The tests tagged `preprocessing` need no simulation: one passes when the
simulator accepts it and, for a test that `:should_fail_because:` declares
illegal, when it rejects it. `iapyx-preproc` runs that selection with its
preprocessed text written to a file, never to stdout, where the runner would
read the `:assert:` strings of the source as assertions:

```sh
cargo build -p iapyx-preproc
tools/conformance/conformance run --type preprocessing --name iapyx-preproc --strict \
    --run "target/debug/iapyx-preproc -o {work}/pp.v -I{include} -D{defines} {file}"
```

At the pinned revision all 100 pass; the `pinned-oracles` CI job runs this
after fetching the suite. The same selection through `iverilog -E` and
`verilator -E` passes 98 and 96. The pass rate of iapyx by clause, and its
change from report to report, is kept in
[`docs/status.md`](../../docs/status.md) by
[`tools/status`](../status/README.md).

### The front end's tests

The tests typed `parsing` and `elaboration` need no simulation either. The
`iapyx` command takes a test's files through preprocessing, parsing and
elaboration as one design and stops after the stage it is asked for, so
each selection runs through it with the stage of its type:

```sh
cargo build -p iapyx
tools/conformance/conformance run --type parsing --name iapyx --unsupported-exit 3 \
    --run "target/debug/iapyx --stop-after parsing -I{include} -D{defines} {sources}"
tools/conformance/conformance run --type elaboration --name iapyx --unsupported-exit 3 \
    --run "target/debug/iapyx --stop-after elaboration -I{include} -D{defines} {sources}"
```

`iapyx` exits 0 for a design it accepts, 1 for one it rejects and 3 when at
least one of the errors is a construct it does not read yet, whatever other
errors come with it; `--unsupported-exit 3` reads that status, so neither
run takes an `--unsupported-regex`. A test the suite expects to be accepted
is then `unsupported` when it waits on such a construct and a `fail` when
iapyx rejects it. Neither run is `--strict`: elaboration does not read every
construct yet, and what it reads is tracked by language section in
[`docs/elaboration-coverage.md`](../../docs/elaboration-coverage.md). The
pass rate of iapyx by clause for both stages, and its change from report to
report, is kept in [`docs/status.md`](../../docs/status.md) by
[`tools/status`](../status/README.md).

### Elaboration's tests

The tests typed `elaboration` that carry the tags of IEEE 1800 §6.20.2 to
§6.20.6 and of §13.4.3 are the elaboration conformance of `iapyx`, recorded
in [`docs/elaboration-conformance.md`](../../docs/elaboration-conformance.md).
Elaboration is a library entry point, so its test runs it in-process and takes
the selection and each test's inputs from the records of `list --json`; the
references it runs itself, each stopped before simulation: Icarus Verilog
with `iverilog` alone, Verilator with `--lint-only`.

```sh
tools/conformance/conformance list --json --type elaboration \
    --tag 6.20.2 --tag 6.20.3 --tag 6.20.4 --tag 6.20.5 --tag 6.20.6 --tag 13.4.3
cargo test -p iapyx --test elaboration_conformance -- --nocapture
```

The elaboration test fetches the pinned suite on a cold cache. The
`pinned-oracles` CI job fetches the suite first and runs the second command
with `IAPYX_REQUIRE_ORACLES`, which makes an unavailable suite or reference
a test failure.

## Moving the pin

1. Pick the commit and download its archive:
   `https://github.com/chipsalliance/sv-tests/archive/<commit>.tar.gz`.
2. Change `revision`, `url` and `sha256` in `suite.toml` together;
   `sha256sum <archive>` gives the digest. The revision is a commit, never a
   branch or a tag.
3. Run both baseline commands above, then
   `python3 -m unittest discover -s tools/conformance/tests` and commit.

A pin is a commit because a commit's archive does not change under it. The
digest is still checked before anything is unpacked.

## CI

[`.github/workflows/oracles.yml`](../../.github/workflows/oracles.yml) runs
on every pull request and on `main`. After building the references it runs
the tests above, fetches the pinned suite, runs the syntax parser's
conformance test and then runs one small chapter through both references
with `--strict`, so a change to the runner, a pin or a reference that breaks
the path from fetch to classification fails there. The conformance test is
the step `Run the syntax parser's conformance test against the pinned suite`:
`cargo test -p iapyx-syntax --test conformance -- --nocapture` with
`IAPYX_REQUIRE_ORACLES=1`, so a missing `iverilog` or an unfetched suite
fails the test instead of skipping it, and an `iverilog` that reports
another version than the pinned one fails it too. `WorkflowTest` in
[`tests/test_baselines.py`](tests/test_baselines.py) fails when that step
leaves the workflow or loses the variable, and holds the step `Run
elaboration's conformance test against the pinned suite`, which runs the
elaboration test above, the same way.

## Licence boundary

The suite is ISC and is in the sources register
([`docs/sources.md`](../../docs/sources.md)); running it against a simulator
is what [`CONTRIBUTING.md`](../../CONTRIBUTING.md) allows. Its archive is
fetched into `IAPYX_CONFORMANCE_HOME` and never committed, and nothing here
is copied or translated from it. What the runner takes from the suite is its
documented conventions, cited where used: the `:name:`, `:tags:`, `:type:`
and `:should_fail_because:` metadata lines, the `:assert:` output that a
self-checking test prints, and the `conf/runners/libs.json` list of libraries
a tag needs. A copyleft suite is never read to write an adapter for it: it
would be fetched by pinned reference and run as external programs, under the
spec route in `CONTRIBUTING.md`.

The tests hold the tree to this: no tracked `.sv` or `.svh` file, except under
`site/presets/`, which holds the web workbench's own demo sources. Another
first-party location is added to `FIRST_PARTY_SV` in
[`tests/test_baselines.py`](tests/test_baselines.py) and named here.
