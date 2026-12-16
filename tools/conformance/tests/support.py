import hashlib
import importlib.machinery
import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

TOOL_DIR = Path(__file__).resolve().parent.parent
CONFORMANCE = TOOL_DIR / "conformance"
REPO = TOOL_DIR.parent.parent
PIN_KEYS = ("revision", "url", "sha256", "licence")
REVISION = "c" * 40

# The time limit every phase of a stub meant to finish gets. A stub needs a
# few hundredths of that, so a loaded runner cannot turn its `fail` or
# `unsupported` into a `timeout`. The hanging test names its own `:timeout:`
# so no run waits this long for it.
STUB_TIMEOUT = 30

LICENSE = "Copyright (C) 2099 Nobody\nISC permission text.\n"

LRM = (
    "# tag<tab>description<tab>url\n"
    "uvm\tTests imported from UVM\thttps://example.invalid/uvm\n"
    "5\tLexical conventions\n"
    "5.7.1\tInteger literal constants\n"
    "7\tAggregate data types\n"
    "7.4\tPacked and unpacked arrays\n"
    "9\tProcesses\n"
    "uvm-req\tUVM Prerequisites\n"
)

LIBS = json.dumps(
    {
        "uvm": {
            "files": ["tests/uvm/src/uvm_pkg.sv"],
            "incdirs": ["tests/uvm/src"],
        }
    }
)

# A test file is a short header of metadata lines and, for the fake
# simulators, one `//@` directive that says how they behave with it.
HEADER = """\
/*
:name: %(name)s
:description: %(description)s
:tags: %(tags)s
%(extra)s*/
"""


def test_file(name, tags, body="module top(); endmodule\n", **extra):
    lines = []
    for key in ("type", "should_fail_because", "top_module", "defines", "timeout"):
        if key in extra:
            lines.append(f":{key}: {extra[key]}")
    for key in sorted(extra):
        if key.startswith("runner_") and key.endswith("_flags"):
            lines.append(f":{key}: {extra[key]}")
    header = HEADER % {
        "name": name,
        "description": extra.get("description", "A test"),
        "tags": tags,
        "extra": "".join(line + "\n" for line in lines),
    }
    return header + body


def write_suite(root, files, libraries=LIBS, third_party=()):
    tests = root / "tests"
    for relative, text in files.items():
        path = tests / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    (root / "LICENSE").write_text(LICENSE, encoding="utf-8")
    lrm = root / "conf" / "lrm.conf"
    lrm.parent.mkdir(parents=True, exist_ok=True)
    lrm.write_text(LRM, encoding="utf-8")
    if libraries is not None:
        libs = root / "conf" / "runners" / "libs.json"
        libs.parent.mkdir(parents=True, exist_ok=True)
        libs.write_text(libraries, encoding="utf-8")
    for relative in third_party:
        path = root / "third_party" / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("package uvm_pkg; endpackage\n", encoding="utf-8")
    return root


def fake_archive(directory, name, files):
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{name}.tar.gz"
    with tarfile.open(path, "w:gz") as tar:
        files = {"LICENSE": LICENSE, **files}
        for relative, text in files.items():
            data = text.encode("utf-8")
            info = tarfile.TarInfo(f"{name}/{relative}")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    return {
        "url": path.as_uri(),
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    }


def write_pin(path, archive, revision=REVISION):
    text = f'[sv-tests]\nrevision = "{revision}"\n'
    text += "".join(f'{key} = "{archive[key]}"\n' for key in ("url", "sha256"))
    text += 'licence = "ISC"\n'
    path.write_text(text, encoding="utf-8")
    return path


