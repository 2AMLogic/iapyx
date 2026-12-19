# Design corpus

Open designs with testbenches, pinned. Every feature of iapyx is
differentially tested against Icarus Verilog and Verilator
([README](../README.md#correctness)); this corpus is what they run. It holds
small cores, peripherals, bus interface modules, cocotb's own examples, four
gate-level netlists with SDF files and two seeded designs written for the
benchmark set ([`docs/benchmarks.md`](../docs/benchmarks.md)), each at a
recorded commit with its licence, its size and what the two reference
simulators do with it.

Nothing from the corpus is committed. [`tools/corpus/corpus`](../tools/corpus/corpus)
fetches every design at its pin into `IAPYX_CORPUS_HOME`
(`~/.cache/iapyx/corpus` by default), checks the SHA-256 of each archive
against [`manifest.toml`](manifest.toml) and extracts only the files the
entry names, outside the tree. A design written in this repository is
vendored instead under [`designs/`](designs) and marked `vendored = true`.

## Usage

```sh
tools/corpus/corpus list                      # every design, its level and what the references do
tools/corpus/corpus list --ci                 # the designs CI runs under both references
tools/corpus/corpus fetch                     # download and verify the corpus at its pins
tools/corpus/corpus verify                    # check what is on disk against the pins
tools/oracle/oracle ensure                    # the pinned references, if not built yet
uv venv venv -p 3.12 && uv pip install --python venv/bin/python -r tools/corpus/requirements.txt
tools/corpus/corpus run picorv32-ez --python venv/bin/python     # one design, both references
tools/corpus/corpus run --ci --python venv/bin/python            # the CI subset
tools/corpus/corpus ci --python venv/bin/python                  # the CI subset, requiring ten under both
tools/corpus/corpus compare picorv32-ez                          # the two references on one design, compared
```

`fetch` needs only the network; `run` and `ci` also need the pinned
references ([`tools/oracle`](../tools/oracle/README.md)) and, for the cocotb
benches, a Python that can import what
[`tools/corpus/requirements.txt`](../tools/corpus/requirements.txt) pins
(`--python`, or `IAPYX_CORPUS_PYTHON`). The script's reference, its
environment variables, exit codes and tests are in
[`tools/corpus/README.md`](../tools/corpus/README.md).

## What an entry records

One `[[design]]` table per design. The fields:

| Field | What it records |
|---|---|
| `name` | The design in the corpus: lowercase, hyphens, unique. `run`, `fetch` and `list` take it. |
| `description` | The design and its testbench in a sentence. |
| `category` | `core`, `peripheral`, `interface`, `arithmetic`, `example` or `gate`. |
| `level` | `rtl` or `gate`. |
| `testbench` | `verilog`: a Verilog testbench module. `cocotb`: a Python test module run through `cocotb_tools.runner`. |
| `language` | The language level the sources are written in. |
| `source`, `revision`, `url`, `sha256`, `paths` | Where the design comes from: the repository, the full commit id, the archive of that commit, its digest and the paths extracted from it. Several designs share one archive. |
| `vendored`, `path` | Instead of a source: the design is written in this repository and lives under `corpus/<path>`; git pins it. |
| `licence` | The SPDX identifier read from the design's own licence notice. |
| `rtl`, `lines` or `cells` | The design's own sources and its size: lines of RTL, or for a gate-level design the number of cell instances in the netlist. `verify` measures both. |
| `top`, `sources`, `defines`, `includes`, `build_args` | How the testbench is compiled: the top module, every file, and what the design's own recipe passes to each simulator. |
| `test_module`, `python_path`, `parameters`, `extra_env`, `testcase` | For a cocotb bench: the test module, where it imports its helpers from, the parameters its Makefile sets, the environment variables set for the run, and optionally one test to select. The `cocotbext` benches read their parameters from `PARAM_*` variables, so `extra_env` repeats them. |
| `sdf`, `gate_library` | For a gate-level design: the SDF file the testbench annotates, and the gate library whose cells the netlist instantiates (so `cells` can be counted). |
| `ci` | `true` when CI runs the design under both references. |
| `[design.icarus]`, `[design.verilator]` | What the pinned reference does with it: `status`, `reason` when it does not complete, and for a completed run `build` and `run` in seconds. |

A design **completes** under a reference when the simulator exits with status
0 after the bench finished: a Verilog testbench reached `$finish`, or a
cocotb bench ran at least one test with no failure and no error. A `$stop`,
a crash, a timeout or a failing test does not count.

## The run times are measurements

`build` is the wall-clock time of compiling the design, `run` the median
wall-clock time of simulating it, with the smallest and largest sample
beside it. They are not results: they are what to expect when planning a
run, and they carry their conditions in `[measurement]` at the top of the
manifest: the date, the host, the thread count, the exact reference and
cocotb versions, the command that reproduces them and the span each number
covers. A run on another machine gives other numbers; the manifest's are
reproduced by that command, and `tools/corpus/corpus run --repeat 3 --json`
prints them in the manifest's shape.

## Licence boundary

Every design is fetched by pinned reference and never committed, as
[`CONTRIBUTING.md`](../CONTRIBUTING.md) requires for test files from other
projects, and every entry names the licence read from the design's own
notice. The corpus is run, not read: nothing in iapyx is copied or
translated from a design here, and a design from a copyleft project is
fetched the same way, never vendored. The vendored gate-level designs and
their gate library are written in this repository under the repository's
MIT licence; each cell's specify block and each SDF file follow IEEE 1364
clause 15 and IEEE 1497.

## What the references disagree on

The manifest records what each pinned reference does with every design, and
the first measurement already found differences worth a record:

- **Verilator 5.054 has no SDF annotation.** It ignores `$sdf_annotate` and
  the specify blocks of the gate library (`SPECIFYIGN`), so the three
  gate-level designs run there without delays while Icarus, given
  `-gspecify -ginterconnect`, applies the path delays of the SDF file and
  reports the timing checks as unsupported. The logs differ in their
  timestamps for this reason (`35080 ps` against `35000 ps`); see
  [`designs/README.md`](designs/README.md) for the other two differences.
- **A declaration after use.** The UART designs use a `localparam` before
  declaring it. Icarus 13.0 refuses to elaborate them (`Unable to bind parameter ...
  Check for declaration after use`, reproduced with a four-line module under
  both `-g2005` and `-g2012`); Verilator 5.054 accepts them and runs the
  testbenches. The governing text is the definition of local parameters,
  IEEE 1800-2017 clause 6.20.4 (IEEE 1364-2005 clause 4.10.2 for the
  Verilog-2005 subset), which this repository's reading has not yet settled
  as to whether a `localparam` may be used above its declaration; the
  result comparator is the place to decide it, and until then neither
  behaviour is called a bug.
- **Warnings are errors.** Verilator stops at any warning unless told not
  to, so entries carry the `-Wno-...` options their own recipes use, or
  `-Wno-fatal` where the design has no Verilator recipe. Three designs fail
  there on a warning their recipe does not silence: `axis-srl-fifo` and
  `axil-dp-ram` drive one signal from two clocks (`MULTIDRIVEN`), and
  `axi-dma-wr` has a port named `abort`, a C++ common word
  (`SYMRSVDWORD`). Icarus runs all three.

A difference is not resolved here. The result comparator,
[`tools/result-compare`](../tools/result-compare/README.md), compares
the logs and waveforms the corpus produces (`tools/corpus/corpus
compare`), records what it finds in
[`docs/comparison.md`](../docs/comparison.md), and where the references
disagree the standard decides, as everywhere else in this repository.

## Adding a design

1. Find the commit to pin and download its archive:
   `https://github.com/<owner>/<repo>/archive/<commit>.tar.gz`. A tag's
   archive is another file; pin the commit's.
2. Read the licence from the design's own notice and write its SPDX
   identifier. Never from memory, and never from this table.
3. Add a `[[design]]` entry with the paths the design needs, its recipe and
   both statuses as `not run` with a reason. `tools/corpus/corpus fetch
   <name>` then `tools/corpus/corpus sizes <name>` give `lines`. A cocotb
   bench that reads its parameters from `PARAM_*` in the environment needs
   them in `extra_env` as well as in `parameters`, or it runs at the wrong
   widths without saying so.
4. Run it under both references with `--repeat 3`, record what happened
   and the times, and set `ci = true` only when it completes under both.
5. Run `python3 -m unittest discover -s tools/corpus/tests`: the tests
   refuse an entry without its licence, its pin or its measurements.
