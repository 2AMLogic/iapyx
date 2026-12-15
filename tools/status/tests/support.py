"""Helpers for the status tool's tests: a suite, the commands iapyx is
given and the corpus. Nothing here needs the network or a real simulator:
the suite is an archive built on the spot and reached through file://, the
way tools/conformance/tests/support.py builds it; the commands are shell
scripts standing where cargo would put iapyx; the designs are
tools/corpus_fixture.py's.
"""

import importlib.machinery
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
SCRIPT = TOOLS / "status"
REPO = TOOLS.parent.parent

FAKE_IAPYX = """#!/bin/sh
# A stand-in for an iapyx command: it writes the file `-o` names and accepts
# the test, unless its file matches a pattern of FAKE_IAPYX_REFUSE (a shell
# pattern; several are separated by spaces).
while [ $# -gt 0 ]; do
    case "$1" in
        -o) shift; out="$1" ;;
        -*) ;;
        *) file="$1" ;;
    esac
    shift
done
for pattern in $FAKE_IAPYX_REFUSE; do
    case "$file" in
        $pattern) echo "error: refused"; exit 1 ;;
    esac
done
echo "preprocessed" > "$out"
"""

FAKE_SIMULATOR = """#!/bin/sh
# A stand-in for an iapyx simulator: `-o OUT SOURCES...` writes a program that
# calls `$finish`; anything else on the command line is taken as given. A
# design whose directory is named `tiny-fail` does not build; `tiny-nofinish`
# builds a program that ends without `$finish`.
if [ "$1" = "-o" ]; then
    out="$2"; shift 2
    for f in "$@"; do
        case "$f" in
            */tiny-fail/*) echo "error: cannot build"; exit 3 ;;
            */tiny-nofinish/*)
                printf '#!/bin/sh\\necho "ran to the end of the time"\\n' > "$out"
                chmod +x "$out"; exit 0 ;;
        esac
    done
    printf '#!/bin/sh\\necho "- \\$finish called at 10"\\n' > "$out"
    chmod +x "$out"
    exit 0
fi
echo "not a build" >&2
exit 9
"""