FAKE_SIMULATOR = """\
#!/usr/bin/env python3
import os
import pathlib
import signal
import sys
import time

name = os.environ.get("FAKE_NAME") or pathlib.Path(sys.argv[0]).name
args = sys.argv[1:]
with open(os.environ["FAKE_LOG"], "a") as log:
    log.write(name + " " + " ".join(args) + "\\n")


def sources():
    return [a for a in args if a.endswith(".sv")]


def directive(path):
    for line in pathlib.Path(path).read_text().splitlines():
        if line.startswith("//@"):
            return line[3:].strip()
    return ""


def behave(act, phase):
    if act == "crash":
        os.kill(os.getpid(), signal.SIGSEGV)
    # `hang` hangs only while simulating: the shared suite's hanging test has
    # no per-test limit to end its build early, so every run would wait for
    # --build-timeout. `hang-build` hangs only while building, for the one
    # suite that tests --build-timeout. The sleep outlasts any limit the
    # tests pass, so a hang is always recorded as a timeout.
    if (act, phase) in (("hang", "run"), ("hang-build", "build")):
        time.sleep(60)


if name == "iverilog":
    if args[:1] == ["-V"]:
        print("Icarus Verilog version 99.0 (stable) (fake)")
        sys.exit(0)
    out = pathlib.Path(args[args.index("-o") + 1])
    text = pathlib.Path(sources()[0]).read_text()
    act = directive(sources()[0])
    if act == "reject":
        print("error: bad source")
        sys.exit(2)
    if act == "sorry":
        print("sorry: fake construct not supported.")
        sys.exit(1)
    behave(act, "build")
    out.write_text(text)
    sys.exit(0)

if name == "verilator":
    if args[:1] == ["--version"]:
        print("Verilator 99.1 2099-01-01 rev vUNKNOWN")
        sys.exit(0)
    mdir = pathlib.Path(args[args.index("--Mdir") + 1])
    top = pathlib.Path(sources()[0]).stem
    if "--top-module" in args:
        top = args[args.index("--top-module") + 1]
    act = directive(sources()[0])
    if act == "reject":
        print("%Error: bad source")
        sys.exit(1)
    if act == "sorry":
        print("%Error-unsupported: fake construct")
        sys.exit(1)
    behave(act, "build")
    mdir.mkdir(parents=True, exist_ok=True)
    model = mdir / ("V" + top)
    model.write_text(
        "#!/bin/sh\\nFAKE_NAME=V%s exec \\"%s\\" \\"%s\\" \\"%s\\"\\n"
        % (top, sys.executable, os.environ["FAKE_SIMULATOR"], sources()[0])
    )
    model.chmod(0o755)
    sys.exit(0)

# vvp and a Verilator model: the simulation phase.
act = directive(args[0])
if act == "stop":
    print("top.sv:9: $stop called at 0 (1s)")
    sys.exit(0)
if act == "fatal":
    print("FATAL: top.sv:9: boom")
    sys.exit(1)
if act in ("assert-ok", "assert-bad", "assert-odd"):
    print(":assert: (1 == %d)" % (1 if act == "assert-ok" else 2))
    if act == "assert-odd":
        print(":assert: (x == 1)")
        print(":assert: ('ff' == 'ff')")
    sys.exit(0)
if act == "runtime-sorry":
    print("sorry: not supported at run time")
    sys.exit(1)
if act == "load-error":
    print("top.vvp: Program not runnable, 1 errors.")
    sys.exit(1)
behave(act, "run")
sys.exit(0)
"""


class ConformanceTestCase(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="iapyx-conformance-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.home = self.tmp / "home"
        self.pin = self.tmp / "suite.toml"
        self.log = self.tmp / "calls"
        self.fake = self.tmp / "fakesim.py"
        self.fake.write_text(FAKE_SIMULATOR, encoding="utf-8")
        self.fake.chmod(0o755)
        self.bin = self.tmp / "bin"
        self.bin.mkdir()
        for name in ("iverilog", "vvp", "verilator"):
            link = self.bin / name
            link.symlink_to(self.fake)

    def environment(self, **overrides):
        env = {
            "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
            "IAPYX_CONFORMANCE_HOME": str(self.home),
            "IAPYX_CONFORMANCE_PIN": str(self.pin),
            "IAPYX_CONFORMANCE_IVERILOG": str(self.bin / "iverilog"),
            "IAPYX_CONFORMANCE_VVP": str(self.bin / "vvp"),
            "IAPYX_CONFORMANCE_VERILATOR": str(self.bin / "verilator"),
            "FAKE_LOG": str(self.log),
            "FAKE_SIMULATOR": str(self.fake),
        }
        for key, value in overrides.items():
            if value is None:
                env.pop(key, None)
            else:
                env[key] = value
        return env

    def conformance(self, *args, **overrides):
        cmd = [sys.executable, str(CONFORMANCE), *map(str, args)]
        result = subprocess.run(
            cmd,
            check=False,
            capture_output=True,
            text=True,
            env=self.environment(**overrides),
        )
        result.lines = result.stdout.splitlines()
        return result

    def calls(self):
        return self.log.read_text().splitlines() if self.log.exists() else []

    def archive(self, files, name="sv-tests", libraries=LIBS, third_party=()):
        root = self.tmp / "tree" / name
        shutil.rmtree(self.tmp / "tree", ignore_errors=True)
        return fake_archive(
            self.tmp / "src",
            name,
            archive_files(write_suite(root, files, libraries, third_party), name),
        )

    def outcomes(self, *args, **overrides):
        # Every run gets the stubs' limit unless a test names its own.
        args = ("--timeout", STUB_TIMEOUT, "--build-timeout", STUB_TIMEOUT, *args)
        result = self.conformance(
            "run", "--out", self.tmp / "results.json", *args, **overrides
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads((self.tmp / "results.json").read_text(encoding="utf-8"))


def archive_files(root, name):
    files = {}
    for path in sorted(root.rglob("*")):
        if path.is_file():
            files[path.relative_to(root).as_posix()] = path.read_text(encoding="utf-8")
    return files


def load_conformance():
    loader = importlib.machinery.SourceFileLoader("conformance", str(CONFORMANCE))
    spec = importlib.util.spec_from_loader("conformance", loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


def phase(returncode=0, output="", timed_out=False):
    return {
        "returncode": returncode,
        "output": output,
        "timed_out": timed_out,
        "seconds": 0.1,
    }
