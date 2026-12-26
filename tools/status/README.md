# Pass-rate report

One script that measures iapyx against the conformance suite and the design
corpus and writes [`docs/status.md`](../../docs/status.md): the outcome of
each stage of the suite by IEEE clause, the designs that complete under iapyx,
and the change since the previous report. It is the number every later change
to iapyx is read against: a change that moves it publishes a new report.

| Path | What it is |
|---|---|
| [`status`](status) | The one script: measure, compare with the previous report, write |
| [`status.toml`](status.toml) | The iapyx commands measured: one per stage of the suite iapyx can run, each with the exit status it reads as unsupported when it names one, and the two a Verilog testbench is given |
| [`../conformance`](../conformance/README.md) | The suite runner the stages go through |
| [`../corpus`](../corpus/README.md) | The corpus: its manifest is the list of designs, its fetch and recipe run them |
| `tests/` | Unit and end-to-end tests for the script; they need no network and no real simulator |
| [`../../.github/workflows/status.yml`](../../.github/workflows/status.yml) | The job that regenerates the report on `main` and publishes it |

## Requirements

Python 3.11 or newer (`tomllib`), and the commands `status.toml` names built:
`cargo build --workspace`. The suite is fetched by the runner the first time a
stage is run or listed, and the designs of the corpus only when a Verilog
testbench has a command to run.

## Usage

```sh
cargo build --workspace
tools/status/status --out docs/status.md
```

The script prints an account of what it measured and whether the report
moved, and exits `0` when it wrote the report and `10` when it found the
report unchanged (never `1`, which is what a crash exits with). `--previous FILE` names the report to compare with (default: the file
`--out` names), `--revision SHA` the commit measured (default: `HEAD`; its
date is the report's), `--config PATH` the commands (`IAPYX_STATUS_CONFIG`,
else `status.toml` next to the script), `--manifest PATH` the corpus manifest
(`IAPYX_CORPUS_MANIFEST`, else `corpus/manifest.toml`) and `--timeout SECONDS`
the limit of each build and run of a design (default: 600). The runner's own
variables apply, `IAPYX_CONFORMANCE_HOME` and `IAPYX_CONFORMANCE_PIN` among
them; the tests use them, and `IAPYX_STATUS_BASELINES` names another
directory of reference baselines.

## What is measured

