# Status

How far iapyx on `main` is through the conformance suite and the design corpus. [`tools/status`](../tools/status/README.md) writes this report from a build of `main`; the `status` workflow reruns it on every push to `main` and publishes it when a number moves.

Measured at `75adbad` on 2026-12-15: the suite at `ba02493`, the corpus of [`corpus/manifest.toml`](../corpus/manifest.toml) with 33 designs. Pass rate is passes over tests.

First report: nothing to compare with.

## Summary

| Measure | iapyx | Change |
|---|---|---|
| Suite: preprocessing stage | 100 of 100 tests passed (100.0%) | — |
| Suite: parsing stage | not run: status.toml gives no command (774 tests in the selection) | — |
| Suite: elaboration stage | not run: status.toml gives no command (816 tests in the selection) | — |
| Suite: simulation stage | not run: status.toml gives no command (307 tests in the selection) | — |
| Corpus: designs completing under iapyx | 0 of 33 | — |
| Corpus: under Icarus Verilog 13.0 | 30 of 33 | reference |
| Corpus: under Verilator 5.054 | 30 of 33 | reference |
| Suite: simulation stage under Icarus Verilog 13.0 | 206 of 307 | reference |
| Suite: simulation stage under Verilator 5.054 | 294 of 307 | reference |

## Suite: preprocessing stage by clause

Each test is given `{target}/debug/iapyx-preproc -o {work}/pp.v -I{include} -D{defines} {file}`; an outcome means what [`tools/conformance`](../tools/conformance/README.md) says it means. 100 of 100 tests passed (100.0%).

| Clause | Title | Tests | Pass | Fail | Unsupported | Timeout | Pass rate | Δ |
|---|---|---|---|---|---|---|---|---|
| 5.3 | White space | 6 | 6 | 0 | 0 | 0 | 100.0% | — |
| 5.6.4 | Compiler directives | 24 | 24 | 0 | 0 | 0 | 100.0% | — |
| 22.3 | resetall | 3 | 3 | 0 | 0 | 0 | 100.0% | — |
| 22.4 | include | 8 | 8 | 0 | 0 | 0 | 100.0% | — |
| 22.5.1 | define | 29 | 29 | 0 | 0 | 0 | 100.0% | — |
| 22.5.2 | undef | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.5.3 | undefineall | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.6 | ifdef, else, elsif, endif, ifndef | 3 | 3 | 0 | 0 | 0 | 100.0% | — |
| 22.7 | timescale | 4 | 4 | 0 | 0 | 0 | 100.0% | — |
| 22.8 | default_nettype | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.9 | unconnected_drive and nounconnected_drive | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.10 | celldefine and endcelldefine | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.11 | pragma | 6 | 6 | 0 | 0 | 0 | 100.0% | — |
| 22.12 | line | 7 | 7 | 0 | 0 | 0 | 100.0% | — |

## Corpus, design by design

A design completes under iapyx when the commands in `status.toml` build its testbench and the run exits with status 0 after `$finish`, the rule of [`tools/corpus`](../tools/corpus/README.md); the references' columns are what the manifest records for them.

| Design | Testbench | iapyx | Δ | Icarus Verilog 13.0 | Verilator 5.054 |
|---|---|---|---|---|---|
| picorv32-ez | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| uart-rx | Verilog | not run: no command for a Verilog testbench | — | fails | completes |
| uart-tx | Verilog | not run: no command for a Verilog testbench | — | fails | completes |
| uart-loopback | Verilog | not run: no command for a Verilog testbench | — | fails | completes |
| sqrt-pipelined | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| mulacc-pipelined | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| crc32-stream | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| cocotb-adder | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| cocotb-dff | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| cocotb-counter | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| cocotb-matrix-multiplier | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| gate-counter | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| gate-shift | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| gate-johnson | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| gate-bank | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| axil-ram | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-fifo | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axil-register | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axil-adapter | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-register | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-adapter | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-ram | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axil-cdc | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axis-register | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axis-adapter | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axis-rate-limit | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axis-srl-fifo | cocotb | not run: no command for a cocotb bench | — | completes | fails |
| eth-axis-rx | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| eth-axis-tx | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-cdma | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axil-dp-ram | cocotb | not run: no command for a cocotb bench | — | completes | fails |
| axi-dma-rd | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-dma-wr | cocotb | not run: no command for a cocotb bench | — | completes | fails |

