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


def kill_group(proc):
    """SIGKILL to the process group `proc` leads, else to `proc` alone."""
    try:
        os.killpg(proc.pid, signal.SIGKILL)
    except (AttributeError, OSError):
        proc.kill()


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
    output is read; a process that moved to a group of its own outlives the
    limit. `env` and `stdin` reach `Popen` as they are: neither named, the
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
        output, _ = proc.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        kill_group(proc)
        output, _ = proc.communicate()
        timed_out = True
    return Result(proc.returncode, timed_out, time.monotonic() - started, output or "")