- **The suite, stage by stage.** A stage with a command in `status.toml` is
  run through `tools/conformance/conformance run --type STAGE --run COMMAND`
  (`--build` too when the entry has one, and `--unsupported-exit STATUS`
  when it names a status), and the report carries its outcome per clause:
  tests, pass, fail, unsupported and timeout, as
  [`tools/conformance`](../conformance/README.md) defines them. A stage
  without a command is reported as not run, with the size of its selection,
  and a test that belongs to no clause is kept under `—`, as the runner
  lists it.
  Today three stages run: the preprocessing stage through `iapyx-preproc`,
  the command the `oracles` workflow gives the same tests, and the parsing
  and elaboration stages through `iapyx --stop-after`, the commands
  [`tools/conformance`](../conformance/README.md#the-front-ends-tests) gives
  them, each reading exit status 3 as unsupported; the simulation stage has
  no command.
- **The corpus, design by design.** Every design of the manifest is a row. A
  Verilog testbench has a command when `[corpus.verilog]` in `status.toml`
  gives a `build` and a `run` template: the design is fetched at its pin by
  [`tools/corpus`](../corpus/README.md) and built and run from an empty
  directory, and it completes when the run exits with status 0 after
  `$finish`, the corpus's rule. Any other end is a failure with its reason. A
  cocotb bench, and a Verilog testbench without a command, are not run.
- **The references, for scale.** The committed records beside iapyx's:
  `tools/conformance/baselines/` for the suite's simulation stage and the
  statuses of the manifest for the corpus, each named at the pin
  [`tools/oracle/pins.toml`](../oracle/pins.toml) holds. Nothing is run under
  the references here.

A command template may use the suite runner's placeholders (`{file}`,
`{sources}`, `{include}`, `{defines}`, `{work}`, ...) and `{target}`, cargo's
target directory. A corpus command is given `{sources}`, `{include}`,
`{defines}`, `{top}` (the manifest's top module), `{name}` and `{work}`; `{file}`
and `{tool_flags}` have no value for a design and are refused when the
configuration is read. The reference counts are part of the record, so a
changed baseline moves the report. `{target}` is `target/`, or
`CARGO_TARGET_DIR` when it is set. The report records the template as written, never the path it resolved to on a machine,
so a report made elsewhere compares equal.

An entry can name the exit status its stage reads as unsupported with
`unsupported_exit`, an integer from 1 to 255, which the tool passes to the
runner's `--unsupported-exit`: a step that exits with it is unsupported
whatever it printed, and any other nonzero exit is read as it is without
the option. Without the key the runner classifies as it does on its own,
and a value that is not such an integer is refused when the configuration
is read, naming the entry and the key. The parsing and elaboration entries
name `3`, the status `iapyx` exits with when an error is a construct it
does not read yet, so a test that waits on such a construct is
`unsupported` where one `iapyx` rejects is a `fail`. Each stage's section
and record name the status it was read with.

## The change since the previous report

The report ends with a record of everything measured, as JSON in an HTML
comment, one line per stage, clause and design. The next run reads it, and
each clause, design and total shows its change: `Δ` in the tables, and a
`Change` column in the summary. The report is written again only when the
record differs from the previous one in anything but the revision and the
date: a push to `main` that moves no number publishes nothing, and the report
on `main` names the commit whose measurement last moved it. The first report
has nothing to compare with and says so.

A new report is therefore due whenever a number moves, and only then. A moved
pin of a reference is such a move, since the report names the pins: the
pull request that moves one regenerates the report with the command above,
among what [`tools/oracle/README.md`](../oracle/README.md#bumping-a-pin)
lists.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | The report moved and was written |
| 2 | Usage error, or a revision that is not a full commit id |
| 3 | `status.toml` or the previous report is malformed (the message names the entry or the line) |
| 4 | The suite or a design could not be fetched |
| 5 | The environment lacks something: `git`, a command's executable, or the suite runner failed |
| 10 | Nothing moved: the previous report stands and nothing was written |

## CI

[`.github/workflows/status.yml`](../../.github/workflows/status.yml) runs
after every push to `main` and by hand. It fetches the suite, builds iapyx,
runs `tools/status/status` and, when the report moved, commits it to the
`status/report` branch and opens one pull request for it, labelled
`loom:review-requested` so the normal review and merge path publishes it; a
pull request already open for the branch is updated in place. When a later
run measures what the report on `main` already says (a revert, say), the
pending pull request is obsolete: the job deletes its head branch, closing
the pull request even when a maintainer opened it manually. This works with
the job's contents-only token as well as with `STATUS_TOKEN`. A push that
changes nothing but `docs/status.md`, the merge of that pull request, does
not run the job again. The tests run with the other tools' tests in
[`oracles.yml`](../../.github/workflows/oracles.yml), on every pull request.

The report reaches `main` through a pull request because the repository's
`required-checks` ruleset lets nothing onto `main` that has not passed its
checks, and the workflow's own `GITHUB_TOKEN` cannot change that. The pull
request needs a token whose pull requests start workflows: the
`STATUS_TOKEN` secret, a GitHub App installation token or a fine-grained
personal access token with `contents: write`, `pull-requests: write` and
`issues: write`, which the label needs. A
pull request opened with `GITHUB_TOKEN` starts its checks only after a person
approves them, so without the secret the job pushes the branch, opens no pull
request, and prints the link to open one by hand.

## Licence boundary

The suite and the designs are fetched at their pins and never committed, and
the report holds counts and names only; see
[`CONTRIBUTING.md`](../../CONTRIBUTING.md).
