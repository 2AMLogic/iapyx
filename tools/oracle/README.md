# Pinned reference simulators

Icarus Verilog and Verilator are the oracles every feature is differentially
tested against. This directory pins them so that a local run and a CI job
build and run the same pair.

| Path | What it is |
|---|---|
| [`pins.toml`](pins.toml) | The one file the versions live in: `version`, `url` and `sha256` per tool |
| [`oracle`](oracle) | The one script that builds, caches and verifies them |
| [`../pinned.py`](../pinned.py) | The pin-file line reader, and the pinned-archive download, digest check and safe unpack, that the fetching tools share; [`tools/tests`](../tests) tests it |
| [`../module_loader.py`](../module_loader.py) | The loader that runs a tool script as a module, by path; every tool that needs another one takes it from here, and [`tools/tests`](../tests) tests it |
| [`pin.rs`](pin.rs) | The check that a simulator on `PATH` reports its pinned version, and the lookups the differential tests share that report a simulator missing from `PATH`: a local run skips it and a run under `IAPYX_REQUIRE_ORACLES` fails. The lookup on `PATH` is one function, which passes over a file that cannot be executed. The value library's, the preprocessor's, the elaboration, name resolution, typing, display formatting, gate evaluator, memory file and user-defined primitive differential tests, the syntax parser's and elaboration's conformance tests and `result-compare`'s test against the references each include the file with `#[path]` |
| `iverilog`, `vvp`, `verilator` | Symlinks that run the pinned binaries through the script |
| [`iverilog.rs`](iverilog.rs) | The compile-and-run sequence (`iverilog -g2012`, then `vvp -n`) that the value library's, the typing's and the gate evaluator's differential tests each include with `#[path]` |
| [`verilator.rs`](verilator.rs) | The build-and-run sequence (`verilator --binary`, then the model) that the value library's, the typing's and the gate evaluator's differential tests each include with `#[path]` |
| [`scratch.rs`](scratch.rs) | The scratch directory for the sources one test generates, at `<temp_dir>/<prefix>-<tag>-<pid>` and removed on drop unless `IAPYX_DIFF_KEEP` is set to any value, that the value library's, the preprocessor's, the elaboration, name resolution, typing, display formatting, gate evaluator, memory file and user-defined primitive differential tests, the preprocessor's own tests, for the includes they read from disk, the syntax parser's and the elaboration's conformance tests, the result comparator's tests and the tests of the `iapyx` command each include with `#[path]` |
| [`strip_comments.rs`](strip_comments.rs) | The text of a test without its comments, a line break kept where one was, that the syntax parser's and the elaboration's conformance tests each include with `#[path]` |
| [`smoke/`](smoke) | A counter design both references run in CI, checked against `expected.txt` |
| [`tests/`](tests) | Unit and end-to-end tests for the script; they need no network and no real simulator |

## Requirements

Python 3.8 or newer, `make`, a C++ compiler, `bison`, `flex`, `gperf` (Icarus
Verilog) and `autoconf` (the Verilator release archive carries no `configure`
script). Verilator's source also includes `FlexLexer.h`, which on Debian and
Ubuntu is not in the `flex` package: install `libfl-dev`. Its build calls
`help2man` for its manual pages. Verilator calls the compiler again whenever
it builds a model.

## Usage

```sh
tools/oracle/oracle ensure            # build what is missing, verify, print what resolved
tools/oracle/oracle ensure --json     # the same, for a program to read
tools/oracle/oracle path verilator    # where the pinned binary is
tools/oracle/oracle smoke             # run smoke/ through both references and compare
tools/oracle/oracle cache-key         # the key CI caches the builds under
tools/oracle/oracle clean             # forget the builds so the next ensure rebuilds

tools/oracle/iverilog -V              # the pinned Icarus Verilog, reporting its version
tools/oracle/vvp counter.vvp          # its runtime
tools/oracle/verilator --version      # the pinned Verilator, reporting its version
```

`ensure` prints one line per tool: its name, the pinned version and the binary
it resolved to. Everything the script builds goes under one directory, so a
second `ensure` is instant:

