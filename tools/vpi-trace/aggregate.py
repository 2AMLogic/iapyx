#!/usr/bin/env python3
"""Summarise VPI trace logs produced by the tracer (see trace.sh).

  aggregate.py --calls <label>=<log>...
                                    one line per distinct call kind with its
                                    count in each log. A call kind is
                                    `routine argument...`; an `objtype <type>`
                                    line counts the object types the simulator
                                    reported through vpi_get(vpiType).
  aggregate.py <label>=<log>...     a Markdown matrix, one column per log

Arguments are the decoded constants of the call (property, relationship,
callback reason, time type, value format, put flag); handle values and the
hierarchical names passed to vpi_handle_by_name are not recorded.
"""

import collections
import re
import sys

RANK = [
    "vpi_register_cb",
    "vpi_remove_cb",
    "vpi_iterate",
    "vpi_scan",
    "vpi_free_object",
    "vpi_handle",
    "vpi_handle_by_name",
    "vpi_handle_by_index",
    "vpi_get",
    "vpi_get_str",
    "vpi_get_value",
    "vpi_put_value",
    "vpi_get_time",
    "vpi_get_vlog_info",
    "vpi_control",
    "vpi_release_handle",
    "vpi_chk_error",
]
DIAGNOSTIC = {0: "vpiDiagNone", 1: "vpiDiagTimeLoc", 2: "vpiDiagTimeLocCPUMem"}


def key_of(line):
    """The call kinds of one trace line, as a list of tuples."""
    r = line.split(" ")[0]
    if r not in RANK:
        return []
    rest = line[len(r) :].strip()
    if r in ("vpi_get", "vpi_get_str", "vpi_handle"):
        rest = rest.split(" -> ")[0]
        if r == "vpi_get" and rest.startswith("vpiType") and rest != "vpiType":
            reported = rest[len("vpiType") :]
            return [("vpi_get", "vpiType")] + (
                [] if reported == " -> vpiUndefined" else [("objtype", reported)]
            )
        return [(r, rest)]
    if r == "vpi_iterate":
        return [(r, rest.split(" ref=")[0])]
    if r in ("vpi_get_value", "vpi_get_time"):
        return [(r, rest)]
    if r == "vpi_put_value":
        return [(r, rest.replace(" time=vpiSimTime", ""))]
    if r == "vpi_register_cb":
        m = re.match(r"(\S+) time=(\S+?)(?:\(\d+:\d+\))? value=(\S+) obj=(\S+)", rest)
        return [(r, *(m.groups() if m else [rest]))]
    if r == "vpi_handle_by_name":
        return [
            (r, "full hierarchical name, scope NULL" if "scope=null" in rest else rest)
        ]
    if r == "vpi_control":
        op, diag = rest.split(" diag=")
        return [(r, op, DIAGNOSTIC.get(int(diag), f"diag={diag}"))]
    return [(r,)]


def load(path):
    per_routine = collections.Counter()
    detail = collections.Counter()
    with open(path) as f:
        lines = f.readlines()
    for line in lines:
        keys = key_of(line.rstrip("\n"))
        for k in keys:
            if k[0] in RANK:
                per_routine[k[0]] += 1
            detail[k] += 1
    return per_routine, detail


def order(routine):
    return RANK.index(routine) if routine in RANK else -1


def calls(runs):
    """`<count per log>  <routine> <argument...>` for every kind seen in any log."""
    loaded = [(label, *load(path)) for label, path in runs]
    keys = sorted(
        {k for _, _, det in loaded for k in det}, key=lambda k: (order(k[0]), k)
    )
    for k in keys:
        counts = " ".join(f"{det[k]:6}" if det[k] else "     -" for _, _, det in loaded)
        print(counts + "  " + " ".join(k))


def matrix(runs):
    loaded = [(label, *load(path)) for label, path in runs]
    print("| Routine | " + " | ".join(l for l, _, _ in loaded) + " |")
    print("|---|" + "---|" * len(loaded))
    for r in RANK:
        if any(d[r] for _, d, _ in loaded):
            print(
                f"| `{r}` | "
                + " | ".join(str(d[r]) if d[r] else "-" for _, d, _ in loaded)
                + " |"
            )
    keys = sorted(
        {k for _, _, det in loaded for k in det},
        key=lambda k: (order(k[0]), -sum(det[k] for _, _, det in loaded)),
    )
    print()
    print("| Call kind | " + " | ".join(l for l, _, _ in loaded) + " |")
    print("|---|" + "---|" * len(loaded))
    for k in keys:
        print(
            "| `{}` | ".format(" ".join(k))
            + " | ".join(str(det[k]) if det[k] else "-" for _, _, det in loaded)
            + " |"
        )


def main():
    args = sys.argv[1:]
    if args and args[0] == "--calls":
        calls([a.split("=", 1) for a in args[1:]])
    else:
        matrix([a.split("=", 1) for a in args])


if __name__ == "__main__":
    main()
