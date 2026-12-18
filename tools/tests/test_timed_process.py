"""tools/timed_process.py, the child process with a time limit that the
simulator runners share: what it returns for a process that exits and for one
that outlives its limit with children of its own behind it, the directory,
environment and stdin it gives the child, and the two runners that delegate
to it, tools/corpus/corpus `timed_run` and tools/conformance/conformance
`run_phase`, with the contract each keeps.

Nothing here needs a simulator. The fake one, `SPAWNER`, prints `started`
and hangs after starting a child that writes its marker `CHILD_DELAY`
seconds in: a runner that ends the simulator alone leaves the child to
write it."""

import locale
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
PROCESS = TOOLS / "timed_process.py"
CORPUS = TOOLS / "corpus" / "corpus"
CONFORMANCE = TOOLS / "conformance" / "conformance"
NEEDS_TOMLLIB = "tools/corpus/corpus imports tomllib (Python 3.11)"

SPAWNER = """\
import subprocess
import sys
import time

child = "import sys, time; time.sleep(float(sys.argv[2])); open(sys.argv[1], 'w').write('late')"
subprocess.Popen([sys.executable, "-c", child, sys.argv[1], sys.argv[2]])
print("started", flush=True)
if len(sys.argv) > 3:
    open(sys.argv[3], "w").write("ready")
time.sleep(60)
"""
HOLDER = """\
import subprocess
import sys
import time

child = "import time; time.sleep(60)"
holder = subprocess.Popen([sys.executable, "-c", child], start_new_session=True)
open(sys.argv[1], "w").write(str(holder.pid))
print("started", flush=True)
time.sleep(60)
"""
INTERRUPTED = """\
import os
import signal
import sys

sys.path.insert(0, sys.argv[1])
import timed_process

signal.signal(signal.SIGINT, signal.default_int_handler)
try:
    timed_process.run(sys.argv[2:], os.getcwd(), 60)
except KeyboardInterrupt:
    print("interrupted", flush=True)
try:
    os.waitpid(-1, os.WNOHANG)
except ChildProcessError:
    print("reaped", flush=True)
"""

CANCEL_DURING_LAUNCH = """\
import concurrent.futures
import os
import signal
import subprocess
import sys
import time

sys.path.insert(0, sys.argv[1])
import timed_process

original = subprocess.Popen
def launch(*args, **kwargs):
    proc = original(*args, **kwargs)
    print(proc.pid, flush=True)
    # The process is running but Popen has not returned to the registry.
    os.kill(os.getpid(), signal.SIGTERM)
    time.sleep(0.1)
    return proc

timed_process.install_cancellation_handlers()
subprocess.Popen = launch
if sys.argv[2] == "worker":
    with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
        pool.submit(timed_process.run, sys.argv[3:], os.getcwd(), 60).result()
else:
    timed_process.run(sys.argv[3:], os.getcwd(), 60)
"""
CHILD_DELAY = 2
MARGIN = 0.3
TIMEOUT = 1

EXITING = (
    "import sys; print('out', flush=True); print('err', file=sys.stderr); sys.exit(int(sys.argv[1]))"
)
READS_STDIN = "import sys; print('read: ' + sys.stdin.readline().rstrip())"
UNDECODABLE = r"import sys; sys.stdout.buffer.write(b'\xff\xfebad bytes\n')"

sys.path.insert(0, str(TOOLS))

from testsupport import load_module  # noqa: E402


def load_process():
    return load_module("timed_process", PROCESS)


def load_corpus():
    return load_module("corpus", CORPUS)


def load_conformance():
    return load_module("conformance", CONFORMANCE)


class Stub:
    """A stand-in for tools/timed_process.py: what `run` is called with, and
    the result it hands back."""

    def __init__(self, result):
        self.result = result
        self.calls = []

    def run(self, *arguments, **keywords):
        self.calls.append((arguments, keywords))
        return self.result


