"""Helpers for the profiler tests: the tool loaded as a module, and a made-up profile.

Nothing here needs a simulator or the network. `sample()` builds the record
one run of `cocotb_profile.py test` writes, from a few numbers, so that the
arithmetic of the split can be checked against a picture drawn by hand.
"""

import importlib.machinery
import importlib.util
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
REPO = TOOLS.parent.parent
DATA = TOOLS / "data"
DOC = REPO / "docs" / "cocotb-profile.md"
ROUTINES = (
    "vpi_chk_error", "vpi_control", "vpi_free_object", "vpi_get", "vpi_get_str", "vpi_get_time",
    "vpi_get_value", "vpi_get_vlog_info", "vpi_handle", "vpi_handle_by_index", "vpi_handle_by_name",
    "vpi_iterate", "vpi_put_value", "vpi_register_cb", "vpi_remove_cb", "vpi_scan",
)
REASONS = (
    "cbValueChange", "cbAtStartOfSimTime", "cbReadWriteSynch", "cbReadOnlySynch", "cbNextSimTime",
    "cbAfterDelay", "cbStartOfSimulation", "cbEndOfSimulation", "other",
)


def tool(name):
    loader = importlib.machinery.SourceFileLoader(name, str(TOOLS / f"{name}.py"))
    spec = importlib.util.spec_from_loader(name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


def profile(*, load=1_000, first=5_000, last=25_000, exit=27_000, vpi=(), callbacks=(), python=(0, 0, 0), clocks=0):
    """A profile in the shape profile_shim.c writes, times in nanoseconds.

    `vpi`, `callbacks` and `python` are (calls, ns, ...) tuples per routine or
    reason; `python` is (entries, ns, first entry ns).
    """
    record = {
        "schema": 1,
        "lib_load": load,
        "lib_exit": exit,
        "finish_seen": 1,
        "first_activity": load,
        "last_activity": last,
        "first_callback": first,
        "vpi": {name: {"calls": 0, "ns": 0, "in_callback_ns": 0, "in_python_ns": 0} for name in ROUTINES},
        "callbacks": {name: {"calls": 0, "ns": 0, "into_python": 0} for name in REASONS},
        "callbacks_unwrapped": 0,
        "python": {"entries": python[0], "ns": python[1], "first_entry_ns": python[2]},
        "sim": {"time_precision": -12, "end_high": 0, "end_low": 0, "clock": "top.clk" if clocks else None,
                "rising_edges": clocks, "falling_edges": clocks, "period": 10000, "edges": []},
        "timers": {"registered": 2 * clocks, "distinct_times": clocks, "most_at_one_time": 2, "overflow": 0},
        "names": {"asked": 3, "distinct": 3, "overflow": 0},
    }
    for name, calls, ns, in_callback, in_python in vpi:
        record["vpi"][name] = {"calls": calls, "ns": ns, "in_callback_ns": in_callback, "in_python_ns": in_python}
    for name, calls, ns, into_python in callbacks:
        record["callbacks"][name] = {"calls": calls, "ns": ns, "into_python": into_python}
    return record


def sample(profile, wall, *, code=0):
    return {
        "wall_ns": wall,
        "process_start_ns": profile["lib_load"] - 1_000,
        "process_end_ns": profile["lib_exit"] + 1_000,
        "code": code,
        "tests": 1,
        "failures": 0,
        "errors": 0,
        "profile": profile,
        "split": None,
    }
