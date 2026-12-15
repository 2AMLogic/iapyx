# VPI call tracer

Measures which VPI routines, with which constants, cocotb calls on a
simulator. The results are recorded in [`docs/vpi.md`](../../docs/vpi.md)
and checked against it by `iapyx/tests/vpi_doc.rs`.

| File | Purpose |
|---|---|
| `inventory.py` | lists every IEEE VPI identifier cocotb's VPI shim references, from the cocotb source |
| `vpi_shim.c`, `patch_undef.py`, `gen_names.py` | the tracer: logs and forwards every VPI call cocotb's shim makes |
| `trace.sh`, `run_bench.py` | build and install the tracer into a venv, run a bench unchanged through `cocotb_tools.runner` |
| `aggregate.py` | summarise trace logs: distinct call kinds with counts, or a matrix over several logs |
| `first-bench/` | the first bench of `docs/vpi.md` |
| `data/` | the generated inventories the test checks `docs/vpi.md` against |

## Running

```sh
git clone https://github.com/cocotb/cocotb && git -C cocotb checkout v2.1.0
uv venv venv -p 3.12 && uv pip install --python venv/bin/python cocotb==2.1.0 patchelf
SIM=icarus    tools/vpi-trace/trace.sh cocotb venv /tmp/vpi-trace-icarus
SIM=verilator tools/vpi-trace/trace.sh cocotb venv /tmp/vpi-trace-verilator
tools/vpi-trace/aggregate.py --calls icarus=/tmp/vpi-trace-icarus/trace.log verilator=/tmp/vpi-trace-verilator/trace.log
```

`trace.sh` replaces `libcocotbvpi_<sim>.so` inside the venv with a traced
copy, so use a throwaway venv. It needs `cc`, `patchelf`, Icarus Verilog and
Verilator on `PATH`; put `tools/oracle` first so they are the pinned pair
the records in `docs/vpi.md` name.

## How the tracer works

A simulator exports the `vpi_*` routines from its main executable, which is
searched before any shared library when a loaded VPI module binds its
imports, so an interposing library is never selected. `patch_undef.py`
instead renames the undefined `vpi_*` imports of a copy of cocotb's shim to
`xpi_*` (an in-place, same-length edit of `.dynstr`), and the tracer library
defines those `xpi_*` functions. Each one writes a line to `$VPI_AUDIT_LOG`
and forwards to the simulator's routine through `dlsym(RTLD_DEFAULT, ...)`.

`data/cocotb-2.1.0-vpi-inventory.txt` is regenerated with
`inventory.py <cocotb-src>`; `data/first-bench-calls.txt` with the
`aggregate.py --calls` command above. When the cocotb pin moves, regenerate
both and update `docs/vpi.md` until `cargo test --test vpi_doc` passes.
