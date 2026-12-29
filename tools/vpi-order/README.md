# VPI callback-order probe

Records the order in which the pinned references deliver VPI callbacks, for
the rules of `iapyx::vpi::callbacks`. The results are discussed in
[`docs/vpi.md`](../../docs/vpi.md), under "Handles and callbacks";
`iapyx/tests/vpi_callbacks.rs` replays the probe through the registry and
compares it with the Icarus record.

| File | Purpose |
|---|---|
| `probe.c` | the VPI application: registers callbacks and prints each delivery |
| `top.v` | the design it runs on |
| `main.cpp` | the Verilator main loop, which decides the order between reasons |
| `run.sh` | builds the probe for both references and records the runs |
| `data/` | the recorded output, one file for each simulator and run |

```sh
PATH="$PWD/tools/oracle:$PATH" tools/vpi-order/run.sh
```

It needs the pinned Icarus Verilog's `iverilog-vpi` as well, which
`tools/oracle` has no wrapper for, so add
`$HOME/.cache/iapyx/oracle/iverilog-13.0/bin` to `PATH` after `tools/oracle`.
