"""Archive fixtures and module loading for the tools' tests.

The tool scripts sit where the import system cannot reach them, with no `.py`
suffix or under a directory whose name has a dash, so a test that needs one,
or a module the tests share, loads it by path. The loader is the one the tools
themselves use, `load_module` of tools/module_loader.py, on hand here beside
`load_fixture`, which loads tools/corpus_fixture.py that way. A test reaches
this module by putting tools/ on `sys.path` first, since unittest's discovery
puts only the directory it starts from there. Standard library only.
"""

import hashlib
import io
import os
import subprocess
import sys
import tarfile
import time
from pathlib import Path

from module_loader import load_module

TOOLS = Path(__file__).resolve().parent


def tar_gz(path, members):
    """Write a tar.gz and return its path and SHA-256 hex digest.

    Map each member name to UTF-8 text, a (mode, text) pair, or None for a directory.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    with tarfile.open(path, "w:gz") as tar:
        for name, member in members.items():
            info = tarfile.TarInfo(name)
            if member is None:
                info.type = tarfile.DIRTYPE
                tar.addfile(info)
                continue
            if isinstance(member, tuple):
                info.mode, member = member
            data = member.encode("utf-8")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    return path, hashlib.sha256(path.read_bytes()).hexdigest()


def load_fixture():
    """tools/corpus_fixture.py, loaded as a module: the corpus fixtures the
    tools' tests share."""
    return load_module("corpus_fixture", TOOLS / "corpus_fixture.py")


def assert_cli_cancellation(case, script, arguments, environment, sim_bin, signum, *, seeds=()):
    """Cancel a runner after its fake simulators start; both the simulator
    and its same-group child must be stopped before writing a marker.

    For a parallel benchmark, let the unseeded startup probe complete and
    wait for every requested seed to start before cancelling the runner.
    """
    events = case.tmp / f"cancel-{signum}"
    events.mkdir()
    simulator = sim_bin / "vvp"
    simulator.write_text(
        f"#!{sys.executable}\n"
        "import os, subprocess, sys, time\n"
        "from pathlib import Path\n"
        "seed = next((arg[6:] for arg in sys.argv if arg.startswith('+seed=')), None)\n"
        "if seed is None and os.environ.get('CANCEL_SEEDED'):\n"
        "    print('$finish'); sys.exit(0)\n"
        "base = Path(os.environ['CANCEL_EVENTS']) / (seed or 'sim')\n"
        "child = 'import sys,time; time.sleep(2); open(sys.argv[1], \"w\").close()'\n"
        "subprocess.Popen([sys.executable, '-c', child, str(base.with_suffix('.child'))])\n"
        "base.with_suffix('.ready').touch()\n"
        "time.sleep(2)\n"
        "base.with_suffix('.parent').touch()\n",
        encoding="utf-8",
    )
    env = dict(environment, CANCEL_EVENTS=str(events), CANCEL_SEEDED="1" if seeds else "")
    expected = {f"{seed}.ready" for seed in seeds} if seeds else {"sim.ready"}
    with subprocess.Popen(
        [sys.executable, str(script), *arguments], env=env,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        start_new_session=True,
    ) as runner:
        try:
            deadline = time.monotonic() + 10
            while not expected.issubset(p.name for p in events.glob("*.ready")):
                case.assertIsNone(runner.poll(), "runner exited before the simulator started")
                case.assertLess(time.monotonic(), deadline, "simulator never started")
                time.sleep(0.02)
            os.killpg(runner.pid, signum)
            _, stderr = runner.communicate(timeout=5)
            case.assertEqual(runner.returncode, -signum, stderr)
            time.sleep(2.3)
            case.assertEqual(list(events.glob("*.parent")) + list(events.glob("*.child")), [])
            case.assertEqual({p.name for p in events.glob("*.ready")}, expected)
        finally:
            if runner.poll() is None:
                runner.kill()
