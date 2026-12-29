# VPI indexed-lookup probe

Records what the pinned references answer when a VPI application asks for an
element, a bit or a part select of a net or a variable, by name and by index,
for the rules of `iapyx::vpi::Lookup`. The results are discussed in
[`docs/vpi.md`](../../docs/vpi.md), under "Object lookup".

| File | Purpose |
|---|---|
| `probe.c` | the VPI application: asks and prints each answer |
| `top.sv` | the design it runs on |
| `main.cpp` | the Verilator main loop |
| `run.sh` | builds the probe for both references and records the runs |
| `data/` | the recorded output, one file for each simulator |

```sh
PATH="$PWD/tools/oracle:$HOME/.cache/iapyx/oracle/iverilog-13.0/bin:$PATH" tools/vpi-index/run.sh
```

`iverilog-vpi` has no wrapper in `tools/oracle`, hence the second directory.
