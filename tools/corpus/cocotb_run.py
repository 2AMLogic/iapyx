#!/usr/bin/env python3
"""Run one cocotb bench of the corpus through cocotb_tools.runner.

Reads the recipe tools/corpus/corpus wrote, builds the design with the
simulator the recipe names, through the build call of tools/cocotb_build.py
that tools/cocotb-profile makes too, runs the test module unchanged and
prints one JSON record: the build time, the simulation times, the counts
results.xml reports and the simulator's log. The bench is never edited; only
the environment around it is set.

With "dump": true in the recipe the run also writes dump.vcd into the build
directory. Verilator: the runner's waves option builds the model with
--trace and starts it with --trace, so the trace main cocotb links into
every model writes the dump. Icarus: the runner's waves option writes FST,
not VCD, so a dump root written here is added to the design instead: a second
top-level module that calls $dumpvars on the design's top. It declares no
`timescale, so it cannot make the simulation's precision finer than the
design's own. The runner ends its command with -fst or -none and vvp keeps
the last of these it is given, so SIM_CMD_SUFFIX (a hook of the runner)
appends -vcd.

usage: cocotb_run.py <recipe.json>
"""

import json
import os
import sys
import time
import xml.etree.ElementTree as ElementTree
from pathlib import Path

HERE = Path(__file__).resolve().parent

sys.path.insert(0, str(HERE.parent))

from module_loader import load_module  # noqa: E402

sys.path.pop(0)


def cocotb_build_module():
    """tools/cocotb_build.py, loaded as a module: the cocotb build call that
    this runner and the profiler share."""
    return load_module("cocotb_build", HERE.parent / "cocotb_build.py")


COCOTB_BUILD = cocotb_build_module()

SIM_LOG = "simulator.log"
RESULTS = "results.xml"
DUMP_FILE = "dump.vcd"
DUMP_ROOT = "iapyx_dump.v"
DUMP_MODULE = """\
module iapyx_dump;
  initial begin
    $dumpfile("{dump}");
    $dumpvars(0, {top});
  end
endmodule
"""

def counts(results):
    try:
        root = ElementTree.parse(results).getroot()
    except (OSError, ElementTree.ParseError):
        return {}
    suite = root if root.tag == "testsuite" else root.find("testsuite")
    if suite is None:
        return {}
    return {key: int(suite.get(key, "0")) for key in ("tests", "failures", "errors")}

def main():
    recipe = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    Path(sys.argv[1]).with_name("result.json").unlink(missing_ok=True)
    sys.path[:0] = recipe["python_search"]
    import cocotb_tools.runner

    sim = recipe["sim"]
    build = Path.cwd()
    dump = bool(recipe.get("dump"))
    cocotb_tools.runner.MAX_PARALLEL_BUILD_JOBS = recipe["jobs"]
    runner = cocotb_tools.runner.get_runner(sim)
    waves = dump and sim == "verilator"
    sources, build_args = [], []
    if dump and sim == "icarus":
        root = build / DUMP_ROOT
        root.write_text(
            DUMP_MODULE.format(dump=build / DUMP_FILE, top=recipe["top"]), encoding="utf-8"
        )
        sources.append(root)
        build_args += ["-s", "iapyx_dump"]
        os.environ["SIM_CMD_SUFFIX"] = "-vcd"
    make = COCOTB_BUILD.prepare(
        runner, recipe, build, always=True, waves=waves, sources=sources, build_args=build_args
    )
    start = time.monotonic()
    try:
        make()
    except Exception as err:
        report(
            build_seconds=time.monotonic() - start,
            code=None,
            error=str(err),
            log=read(build / COCOTB_BUILD.BUILD_LOG),
        )
        return
    build_seconds = time.monotonic() - start
    extra_env = dict(recipe["extra_env"])

    if recipe["testcase"]:
        extra_env["COCOTB_TESTCASE"] = recipe["testcase"]
    runs, code, log = [], 0, ""
    for _ in range(recipe["repeat"]):
        results = build / RESULTS
        start = time.monotonic()
        try:
            runner.test(
                test_module=recipe["test_module"],
                hdl_toplevel=recipe["top"],
                test_dir=build,
                build_dir=build,
                results_xml=results,

                extra_env=extra_env,
                waves=waves,
                log_file=build / SIM_LOG,
            )
        except Exception as err:
            code = getattr(err, "returncode", None) or 1
            log += f"\n{err}\n"
        runs.append(time.monotonic() - start)
        log += read(build / SIM_LOG)
        found = counts(results)
        if code or found.get("failures") or found.get("errors"):
            break
    report(build_seconds=build_seconds, runs=runs, code=code, log=log, **counts(build / RESULTS))

def read(path):
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""

def report(**record):
    Path(sys.argv[1]).with_name("result.json").write_text(json.dumps(record), encoding="utf-8")

if __name__ == "__main__":
    main()
