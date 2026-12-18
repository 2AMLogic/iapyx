"""A child process with a time limit, for the tools that run a simulator.

tools/conformance/conformance and tools/corpus/corpus, and tools/bench/bench
through the corpus, each run one command at a time and keep how long it took
and what it printed. `run` here does that once: the child starts in a session
and a process group of its own, its output is read until it exits or its time
limit passes, and at the limit the whole group is killed, so a compiler or a
simulator that started other processes ends with them instead of leaving them
the cores of the next test. Each tool reports the `Result` in the form its
own callers keep. Standard library only, Python 3.8 or newer.
"""

import os
import signal
import subprocess
import threading
import time
from collections import namedtuple

Result = namedtuple("Result", "returncode timed_out seconds output")

# How long the output is read after the group is killed. A process that left
# the group (and so the kill) can still hold the pipe open; the runner stops
# waiting for its end and keeps what was read.
DRAIN_SECONDS = 1.0


def kill_group(proc):
    """SIGKILL to the process group `proc` leads, else to `proc` alone."""
    try:
        os.killpg(proc.pid, signal.SIGKILL)
    except (AttributeError, OSError):
        proc.kill()


def drain(proc):
    """What is left of `proc`'s output once its group is killed, in at most
    `DRAIN_SECONDS`; the direct child is reaped either way and the pipe is
    closed, so a process still holding its far end is left behind."""
    try:
        output, _ = proc.communicate(timeout=DRAIN_SECONDS)
    except subprocess.TimeoutExpired as expired:
        output = expired.output or ""
        if isinstance(output, bytes):
            output = output.decode(proc.stdout.encoding, "replace")
            output = output.replace("\r\n", "\n").replace("\r", "\n")
        proc.stdout.close()
        proc.wait()
    return output


def abandon(proc):
    """Kill the group `proc` leads, close its pipe and reap `proc`, for an
    exception on its way out of `run`."""
    kill_group(proc)
    try:
        proc.stdout.close()
        proc.wait(timeout=DRAIN_SECONDS)
    except (OSError, subprocess.TimeoutExpired):
        pass


class _Children:
    """Keep track of simulator groups across the CLI's worker threads.

    The main thread handles termination signals. It waits for any ongoing
    launches to register their children before killing the groups. Launches
    can proceed concurrently during ordinary runs.
    """

    def __init__(self):
        self.changed = threading.Condition()
        self.active = set()
        self.starting = 0
        self.main_starting = False
        self.cancelled = None

    def start(self, command, **kwargs):
        main = threading.current_thread() is threading.main_thread()
        if main:
            self.main_starting = True
        try:
            with self.changed:
                if self.cancelled is not None:
                    raise SystemExit(128 + self.cancelled)
                self.starting += 1
            try:
                proc = subprocess.Popen(command, **kwargs)
                with self.changed:
                    self.active.add(proc)
                return proc
            finally:
                with self.changed:
                    self.starting -= 1
                    self.changed.notify_all()
        finally:
            if main:
                self.main_starting = False
                if self.cancelled is not None:
                    self.terminate()

    def finished(self, proc):
        with self.changed:
            self.active.discard(proc)

    def cancel(self, signum, _frame):
        if self.cancelled is not None:
            return
        self.cancelled = signum
        # A signal during Popen on the main thread cannot wait for that
        # launch here. Defer termination until start() has registered it.
        if not self.main_starting:
            self.terminate()

    def terminate(self):
        with self.changed:
            self.changed.wait_for(lambda: self.starting == 0)
            for proc in self.active:
                kill_group(proc)
            for proc in self.active:
                # The signal might have interrupted Popen.wait() while it
                # held its waitpid lock. Reap directly before exiting;
                # another worker may already have reaped its own child.
                try:
                    os.waitpid(proc.pid, 0)
                except ChildProcessError:
                    pass
        if self.cancelled == signal.SIGINT:
            # Let the caller unwind: its `finally` blocks remove the scratch,
            # staging and extraction directories, and Python's own exit for an
            # uncaught KeyboardInterrupt ends the process with SIGINT's status.
            raise KeyboardInterrupt
        signal.signal(self.cancelled, signal.SIG_DFL)
        os.kill(os.getpid(), self.cancelled)


_children = _Children()


def install_cancellation_handlers():
    """For a CLI's main thread, clean up the detached groups on termination
    and preserve its signal exit status. SIGINT then raises KeyboardInterrupt
    in the main thread so the runner's own cleanup runs; SIGTERM and SIGHUP
    end the process at once. Respect inherited ignored signals
    and leave other application-installed handlers in place.
    """
    for signum in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
        if signal.getsignal(signum) in (signal.SIG_DFL, signal.default_int_handler):
            signal.signal(signum, _children.cancel)


def run(command, cwd, timeout, *, env=None, stdin=None):
    """`command` run in `cwd` under `env`, for at most `timeout` seconds.

    Returns a `Result`. `returncode` is the status the process ended with,
    negative when a signal ended it, as `Popen.returncode` gives it;
    `timed_out` says whether the limit ended it; `seconds` is what the
    monotonic clock counted from before the start until the output was
    collected; and `output` is what the process wrote to stdout and stderr
    together, with the bytes it could not decode replaced.

    The child leads a session and a process group of its own, and the
    processes it starts stay in that group until they start one of their
    own. At the time limit the group is killed and what is left of the
    output is read for at most `DRAIN_SECONDS` more; a process that moved to
    a group of its own outlives the limit, and one that still holds the
    output open then costs the output it writes later, not the wait. An
    exception on its way out of `run`, `KeyboardInterrupt` among them,
    kills the group and reaps the child first. The command-line runners
    install cancellation handlers for SIGTERM, SIGHUP and SIGINT so their
    detached simulator groups also end when the runner is killed.
    `env` and `stdin` reach `Popen` as they are: neither named, the child has
    the runner's. A command that cannot start raises the error `Popen` raises.
    """
    started = time.monotonic()
    proc = _children.start(
        command,
        cwd=str(cwd),
        stdin=stdin,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        errors="replace",
        start_new_session=True,
    )
    timed_out = False
    try:
        try:
            output, _ = proc.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            kill_group(proc)
            timed_out = True
            output = drain(proc)
    except BaseException:
        abandon(proc)
        raise
    finally:
        _children.finished(proc)
    return Result(proc.returncode, timed_out, time.monotonic() - started, output or "")
