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
    kills the group and reaps the child first. `env` and `stdin` reach `Popen` as they are: neither named, the
    child has the runner's. A command that cannot start raises the error
    `Popen` raises.
    """
    started = time.monotonic()
    proc = subprocess.Popen(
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
    return Result(proc.returncode, timed_out, time.monotonic() - started, output or "")