## How this was measured

iapyx is `main` at `75adbad` (2026-12-15), built by `cargo build --workspace`; `{target}` in a command is cargo's target directory. The suite is sv-tests at `ba02493469aec57e6706c736c126a892e319b785` (ISC), fetched by `tools/conformance/conformance`; the corpus is [`corpus/manifest.toml`](../corpus/manifest.toml), fetched by `tools/corpus/corpus`. The references are Icarus Verilog 13.0 and Verilator 5.054 at the pins of [`tools/oracle/pins.toml`](../tools/oracle/pins.toml); their numbers are the committed records, [`tools/conformance/baselines/`](../tools/conformance/baselines) for the suite and the manifest for the corpus, each made by the command its README names. From the repository root:

```sh
cargo build --workspace
tools/conformance/conformance fetch
tools/status/status --out docs/status.md
```

<!-- iapyx-status
{
"format": 1, "kind": "iapyx-status", "revision": "75adbad0bfa2f38578f23765ac09754f3f351a1b", "date": "2026-12-15", "suite": {"name": "sv-tests", "revision": "ba02493469aec57e6706c736c126a892e319b785", "licence": "ISC"}, "references": {"icarus": "Icarus Verilog 13.0", "verilator": "Verilator 5.054"}, "baselines": {"icarus": "206 of 307", "verilator": "294 of 307"},
"stages": {
"preprocessing": {"command": "{target}/debug/iapyx-preproc -o {work}/pp.v -I{include} -D{defines} {file}", "outcomes": {"pass": 100, "fail": 0, "unsupported": 0, "timeout": 0}, "selected": 100},
"parsing": {"command": null, "selected": 774},
"elaboration": {"command": null, "selected": 816},
"simulation": {"command": null, "selected": 307}
},
"clauses": {
"preprocessing": {
"5.3": {"title": "White space", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6.4": {"title": "Compiler directives", "tests": 24, "pass": 24, "fail": 0, "unsupported": 0, "timeout": 0},
"22.3": {"title": "resetall", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"22.4": {"title": "include", "tests": 8, "pass": 8, "fail": 0, "unsupported": 0, "timeout": 0},
"22.5.1": {"title": "define", "tests": 29, "pass": 29, "fail": 0, "unsupported": 0, "timeout": 0},
"22.5.2": {"title": "undef", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.5.3": {"title": "undefineall", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.6": {"title": "ifdef, else, elsif, endif, ifndef", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"22.7": {"title": "timescale", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"22.8": {"title": "default_nettype", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.9": {"title": "unconnected_drive and nounconnected_drive", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.10": {"title": "celldefine and endcelldefine", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.11": {"title": "pragma", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"22.12": {"title": "line", "tests": 7, "pass": 7, "fail": 0, "unsupported": 0, "timeout": 0}
}
},
"designs": {
"picorv32-ez": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"uart-rx": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "fails", "verilator": "completes"},
"uart-tx": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "fails", "verilator": "completes"},
"uart-loopback": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "fails", "verilator": "completes"},
"sqrt-pipelined": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"mulacc-pipelined": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"crc32-stream": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"cocotb-adder": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"cocotb-dff": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"cocotb-counter": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"cocotb-matrix-multiplier": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"gate-counter": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"gate-shift": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"gate-johnson": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"gate-bank": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"axil-ram": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-fifo": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axil-register": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axil-adapter": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-register": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-adapter": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-ram": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axil-cdc": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axis-register": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axis-adapter": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axis-rate-limit": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axis-srl-fifo": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "fails"},
"eth-axis-rx": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"eth-axis-tx": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-cdma": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axil-dp-ram": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "fails"},
"axi-dma-rd": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-dma-wr": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "fails"}
}
}
-->
