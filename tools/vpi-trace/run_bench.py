#!/usr/bin/env python3
"""Build and run one cocotb bench with the tracer installed.

Mirrors what cocotb_tools.runner does for a user, so the bench under test is
run unchanged; only VPI_AUDIT_LOG is added to the simulator's environment.
Build output goes to <build-dir>; results.xml is written next to the bench.

usage: run_bench.py <icarus|verilator> <bench-dir> <build-dir> <test-module> <toplevel> <log-file>
"""

import sys
from pathlib import Path

from cocotb_tools.runner import get_runner

sim, module, top = sys.argv[1], sys.argv[4], sys.argv[5]
bench, build, log = (Path(a).resolve() for a in sys.argv[2:4] + sys.argv[6:7])
sources = sorted(str(p) for p in bench.glob("*.v")) + sorted(
    str(p) for p in bench.glob("*.sv")
)

runner = get_runner(sim)
runner.build(
    verilog_sources=sources,
    hdl_toplevel=top,
    build_dir=build,
    always=True,
    build_args=["--timing"] if sim == "verilator" else [],
)
runner.test(
    hdl_toplevel=top,
    test_module=module,
    test_dir=bench,
    extra_env={"VPI_AUDIT_LOG": str(log)},
    results_xml=bench / "results.xml",
)
