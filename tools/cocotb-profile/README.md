# cocotb bench profiler

Measures where the time of a cocotb bench goes under a reference simulator:
the simulator kernel, the VPI calls cocotb makes, the callbacks the simulator
makes into cocotb, and the Python interpreter; how many crossings each
direction take for every simulated clock; and what waveform dumping adds.
The results, their record and their limits are in
[`docs/cocotb-profile.md`](../../docs/cocotb-profile.md), which
`tests/test_profile.py` checks against `data/`.

| File | Purpose |
|---|---|
| `cocotb_profile.py` | the command: `install`, `run`, `report` |
| `profile_shim.c` | the profiler: is installed between cocotb's VPI shim and the simulator and keeps the totals |
| `cocotb_profile_hook.py` | the Python half, loaded into the simulator's interpreter: counts and times every crossing into Python |
| `data/` | the samples the document's tables are computed from |
| `tests/` | the split's arithmetic, the installer, and the document against `data/`; they need no simulator |
| `../module_loader.py` | the loader `run` uses to load `tools/corpus/corpus` as a module, by path; [`tools/tests`](../tests) tests it |
| `../cocotb_build.py` | what `build` and `test` share with [`tools/corpus`](../corpus/README.md)'s `cocotb_run.py`: the cocotb build call, with the recipe's sources, includes, defines, parameters and top, and Verilator's `--timing`, so a profiled bench is built as the corpus builds it; and the reading of the `tests`, `failures` and `errors` a run leaves in `results.xml`, so its totals are reported as the corpus reports them; [`tools/corpus/tests`](../corpus/tests) checks that both runner entry points make the call, and that one reading |

## How it measures

A simulator exports the `vpi_*` routines from its main executable, so a
preloaded interposer is never bound. As [`tools/vpi-trace`](../vpi-trace) does,
`install` copies cocotb's shim `libcocotbvpi_<sim>.so`, renames the copy's
undefined `vpi_*` imports to `xpi_*` and installs it in their place, and
`profile_shim.c` defines those `xpi_*` functions. Where the tracer logs each
call, the profiler times it and adds it to a running total; `vpi_register_cb`
also hands the simulator a callback function of its own, which times
cocotb's handler before calling it. The Python half wraps the functions
cocotb hands to the GPI layer, so every call from the simulator into Python
is timed too. The totals are written once, as JSON, when the bench finishes.

The installer replaces files by rename and never writes through the file it
replaces: a venv's files can be hardlinks into the installer's cache, and a
write through one of them reaches every venv made from that cache.

## Running

```sh
git clone https://github.com/cocotb/cocotb && git -C cocotb checkout v2.1.0
uv venv venv -p 3.12 && uv pip install --python venv/bin/python -r tools/corpus/requirements.txt patchelf
tools/corpus/corpus fetch
tools/oracle/oracle ensure
tools/cocotb-profile/cocotb_profile.py install venv cocotb
tools/cocotb-profile/cocotb_profile.py run --ci --sim icarus    --repeat 3 --python venv/bin/python --out results
tools/cocotb-profile/cocotb_profile.py run --ci --sim verilator --repeat 3 --python venv/bin/python --out results
tools/cocotb-profile/cocotb_profile.py report results/icarus.json results/icarus-waves.json
python3 -B -m unittest discover -s tools/cocotb-profile/tests
```

`run` takes design names from `corpus/manifest.toml` (every cocotb bench when
none is given; with `--ci`, those CI runs under both references, which are
the benches of `data/` and the document) and honours `IAPYX_CORPUS_MANIFEST`, `IAPYX_CORPUS_HOME`,
`IAPYX_CORPUS_PYTHON` and `IAPYX_CORPUS_JOBS` as `tools/corpus/corpus` does.
`--waves` runs the benches with the runner's own waveform dumping (`waves`
in `cocotb_tools.runner`: an FST dump under Icarus Verilog, `--trace` under
Verilator) and writes `<sim>-waves.json`. `--clock` lists the signal names
to look for, in order; the first one that is a signal of the toplevel is
counted. Each sample is one simulator process; `out/<bench>/<sim>/<plain or
waves>/` keeps its build, `simulator.log` and `sample-<n>.json`.

`install` patches the venv it is given: use a throwaway one. The original
shims are kept beside the patched ones as `.orig`, and `cocotb-profile.pth`
in the venv's site-packages imports the Python half. Without
`IAPYX_PROFILE_LIB` set, which only `run` does, the Python half does nothing
and the C half writes nothing.

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `IAPYX_PROFILE_OUT` | unset | Where the C half writes its totals; nothing is written when unset |
| `IAPYX_PROFILE_LIB` | unset | The C half's path, for the Python half; unset, the Python half is inert |
| `IAPYX_PROFILE_CLOCK` | `clk,clk_i,clock` | The clock signals to look for, under the toplevel cocotb was given |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | A bench did not complete in every sample; the log names the build directory |
| 2 | Usage error, or no design given is a cocotb bench |

## Licence boundary

cocotb is BSD-3-Clause and open to all ([`docs/sources.md`](../../docs/sources.md));
its source checkout supplies the IEEE VPI headers the C half is compiled
against and the version check. The reference simulators are run as external
programs and their source is not opened. The benches are run unchanged, at
their pins, and nothing of them is committed.
