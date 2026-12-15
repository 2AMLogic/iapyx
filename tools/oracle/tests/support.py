import hashlib
import importlib.machinery
import importlib.util
import io
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

ORACLE_DIR = Path(__file__).resolve().parent.parent
ORACLE = ORACLE_DIR / "oracle"
PIN_KEYS = ("version", "url", "sha256")
FAKE_OUTPUT = ["cycle=0 reset=1 en=0 count=0", "cycle=1 reset=0 en=1 count=1"]

CONFIGURE = """\
#!/bin/sh
echo configure >> "$IAPYX_ORACLE_HOME/calls"
echo "PREFIX = ${1#--prefix=}" > prefix.mk
exit 0
"""

MAKEFILE = """\
include prefix.mk
all:
\t@echo build >> $(IAPYX_ORACLE_HOME)/calls

install:
\t@mkdir -p $(DESTDIR)$(PREFIX)/bin
\t@cp iverilog vvp verilator $(DESTDIR)$(PREFIX)/bin
"""

FAKE_IVERILOG = """\
#!/bin/sh
if [ "$1" = "-V" ]; then
    echo "Icarus Verilog version __IVERILOG_VERSION__ (stable) (fake)"
    echo "Copyright (c) 2000-2099 Nobody"
    exit 0
fi
echo "iverilog $*" >> "$IAPYX_ORACLE_HOME/argv"
echo "fake iverilog $*"
[ "$1" = "-broken" ] && exit 3
exit 0
"""

FAKE_VVP = """\
#!/bin/sh
echo "vvp $*" >> "$IAPYX_ORACLE_HOME/argv"
printf '%s\\n' __QUOTED_OUTPUT__
echo "fake_tb.v:9: \\$finish called at 70000 (1ps)"
"""

FAKE_VERILATOR = """\
#!/bin/sh
if [ "$1" = "--version" ]; then
    echo "Verilator __VERILATOR_VERSION__ 2099-01-01 rev vUNKNOWN"
    exit 0
fi
echo "verilator $*" >> "$IAPYX_ORACLE_HOME/argv"
echo "fake verilator $*"
mdir=obj_dir
top=
while [ $# -gt 0 ]; do
    case "$1" in
        --Mdir) mdir=$2; shift 2 ;;
        --top-module) top=$2; shift 2 ;;
        *) shift ;;
    esac
done
mkdir -p "$mdir"
cat > "$mdir/V$top" <<'MODEL'
#!/bin/sh
printf '%s\\n' __QUOTED_OUTPUT__
echo "- fake_tb.v:9: Verilog \\$finish"
echo "- S i m u l a t i o n   R e p o r t: Verilator __VERILATOR_VERSION__ 2099-01-01"
echo "- Verilator: \\$finish at 70ns; walltime 0.000 s; speed 1.658 ms/s"
MODEL
chmod +x "$mdir/V$top"
exit 0
"""


def load_oracle():
    loader = importlib.machinery.SourceFileLoader("oracle", str(ORACLE))
    spec = importlib.util.spec_from_loader("oracle", loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


def quoted(lines):
    return " ".join('"' + line.replace('"', '\\"') + '"' for line in lines)


def fake_archive(
    directory,
    name,
    iverilog_version,
    verilator_version,
    output,
    makefile=MAKEFILE,
    verilator_output=None,
):
    verilator_output = verilator_output if verilator_output is not None else output
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{name}.tar.gz"
    files = {
        "configure": (0o755, CONFIGURE),
        "Makefile": (0o644, makefile),
        "iverilog": (
            0o755,
            FAKE_IVERILOG.replace("__IVERILOG_VERSION__", iverilog_version),
        ),
        "vvp": (0o755, FAKE_VVP.replace("__QUOTED_OUTPUT__", quoted(output))),
        "verilator": (
            0o755,
            FAKE_VERILATOR.replace("__VERILATOR_VERSION__", verilator_version).replace(
                "__QUOTED_OUTPUT__", quoted(verilator_output)
            ),
        ),
    }
    with tarfile.open(path, "w:gz") as tar:
        for filename, (mode, text) in files.items():
            data = text.encode("utf-8")
            info = tarfile.TarInfo(f"{name}/{filename}")
            info.mode = mode
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    return {
        "url": path.as_uri(),
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    }


def write_pins(path, blocks):
    text = ""
    for tool, block in blocks.items():
        text += f"[{tool}]\n"
        for key in PIN_KEYS:
            text += f'{key} = "{block[key]}"\n'
        text += "\n"
    path.write_text(text, encoding="utf-8")
    return path


def fake_pins(path, archive, iverilog_version="99.0", verilator_version="99.1"):
    return write_pins(
        path,
        {
            "iverilog": {"version": iverilog_version, **archive},
            "verilator": {"version": verilator_version, **archive},
        },
    )


def write_design(directory, expected):
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "counter.v").write_text(
        "module counter; endmodule\n", encoding="utf-8"
    )
    (directory / "counter_tb.v").write_text(
        "module counter_tb; endmodule\n", encoding="utf-8"
    )
    (directory / "expected.txt").write_text(
        "\n".join(expected) + "\n", encoding="utf-8"
    )
    return directory


class OracleTestCase(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="iapyx-oracle-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.home = self.tmp / "home"
        self.pins = self.tmp / "pins.toml"
        self.archive = fake_archive(
            self.tmp / "src", "fake", "99.0", "99.1", FAKE_OUTPUT
        )
        fake_pins(self.pins, self.archive)

    def environment(self, **overrides):
        env = {
            "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
            "IAPYX_ORACLE_HOME": str(self.home),
            "IAPYX_ORACLE_PINS": str(self.pins),
            "IAPYX_ORACLE_JOBS": "2",
        }
        for key, value in overrides.items():
            if value is None:
                env.pop(key, None)
            else:
                env[key] = value
        return env

    def oracle(self, *args, **overrides):
        cmd = [sys.executable, str(ORACLE), *map(str, args)]
        result = subprocess.run(
            cmd,
            check=False,
            capture_output=True,
            text=True,
            env=self.environment(**overrides),
        )
        result.lines = result.stdout.splitlines()
        return result

    def symlink(self, name):
        bindir = self.tmp / "bin"
        bindir.mkdir(exist_ok=True)
        link = bindir / name
        if link.is_symlink():
            link.unlink()
        os.symlink(ORACLE, link)
        return link

    def via_symlink(self, name, *args, **overrides):
        cmd = [sys.executable, str(self.symlink(name)), *map(str, args)]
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
        path = self.home / "calls"
        return path.read_text(encoding="utf-8").splitlines() if path.exists() else []

    def build_count(self):
        return self.calls().count("build")