```
iverilog   <version>  ~/.cache/iapyx/oracle/iverilog-<version>/bin/iverilog
verilator  <version>  ~/.cache/iapyx/oracle/verilator-<version>/bin/verilator
```

The wrappers print exactly what the tool prints and exit with the tool's
status, so a test harness can call them where it would call `iverilog` or
`verilator`.

## How a pin is enforced

1. The source archive is downloaded and its SHA-256 compared with `sha256`
   before anything is extracted. A different archive stops the build.
2. The tool is configured for its final path, built with `make` and installed
   into a staging directory with `DESTDIR`. The staged binary is asked for its
   version (`-V` for `iverilog`, `--version` for `verilator`) before it is
   moved into place, and a build that reports anything other than `version`
   fails there: no install directory and no stamp are left under the wrong
   version's name. A half-finished build is never left where a wrapper can
   find it.
3. The installed binary is asked again for its version and the answer must
   equal `version`. This check runs on every `ensure`, every wrapper call and
   every `smoke`, not only after a build, so a binary that does not match its
   pin is never run.
4. A stamp inside the install directory records a digest of the tool's pins
   and of the build recipe. Changing either makes the next `ensure` rebuild.

Only the version token is compared. Icarus Verilog adds a status and a tag
after the version and Verilator adds a date and a revision (`rev ...`); those
stay in the banner and out of the comparison.

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `IAPYX_ORACLE_HOME` | `$XDG_CACHE_HOME/iapyx/oracle`, else `~/.cache/iapyx/oracle` | Where installs, downloaded archives and build logs live |
| `IAPYX_ORACLE_JOBS` | `2` | Parallel build jobs (`make -j`) |
| `IAPYX_ORACLE_VERBOSE` | unset | `1` also streams build output to stderr |
| `IAPYX_ORACLE_PINS` | `pins.toml` next to the script | Another pins file; the tests use it |

Build logs are written to `$IAPYX_ORACLE_HOME/logs/<tool>-<version>.log`; a
failed build prints their last lines.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | A resolved version differs from its pin, or `smoke` output differs from `expected.txt` |
| 2 | Usage error, or an unknown tool name |
| 3 | The pins file is missing or malformed (the message names the line) |
| 4 | The archive could not be downloaded, its SHA-256 differs, or one of its members is unsafe to unpack |
| 5 | A build, compile or simulation run failed |

## CI

[`.github/workflows/oracles.yml`](../../.github/workflows/oracles.yml) runs on
every pull request and on `main`. It restores `~/.cache/iapyx/oracle` with
`actions/cache` under the key `tools/oracle/oracle cache-key` prints, which is
a digest of `pins.toml` and the build recipe. The `pinned-oracles` job then
runs the helper tests and `tools/oracle/oracle ensure`.

Immediately after `ensure`, the job installs ccache and sets `OBJCACHE=ccache`
so Verilator can reuse compiled runtime objects across models. The job does
not save the ccache directory between runs. Installing ccache before `ensure`
would let Verilator pick it as the default at configure time, but
[`corpus.yml`](../../.github/workflows/corpus.yml) restores the same Verilator
build without installing ccache.

After the two version commands and `smoke`, the job puts this directory on
`PATH` so `iverilog`, `vvp` and `verilator` resolve to the wrappers. It sets
`IAPYX_REQUIRE_ORACLES=1` and runs
`cargo test -p iapyx-value --test differential -- --nocapture`,
`cargo test -p iapyx-preproc --test differential -- --nocapture`,
`cargo test -p iapyx --test elaboration_differential -- --nocapture`,
`cargo test -p iapyx --test typing_differential -- --nocapture`,
`cargo test -p iapyx --test name_resolution_differential -- --nocapture`,
`cargo test -p iapyx --test display_differential -- --nocapture`,
`cargo test -p iapyx --test sformat_differential -- --nocapture`,
`cargo test -p iapyx --test gate_differential -- --nocapture`,
`cargo test -p iapyx --test memfile_differential -- --nocapture` and
`cargo test -p iapyx --test udp_differential -- --nocapture`. These
compare the value library, preprocessor, elaboration, typing, name
resolution, display formatting, string output, the gate and switch primitives, memory files
and the tables of user-defined primitives with the pinned simulators.
With that variable set, the tests fail if a required simulator is missing
from `PATH` or reports a version different from the pinned one.
Locally, without the variable, the same tests print `SKIP` for each
simulator that is not installed and pass, whatever version they find.

