"""Corpus fixtures for the tools' tests: a design's archive, its manifest
entry, a manifest over the entries and the fake simulators a test installs.

tools/testsupport.py's `load_fixture()` loads this module by path for the bench
and corpus tests, so a change to the manifest schema is made here once. Nothing
here needs the network or a real simulator: a design's archive is a tar.gz
built on the spot and reached through file://, and the fake simulators are
shell scripts a test supplies, standing where `tools/oracle/oracle path` would
put the pinned binaries, or the recording simulators below. Standard library
only.
"""

import hashlib
import io
import json
import sys
import tarfile

REFERENCES = ("icarus", "verilator")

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


def fake_simulators(directory, **scripts):
    """Each `name=body` an executable script in `directory`; return the directory."""
    directory.mkdir(parents=True, exist_ok=True)
    for name, body in scripts.items():
        script = directory / name
        script.write_text(body, encoding="utf-8")
        script.chmod(0o755)
    return directory


RECORDING = """\
import json, os, shutil, sys
from pathlib import Path

with open(os.environ["FAKE_SIM_ARGS"], "a", encoding="utf-8") as log:
    log.write(json.dumps(sys.argv) + "\\n")
name = Path(sys.argv[0]).name
args = sys.argv[1:]
if name == "verilator" and "--Mdir" in args:
    top = args[args.index("--top-module") + 1]
    mdir = Path(args[args.index("--Mdir") + 1])
    mdir.mkdir(parents=True, exist_ok=True)
    shutil.copy(sys.argv[0], mdir / f"V{top}")
elif name != "iverilog":
    print("- $finish called at 10")
"""


def recording_simulators(directory):
    """The three simulators as one recorder in `directory`: every call appends
    its argument vector as a JSON line to the file `FAKE_SIM_ARGS` names. Called
    as verilator it copies itself to where the model is built, so the model's
    calls are recorded too; called as anything but iverilog it ends like a
    testbench that finishes. Returns the directory."""
    script = "#!" + sys.executable + "\n" + RECORDING
    return fake_simulators(directory, iverilog=script, vvp=script, verilator=script)


def recorded(calls):
    """The argument vectors the recording simulators were called with, in order."""
    return [json.loads(line) for line in calls.read_text(encoding="utf-8").splitlines()]