def load(path, name):
    loader = importlib.machinery.SourceFileLoader(name, str(path))
    spec = importlib.util.spec_from_loader(name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


CONFORMANCE = load(TOOLS.parent / "conformance" / "tests" / "support.py", "conformance_support")
FIXTURE = load(TOOLS.parent / "corpus_fixture.py", "corpus_fixture")

test_file = CONFORMANCE.test_file
archive = FIXTURE.archive
design = FIXTURE.design
manifest = FIXTURE.manifest

# Three tests of the preprocessing stage, one of them illegal, one of the
# simulation stage and one of no stage at all: the last is selected by the
# parsing and the elaboration stages only.
SUITE = {
    "chapter-5/5.7.1--int-literals.sv": test_file(
        "int_literals", "5.7.1", type="preprocessing"
    ),
    "chapter-7/7.4--arrays.sv": test_file("arrays", "7.4", type="preprocessing"),
    "chapter-7/7.4--arrays-bad.sv": test_file(
        "arrays_bad", "7.4", type="preprocessing", should_fail_because="not legal here"
    ),
    "chapter-9/9.1--processes.sv": test_file("processes", "9.1", type="simulation"),
    "chapter-9/9.2--blocks.sv": test_file("blocks", "9.2"),
}
TINY = {"rtl/tiny.v": "module tiny;\nendmodule\n", "tb/tb.v": "module tb;\nendmodule\n"}
REVISION = CONFORMANCE.REVISION


def fake_suite(directory):
    """A pinned suite archive holding SUITE; returns the pin file's path."""
    root = directory / "tree" / "sv-tests"
    shutil.rmtree(directory / "tree", ignore_errors=True)
    CONFORMANCE.write_suite(root, SUITE)
    files = {}
    for path in sorted(root.rglob("*")):
        if path.is_file():
            files[path.relative_to(root).as_posix()] = path.read_text(encoding="utf-8")
    packed = CONFORMANCE.fake_archive(directory / "src", "sv-tests", files)
    return CONFORMANCE.write_pin(directory / "suite.toml", packed)


def script(directory, name, body):
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / name
    path.write_text(body, encoding="utf-8")
    path.chmod(0o755)
    return path


def write_config(path, conformance=(), corpus=None):
    """A status.toml with the `conformance` targets and, when `corpus` names
    a simulator, the two commands a Verilog testbench is given."""
    text = "schema = 1\n"
    for target in conformance:
        text += "\n[[conformance]]\n"
        for key, value in target.items():
            text += f'{key} = "{value}"\n'
    if corpus:
        text += "\n[corpus.verilog]\n"
        text += f'build = "{corpus} -o {{work}}/a.out {{sources}}"\n'
        text += 'run = "{work}/a.out"\n'
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def record(markdown):
    """The record a report carries between its marker lines."""
    lines = markdown.splitlines()
    start = lines.index("<!-- iapyx-status")
    end = index_after(lines, start, "-->")
    return json.loads("\n".join(lines[start + 1 : end]))


def index_after(lines, start, line):
    for number in range(start + 1, len(lines)):
        if lines[number] == line:
            return number
    raise ValueError(f"no {line!r} line closes the record")


def table(markdown, header):
    """The rows of the table whose header line is `header`, as lists of cells."""
    lines = markdown.splitlines()
    start = lines.index(header)
    rows = []
    for line in lines[start + 2 :]:
        if not line.startswith("|"):
            break
        rows.append([cell.strip() for cell in line.strip().strip("|").split("|")])
    return rows


class StatusCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(self._tmp.name)
        self.bin = self.tmp / "bin"
        self.iapyx = script(self.bin, "fake-iapyx", FAKE_IAPYX)
        self.simulator = script(self.bin, "fake-sim", FAKE_SIMULATOR)
        self.pin = fake_suite(self.tmp)
        self.out = self.tmp / "status.md"
        self.config = self.tmp / "status.toml"
        self.manifest = self.tmp / "manifest.toml"
        self.designs(design("tiny"))
        write_config(
            self.config,
            [{"stage": "preprocessing", "run": f"{self.iapyx} -o {{work}}/pp.v {{file}}"}],
        )

    def environment(self, **overrides):
        env = {k: v for k, v in os.environ.items() if not k.startswith("IAPYX_")}
        env.update(
            PATH=os.environ.get("PATH", "/usr/bin:/bin"),
            IAPYX_CONFORMANCE_HOME=str(self.tmp / "conformance-home"),
            IAPYX_CONFORMANCE_PIN=str(self.pin),
            IAPYX_CORPUS_HOME=str(self.tmp / "corpus-home"),
            IAPYX_CORPUS_MANIFEST=str(self.manifest),
            IAPYX_STATUS_CONFIG=str(self.config),
        )
        for key, value in overrides.items():
            if value is None:
                env.pop(key, None)
            else:
                env[key] = value
        return env

    def status(self, *arguments, **overrides):
        """Run tools/status/status from the repository root."""
        return subprocess.run(
            [sys.executable, str(SCRIPT), *map(str, arguments)],
            cwd=str(REPO),
            env=self.environment(**overrides),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            check=False,
        )

    def write(self, *arguments, **overrides):
        """Run the tool on `self.out`; return the completed process."""
        return self.status("--out", self.out, *arguments, **overrides)

    def written(self):
        return self.out.read_text(encoding="utf-8")

    def designs(self, *entries):
        """A manifest of the `entries`, each pointing at its own archive."""
        rows = []
        for entry in entries:
            path, sha = archive(self.tmp / f"dist-{entry['name']}", TINY)
            values = dict(entry)
            values["sha256"] = sha
            values["url"] = path.as_uri()
            rows.append(values)
        return manifest(self.manifest, rows)


if __name__ == "__main__":
    unittest.main()
