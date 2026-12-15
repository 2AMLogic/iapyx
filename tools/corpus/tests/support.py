"""Helpers for the corpus tests: a manifest, an archive and fake simulators.

Nothing here needs the network or a real simulator. A design's archive is a
tar.gz built on the spot and reached through file://, and the simulators are
three shell scripts that stand where `tools/oracle/oracle path` would put the
pinned binaries.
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
SCRIPT = TOOLS / "corpus"
REPO = TOOLS.parent.parent
ROOT_MANIFEST = REPO / "corpus" / "manifest.toml"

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

FAKE_VVP = """#!/bin/sh
[ -n "$FAKE_HANG" ] && exec sleep 1000
if [ -n "$FAKE_STOP" ]; then echo '- $stop called at 0'; exit 0; fi
if [ -n "$FAKE_EXIT" ]; then echo "crash"; exit "$FAKE_EXIT"; fi
echo "hello from the testbench"
echo '- $finish called at 10 (unknown)'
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
printf '#!/bin/sh\\necho "hello from the testbench"\\necho %s\\n' "'- \\$finish called at 10'" > "$mdir/V$top"
chmod +x "$mdir/V$top"
"""

TINY = {"rtl/tiny.v": "module tiny;\nendmodule\n", "tb/tb.v": "module tb;\nendmodule\n"}
REFERENCES = ("icarus", "verilator")

# A stand-in for the cocotb runner: it records what it is asked to do and
# writes what a bench that passed leaves behind, the dump when the recipe
# asks for one.
FAKE_COCOTB = {
    "cocotb/__init__.py": "__version__ = '0.0.0'\n",
    "cocotb_tools/__init__.py": "",
    "cocotb_tools/runner.py": """\
import json
import os
from pathlib import Path

MAX_PARALLEL_BUILD_JOBS = 1


def get_runner(sim):
    return Runner(sim)


class Runner:
    def __init__(self, sim):
        self.sim = sim

    def build(self, **call):
        sources = [str(s) for s in call["sources"]]
        Path("build-call.json").write_text(
            json.dumps(
                {
                    "sources": sources,
                    "build_args": call["build_args"],
                    "waves": call["waves"],
                }
            )
        )
        self.dump = call["waves"] or any(s.endswith("iapyx_dump.v") for s in sources)

    def test(self, **call):
        Path("test-call.json").write_text(
            json.dumps(
                {
                    "waves": call["waves"],
                    "suffix": os.environ.get("SIM_CMD_SUFFIX"),
                    "extra_env": call["extra_env"],
                }
            )
        )
        Path("simulator.log").write_text("hello from the bench\\n")
        if self.dump:
            Path("dump.vcd").write_text("a dump")
        failures = 1 if os.environ.get("FAKE_COCOTB_FAIL") else 0
        Path("results.xml").write_text(
            f'<testsuite tests="1" failures="{failures}" errors="0"/>'
        )
""",
}


def fake_cocotb(directory):
    """Write the stand-in runner where PYTHONPATH finds it; return the directory."""
    for name, text in FAKE_COCOTB.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return directory


def cocotb_design(name="tiny", **overrides):
    """A fetched cocotb design; its bench runs through the stand-in runner."""
    entry = design(
        name, testbench="cocotb", test_module="test_module", sources=["rtl/tiny.v"]
    )
    entry.update(overrides)
    return entry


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
    """A fetched Verilog design that completes under both references."""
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
        "lines": 2,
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
    """Write a manifest of `designs` (each a dict of keys) and return its path."""
    text = "schema = 1\n" + measurement
    for entry in designs:
        text += "\n[[design]]\n"
        tables = {k: v for k, v in entry.items() if k in REFERENCES}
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
    for name, body in (("iverilog", FAKE_IVERILOG), ("vvp", FAKE_VVP), ("verilator", FAKE_VERILATOR)):
        script = directory / name
        script.write_text(body, encoding="utf-8")
        script.chmod(0o755)
    return directory


def corpus(home, *arguments, env=None, sim_bin=None):
    """Run tools/corpus/corpus with an isolated home; return the completed run."""
    environment = {k: v for k, v in os.environ.items() if not k.startswith("IAPYX_CORPUS_")}
    environment["IAPYX_CORPUS_HOME"] = str(home)
    if sim_bin:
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


def fetched_entry(entry, path, digest):
    """`entry` pointing at the archive at `path`, unless it names its own digest."""
    values = dict(entry)
    if values.get("sha256") == "a" * 64:
        values["sha256"] = digest
    values["url"] = path.as_uri()
    return values


class CorpusCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = Path(self._tmp.name)
        self.home = self.tmp / "home"
        self.sims = fake_simulators(self.tmp / "bin")

    def tearDown(self):
        self._tmp.cleanup()

    def corpus(self, *arguments, env=None, sim_bin="fake"):
        """`corpus` with the fake simulators on PATH unless `sim_bin` says otherwise."""
        return corpus(self.home, *arguments, env=env, sim_bin=self.sims if sim_bin == "fake" else sim_bin)

    def design_home(self, name="tiny"):
        return self.home / "designs" / name

    def fetched(self, entry=None, files=None, name="tiny"):
        """Write a manifest with one fetched design whose archive exists."""
        path, digest = archive(self.tmp / f"dist-{name}", files or TINY)
        return manifest(self.tmp / f"{name}-manifest.toml", [fetched_entry(entry or design(name), path, digest)])

    def fetched_cocotb(self, entry=None, name="tiny"):
        """`fetched` for a cocotb design; the stand-in runner is written where `self.cocotb_env` finds it."""
        self.cocotb_env = {"PYTHONPATH": str(fake_cocotb(self.tmp / "fake"))}
        return self.fetched(entry or cocotb_design(name), name=name)

    def fetched_entries(self, *entries):
        """The `entries`, each pointing at its own archive, for one manifest."""
        return [
            fetched_entry(entry, *archive(self.tmp / f"dist-{entry['name']}", TINY))
            for entry in entries
        ]
