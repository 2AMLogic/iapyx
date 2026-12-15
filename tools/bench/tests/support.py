"""Helpers for the benchmark runner's tests: a corpus manifest with fake
simulators and a benchmark table over it.

Nothing here needs the network or a real simulator. A design's archive is a
tar.gz built on the spot and reached through file://, and the simulators are
three shell scripts that stand where `tools/oracle/oracle path` would put the
pinned binaries. A fake simulator that gets a +seed=N argument ends with the
PASS line a seeded bench ends with; otherwise it ends with $finish.
`FAKE_DRIFT_CHECKSUM` names a file the fake counts its runs in, so each run
prints a different checksum.
"""

import hashlib
import io
import os
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
SCRIPT = TOOLS / "bench"
REPO = TOOLS.parent.parent
ROOT_BENCHMARKS = TOOLS / "benchmarks.toml"

MEASUREMENT = """
[measurement]
date = "2026-01-01"
host = "a test host"
threads = "1"
icarus = "13.0"
verilator = "5.054"
cocotb = "2.1.0"
command = "tools/corpus/corpus run"
span = "wall clock"
samples = "one run"
"""

FAKE_MODEL = r"""#!/bin/sh
[ -n "$FAKE_HANG" ] && exec sleep 1000
[ -n "$FAKE_SDF_ERROR" ] && echo "SDF ERROR: g.sdf:1: Could not find intermodpath!"
seed=""
for a in "$@"; do
    case "$a" in +seed=*) seed="${a#+seed=}" ;; esac
done
if [ -n "$seed" ]; then
    [ -n "$FAKE_EXIT" ] && { echo "crash"; exit "$FAKE_EXIT"; }
    if [ -n "$FAKE_NO_PASS_LINE" ]; then echo "no last line"; exit 0; fi
    if [ -n "$FAKE_DRIFT_CHECKSUM" ]; then
        n=$(cat "$FAKE_DRIFT_CHECKSUM" 2>/dev/null || echo 0)
        n=$((n + 1))
        echo "$n" > "$FAKE_DRIFT_CHECKSUM"
        echo "PASS seed=$seed ops=4 checksum=dead000$n"
        exit 0
    fi
    other=""
    case "$0" in *"/V"*) [ -n "$FAKE_OTHER_CHECKSUM" ] && other=1 ;; esac
    if [ -n "$other" ]; then echo "PASS seed=$seed ops=4 checksum=badbad0$seed"; else echo "PASS seed=$seed ops=4 checksum=0000000$seed"; fi
    exit 0
fi
echo "hello from the testbench"
echo '- $finish called at 10'
"""

FAKE_IVERILOG = """#!/bin/sh
while [ $# -gt 0 ]; do
    case "$1" in
        -o) shift; out="$1" ;;
    esac
    shift
done
[ -n "$FAKE_BUILD_FAIL" ] && exit 1
echo program > "$out"
"""

FAKE_VERILATOR = """#!/bin/sh
while [ $# -gt 0 ]; do
    case "$1" in
        --Mdir) shift; mdir="$1" ;;
        --top-module) shift; top="$1" ;;
    esac
    shift
done
[ -n "$FAKE_BUILD_FAIL" ] && exit 1
mkdir -p "$mdir"
cat > "$mdir/V$top" <<'MODEL'
""" + FAKE_MODEL + """MODEL
chmod +x "$mdir/V$top"
"""

SEEDED_TB = 'module tb;\nreg [31:0] s;\ninitial if (!$value$plusargs("seed=%d", s)) $finish;\nendmodule\n'
PLAIN_TB = "module tb;\ninitial $finish;\nendmodule\n"
TINY = {"rtl/tiny.v": "module tiny;\nendmodule\n", "tb/tb.v": SEEDED_TB}
PLAIN = {"rtl/tiny.v": "module tiny;\nendmodule\n", "tb/tb.v": PLAIN_TB}
GATE = {"rtl/g.v": "module g;\nendmodule\n"}

BENCHMARKS = """
[[benchmark]]
name = "rtl-run"
description = "one design, one process"
designs = ["tiny"]
sims = ["icarus", "verilator"]

[[benchmark]]
name = "gate"
description = "a gate-level netlist with SDF"
designs = ["g"]
sims = ["icarus"]
unsupported = { verilator = "has no SDF annotation" }

[[benchmark]]
name = "regression"
description = "many tests, one process each"
designs = ["tiny"]
sims = ["icarus", "verilator"]
tests = 100
"""


def archive(directory, files, root="repo-abc123"):
    """A .tar.gz of one top-level directory holding `files`."""
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / "design.tar.gz"
    with tarfile.open(path, "w:gz") as tar:
        for name, text in files.items():
            data = text.encode()
            info = tarfile.TarInfo(f"{root}/{name}")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    return path, hashlib.sha256(path.read_bytes()).hexdigest()