class ProcessCase(unittest.TestCase):
    @property
    def process(self):
        """The helper, loaded by the first test that uses it, so a test that
        does not need it can run where the helper is missing."""
        if self._process is None:
            self._process = load_process()
        return self._process

    def setUp(self):
        self._process = None
        self.tmp = Path(tempfile.mkdtemp(prefix="iapyx-timed-process-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.marker = self.tmp / "marker"
        spawner = self.tmp / "spawner.py"
        spawner.write_text(SPAWNER, encoding="utf-8")
        self.spawner = [sys.executable, str(spawner), str(self.marker), str(CHILD_DELAY)]
        self.env = {"PATH": os.environ.get("PATH", "")}

    def python(self, *arguments):
        return [sys.executable, "-c", *arguments]

    def stub(self, **result):
        return Stub(self.process.Result(**result))

    @staticmethod
    def kill_holder(pidfile):
        try:
            os.kill(int(pidfile.read_text()), signal.SIGKILL)
        except (OSError, ValueError):
            pass

    def let_the_child_write(self, launched):
        """Wait until a child started at `launched` or later has had its delay."""
        time.sleep(max(0, launched + CHILD_DELAY + MARGIN - time.monotonic()))

    def with_stdin(self, text, run):
        """`run()`, with this process reading `text` as its stdin."""
        read, write = os.pipe()
        os.write(write, text.encode("utf-8"))
        os.close(write)
        if read == 0:
            # fd 0 was closed, so the pipe took it: it is already the stdin,
            # once the child may inherit it as `dup2` would have made it.
            saved = None
            os.set_inheritable(0, True)
        else:
            try:
                saved = os.dup(0)
            except OSError:
                saved = None
            os.dup2(read, 0)
            os.close(read)
        try:
            return run()
        finally:
            if saved is None:
                os.close(0)
            else:
                os.dup2(saved, 0)
                os.close(saved)


class RunTest(ProcessCase):
    def test_a_process_that_exits_is_returned_with_its_status_its_output_and_its_time(self):
        result = self.process.run(self.python(EXITING, "0"), self.tmp, TIMEOUT)
        self.assertEqual(
            (result.returncode, result.timed_out, result.output), (0, False, "out\nerr\n")
        )
        self.assertIsInstance(result.seconds, float)
        self.assertGreater(result.seconds, 0.0)

    def test_a_nonzero_exit_keeps_its_status(self):
        result = self.process.run(self.python(EXITING, "3"), self.tmp, TIMEOUT)
        self.assertEqual((result.returncode, result.timed_out), (3, False))

    def test_output_it_cannot_decode_is_returned_with_the_bytes_replaced(self):
        raw = b"\xff\xfebad bytes\n"
        expected = raw.decode(locale.getpreferredencoding(False), "replace")
        result = self.process.run(self.python(UNDECODABLE), self.tmp, TIMEOUT)
        self.assertEqual(result.output, expected)

    def test_the_command_runs_in_the_directory_it_is_given(self):
        result = self.process.run(self.python("import os; print(os.getcwd())"), self.tmp, TIMEOUT)
        self.assertEqual(result.output, f"{self.tmp.resolve()}\n")

    def test_an_environment_it_is_given_replaces_the_runners(self):
        script = self.python(
            "import os; print(os.environ.get('TIMED_PROCESS_PROBE'), os.environ.get('PATH'))"
        )
        result = self.process.run(script, self.tmp, TIMEOUT, env={"TIMED_PROCESS_PROBE": "given"})
        self.assertEqual(result.output, "given None\n")

    def test_without_an_environment_the_child_has_the_runners(self):
        os.environ["TIMED_PROCESS_PROBE"] = "the runner's"
        self.addCleanup(os.environ.pop, "TIMED_PROCESS_PROBE", None)
        result = self.process.run(
            self.python("import os; print(os.environ['TIMED_PROCESS_PROBE'])"), self.tmp, TIMEOUT
        )
        self.assertEqual(result.output, "the runner's\n")

    def test_without_a_stdin_the_child_reads_the_runners(self):
        result = self.with_stdin(
            "from the runner\n", lambda: self.process.run(self.python(READS_STDIN), self.tmp, TIMEOUT)
        )
        self.assertEqual((result.returncode, result.output), (0, "read: from the runner\n"))

    def test_a_stdin_the_runner_names_is_the_childs(self):
        result = self.with_stdin(
            "from the runner\n",
            lambda: self.process.run(self.python(READS_STDIN), self.tmp, TIMEOUT, stdin=subprocess.DEVNULL),
        )
        self.assertEqual((result.returncode, result.output), (0, "read: \n"))

    def test_a_process_that_outlives_its_limit_is_killed_with_the_children_it_left_behind(self):
        launched = time.monotonic()
        result = self.process.run(self.spawner, self.tmp, TIMEOUT)
        self.let_the_child_write(launched)
        self.assertEqual((result.returncode, result.timed_out, result.output), (-9, True, "started\n"))
        self.assertGreaterEqual(result.seconds, TIMEOUT)
        self.assertLess(result.seconds, TIMEOUT + CHILD_DELAY)
        self.assertFalse(self.marker.exists())

    def test_a_process_holding_the_output_open_does_not_keep_the_runner_waiting(self):
        self.process.DRAIN_SECONDS = 0.2
        pidfile = self.tmp / "holder.pid"
        holder = self.tmp / "holder.py"
        holder.write_text(HOLDER, encoding="utf-8")
        self.addCleanup(self.kill_holder, pidfile)
        result = self.process.run([sys.executable, str(holder), str(pidfile)], self.tmp, 0.3)
        pid = int(pidfile.read_text())
        os.kill(pid, 0)  # still alive, so the runner did not wait for it
        self.assertEqual((result.returncode, result.timed_out, result.output), (-9, True, "started\n"))
        self.assertLess(result.seconds, 3)

    def test_an_interrupted_runner_kills_the_group_and_reaps_the_child(self):
        driver = self.tmp / "driver.py"
        driver.write_text(INTERRUPTED, encoding="utf-8")
        ready = self.tmp / "ready"
        runner = subprocess.Popen(
            [sys.executable, str(driver), str(TOOLS), *self.spawner, str(ready)],
            cwd=str(self.tmp),
            stdout=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )
        self.addCleanup(runner.stdout.close)
        self.addCleanup(runner.kill)
        deadline = time.monotonic() + 10
        while not ready.exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        self.assertTrue(ready.exists(), "the simulator never started")
        launched = time.monotonic()
        os.killpg(runner.pid, signal.SIGINT)
        output, _ = runner.communicate(timeout=10)
        self.assertEqual((runner.returncode, output), (0, "interrupted\nreaped\n"))
        self.let_the_child_write(launched)
        self.assertFalse(self.marker.exists())

    def test_termination_during_launch_reaps_the_new_child(self):
        driver = self.tmp / "cancel-launch.py"
        driver.write_text(CANCEL_DURING_LAUNCH, encoding="utf-8")
        for thread in ("main", "worker"):
            with self.subTest(thread=thread):
                result = subprocess.run(
                    [sys.executable, str(driver), str(TOOLS), thread,
                     *self.python("import time; time.sleep(2)")],
                    cwd=self.tmp, capture_output=True, text=True, timeout=10, check=False,
                )
                self.assertEqual(result.returncode, -signal.SIGTERM, result.stderr)
                with self.assertRaises(ProcessLookupError):
                    os.kill(int(result.stdout), 0)

    def test_a_command_that_cannot_start_raises_the_error_of_popen(self):
        with self.assertRaises(FileNotFoundError):
            self.process.run([str(self.tmp / "nowhere" / "sim")], self.tmp, TIMEOUT)


class RunnersTest(ProcessCase):
    def test_conformance_run_phase_ends_a_timed_out_simulator_with_its_child(self):
        launched = time.monotonic()
        phase = load_conformance().run_phase(self.spawner, self.tmp, TIMEOUT)
        self.let_the_child_write(launched)
        self.assertEqual(
            (phase["timed_out"], phase["returncode"], phase["output"]), (True, -9, "started\n")
        )
        self.assertGreaterEqual(phase["seconds"], TIMEOUT)
        self.assertFalse(self.marker.exists())

    @unittest.skipIf(sys.version_info < (3, 11), NEEDS_TOMLLIB)
    def test_corpus_timed_run_ends_a_timed_out_simulator_with_its_child(self):
        launched = time.monotonic()
        seconds, code, output = load_corpus().timed_run(self.spawner, self.tmp, self.env, TIMEOUT)
        self.let_the_child_write(launched)
        self.assertEqual((code, output), (None, "started\n"))
        self.assertGreaterEqual(seconds, TIMEOUT)
        self.assertFalse(self.marker.exists())

    @unittest.skipIf(sys.version_info < (3, 11), NEEDS_TOMLLIB)
    def test_both_runners_return_the_status_and_the_output_of_a_process_that_exits(self):
        for code in (0, 3):
            with self.subTest(code=code):
                command = self.python(EXITING, str(code))
                _, status, output = load_corpus().timed_run(command, self.tmp, self.env, TIMEOUT)
                self.assertEqual((status, output), (code, "out\nerr\n"))
                phase = load_conformance().run_phase(command, self.tmp, TIMEOUT)
                self.assertEqual(
                    (phase["returncode"], phase["timed_out"], phase["output"]), (code, False, "out\nerr\n")
                )

    @unittest.skipIf(sys.version_info < (3, 11), NEEDS_TOMLLIB)
    def test_corpus_passes_the_environment_it_was_given_and_keeps_the_seconds_untouched(self):
        corpus = load_corpus()
        stub = self.stub(returncode=-9, timed_out=True, seconds=1.2345678, output="started\n")
        corpus.TIMED_PROCESS = stub
        command = ["sim", "a.v"]
        self.assertEqual(
            corpus.timed_run(command, self.tmp, {"A": "1"}, 5), (1.2345678, None, "started\n")
        )
        self.assertEqual(stub.calls, [((command, self.tmp, 5), {"env": {"A": "1"}})])
        stub.result = stub.result._replace(returncode=0, timed_out=False)
        self.assertEqual(corpus.timed_run(["sim"], self.tmp, {"A": "1"}, 5), (1.2345678, 0, "started\n"))

    def test_conformance_closes_the_stdin_of_the_child_and_reports_the_result_in_its_own_form(self):
        conformance = load_conformance()
        stub = self.stub(returncode=-9, timed_out=True, seconds=1.2345678, output="started\n")
        conformance.TIMED_PROCESS = stub
        command = [self.tmp / "sim", Path("a.v"), "-g2012"]
        self.assertEqual(
            conformance.run_phase(command, self.tmp, 5),
            {
                "command": [str(self.tmp / "sim"), "a.v", "-g2012"],
                "returncode": -9,
                "timed_out": True,
                "seconds": 1.235,
                "output": "started\n",
            },
        )
        self.assertEqual(stub.calls, [((command, self.tmp, 5), {"stdin": subprocess.DEVNULL})])

    @unittest.skipIf(sys.version_info < (3, 11), NEEDS_TOMLLIB)
    def test_corpus_lets_the_error_of_a_command_that_cannot_start_raise(self):
        corpus = load_corpus()
        with self.assertRaises(FileNotFoundError):
            corpus.timed_run([str(self.tmp / "nowhere" / "sim")], self.tmp, self.env, TIMEOUT)

    def test_conformance_maps_a_command_that_cannot_start_to_a_simulator_error(self):
        conformance = load_conformance()
        missing = self.tmp / "nowhere" / "sim"
        with self.assertRaises(conformance.ConformanceError) as raised:
            conformance.run_phase([missing], self.tmp, TIMEOUT)
        self.assertEqual(
            (raised.exception.code, raised.exception.message),
            (conformance.EXIT_SIMULATOR, f"cannot run {missing}: No such file or directory"),
        )


if __name__ == "__main__":
    unittest.main()