The conformance step runs under the same variable: once the pinned conformance suite
is fetched, `cargo test -p iapyx-syntax --test conformance -- --nocapture`,
the syntax parser's differential parse of that suite against `iverilog` in
its Verilog-2005 mode ([`tools/conformance`](../conformance/README.md)). It
requires `iverilog` and the fetched suite, so a missing one fails the step,
and an `iverilog` that reports another version
than the pinned one fails it too; the test prints the version it finds, so
a recorded run names it. `IAPYX_CONFORMANCE_IVERILOG` overrides the lookup
of the binary that is measured, and the version check reads that same
binary. Without
the variable a missing `iverilog` or suite prints `skipped: ...` and the
test passes. To run the value, preprocessor, elaboration, typing, gate
evaluator, memory file and user-defined primitive tests against the pinned builds:

```sh
PATH="$PWD/tools/oracle:$PATH" cargo test -p iapyx-value --test differential -- --nocapture
PATH="$PWD/tools/oracle:$PATH" cargo test -p iapyx-preproc --test differential -- --nocapture
PATH="$PWD/tools/oracle:$PATH" cargo test -p iapyx --test elaboration_differential -- --nocapture
PATH="$PWD/tools/oracle:$PATH" cargo test -p iapyx --test typing_differential -- --nocapture
PATH="$PWD/tools/oracle:$PATH" cargo test -p iapyx --test gate_differential -- --nocapture
PATH="$PWD/tools/oracle:$PATH" cargo test -p iapyx --test memfile_differential -- --nocapture
PATH="$PWD/tools/oracle:$PATH" cargo test -p iapyx --test udp_differential -- --nocapture
```

## Bumping a pin

1. Pick the release and download its archive.
2. Edit the tool's `version`, `url` and `sha256` in `pins.toml` together;
   `sha256sum <archive>` gives the digest.
3. Run `tools/oracle/oracle clean <tool> && tools/oracle/oracle ensure`. If
   the tool reports a version other than the one you wrote, the check fails and
   prints both; the banner's first token after the tool name is the version.
4. Run `tools/oracle/oracle smoke` and `python3 -m unittest discover -s
   tools/oracle/tests`, then commit. CI rebuilds on its next run.

The conformance baselines under `tools/conformance/baselines/` were measured
with the previous pin; regenerate both with the commands in
[`tools/conformance/README.md`](../conformance/README.md#baselines) when the
pin moves. The pass-rate report, [`docs/status.md`](../../docs/status.md),
names the pins beside the references' numbers: regenerate it in the same
pull request with `tools/status/status --out docs/status.md`, as
[`tools/status`](../status/README.md) describes.

The tests also fail while the register, [`docs/sources.md`](../../docs/sources.md),
a README, or another document under `docs/` still names the previous version
as a run of a simulator, written beside its name. Re-run what those records
describe on the new pin and update them with what it gives: a record names
the version that was actually run. A row of the register whose Revision
records the revision of a source read for a specification is not a run, and
is left as it is; so is a specification under `docs/specs/`, which the tests
do not read.

If the archives behind a tag are ever regenerated upstream, `ensure` fails
with a digest mismatch instead of building something new. Confirm the tag
still points at the same commit (`git ls-remote --tags <repository url> <tag>`)
before updating `sha256`.

## Licence boundary

The references are run as external programs, which
[`CONTRIBUTING.md`](../../CONTRIBUTING.md) allows. Their sources are fetched
at build time into `IAPYX_ORACLE_HOME` and never committed, and nothing in
this repository is copied or translated from them. Do not add test files from
either project here; fetch them by pinned reference. The `smoke` design is
written in this repository.