def design(name="tiny", **overrides):
    """A fetched design that completes under both references."""
    entry = {
        "name": name,
        "description": "a design built by a test",
        "category": "test",
        "level": "rtl",
        "testbench": "verilog",
        "language": "Verilog-2005",
        "source": "https://github.com/example/tiny",
        "revision": "abcdef0123456789abcdef0123456789abcdef01",
        "url": "file:///nowhere/design.tar.gz",
        "sha256": "a" * 64,
        "licence": "MIT",
        "paths": ["rtl/tiny.v", "tb/tb.v"],
        "rtl": ["rtl/tiny.v"],
        "lines": 1,
        "top": "tb",
        "sources": ["rtl/tiny.v", "tb/tb.v"],
        "ci": True,
        "icarus": {"status": "completes"},
        "verilator": {"status": "completes"},
    }
    entry.update(overrides)
    return entry


def toml_value(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        return str(value)
    if isinstance(value, list):
        return "[" + ", ".join(toml_value(v) for v in value) + "]"
    if isinstance(value, dict):
        return "{ " + ", ".join(f"{k} = {toml_value(v)}" for k, v in value.items()) + " }"
    return '"' + value.replace('"', '\\"') + '"'


def manifest(path, designs, measurement=MEASUREMENT):
    """Write a corpus manifest of `designs` (each a dict of keys)."""
    text = "schema = 1\n" + measurement
    for entry in designs:
        text += "\n[[design]]\n"
        tables = {k: v for k, v in entry.items() if k in ("icarus", "verilator")}
        for key, value in entry.items():
            if key not in tables:
                text += f"{key} = {toml_value(value)}\n"
        for key, value in tables.items():
            text += f"\n[design.{key}]\n"
            text += "".join(f"{k} = {toml_value(v)}\n" for k, v in value.items())
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def fake_simulators(directory):
    directory.mkdir(parents=True, exist_ok=True)
    for name, body in (("iverilog", FAKE_IVERILOG), ("vvp", FAKE_MODEL), ("verilator", FAKE_VERILATOR)):
        script = directory / name
        script.write_text(body, encoding="utf-8")
        script.chmod(0o755)
    return directory


def gate():
    """A fetched gate-level design: one cell, so the manifest counts cells."""
    entry = design(name="g", level="gate", cells=1, rtl=["rtl/g.v"], paths=["rtl/g.v"], sources=["rtl/g.v"])
    entry.pop("lines")
    return entry


def digest_of(tests):
    text = "".join(f"{seed}:0000000{seed}\n" for seed in range(1, tests + 1))
    return hashlib.sha256(text.encode()).hexdigest()[:16]


class BenchCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = Path(self._tmp.name)
        self.home = self.tmp / "home"
        self.sims = fake_simulators(self.tmp / "bin")
        self.table = self.tmp / "benchmarks.toml"
        self.table.write_text(BENCHMARKS, encoding="utf-8")

    def tearDown(self):
        self._tmp.cleanup()

    def bench(self, *arguments, env=None, sim_bin="fake"):
        """Run tools/bench/bench with an isolated home and the fake simulators."""
        environment = {k: v for k, v in os.environ.items() if not k.startswith(("IAPYX_CORPUS_", "IAPYX_BENCH_"))}
        environment["IAPYX_CORPUS_HOME"] = str(self.home)
        if sim_bin == "fake":
            environment["IAPYX_CORPUS_SIM_BIN"] = str(self.sims)
        elif sim_bin:
            environment["IAPYX_CORPUS_SIM_BIN"] = str(sim_bin)
        environment.update(env or {})
        return subprocess.run(
            [sys.executable, str(SCRIPT), *arguments],
            cwd=str(REPO),
            env=environment,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            check=False,
        )

    def fetched(self, *entries):
        """Write a manifest whose fetched designs each point at their
        archive. The gate-level design of the benchmark table is always in
        it, since the table is validated against the whole manifest."""
        named = {entry["name"] for entry in entries}
        for filler in (design(), gate()):
            if filler["name"] not in named:
                entries = (*entries, filler)
        resolved = []
        for entry in entries:
            files = GATE if entry["name"] == "g" else (PLAIN if entry["name"] == "plain" else TINY)
            path, digest = archive(self.tmp / f"dist-{entry['name']}", files)
            values = dict(entry)
            values["url"] = path.as_uri()
            values["sha256"] = digest
            resolved.append(values)
        return manifest(self.tmp / "manifest.toml", resolved)

    def run_bench(self, path, *arguments, **options):
        return self.bench(
            "run", *arguments, "--manifest", str(path), "--benchmarks", str(self.table), **options
        )
