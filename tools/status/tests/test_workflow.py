"""Exercise the report withdrawal step with local Git and a contents-only token."""

import os
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path

from support import REPO, script


class WithdrawalTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.tmp = Path(scratch.name)
        self.remote = self.tmp / "origin.git"
        self.repo = self.tmp / "checkout"
        subprocess.run(["git", "init", "--quiet", "--bare", str(self.remote)], check=True)
        subprocess.run(["git", "init", "--quiet", str(self.repo)], check=True)
        self.git(
            "-c", "user.name=Test", "-c", "user.email=test@example.com",
            "-c", "commit.gpgsign=false", "commit", "--quiet", "--allow-empty", "-m", "report",
        )
        self.git("remote", "add", "origin", str(self.remote))
        self.git("push", "origin", "HEAD:refs/heads/status/report")

        # Model a manually opened pull request and the capabilities of the
        # fallback job token: Git authentication and reads work, closing fails.
        self.bin = self.tmp / "bin"
        script(self.bin, "gh", """#!/bin/sh
case "$1 $2" in
    "auth setup-git") exit 0 ;;
    "pr list") echo 42 ;;
    "pr close") echo "Resource not accessible by integration" >&2; exit 1 ;;
    *) exit 9 ;;
esac
""")
        workflow = (REPO / ".github/workflows/status.yml").read_text(encoding="utf-8")
        step = workflow.split("      - name: Withdraw a pending report that main no longer measures\n", 1)[1]
        step = step.split("\n      - name:", 1)[0]
        self.run_script = textwrap.dedent(step.split("        run: |\n", 1)[1])

    def git(self, *args, check=True):
        return subprocess.run(
            ["git", *args], cwd=self.repo, text=True, capture_output=True, check=check,
        )

    def withdraw(self):
        env = dict(
            os.environ,
            PATH=f"{self.bin}{os.pathsep}{os.environ['PATH']}",
            GH_TOKEN="contents-only-token",
            HAS_STATUS_TOKEN="false",
        )
        return subprocess.run(
            ["bash", "-e", "-o", "pipefail", "-c", self.run_script],
            cwd=self.repo, env=env, text=True, capture_output=True,
        )

    def lookup(self):
        return self.git(
            "ls-remote", "--exit-code", "--heads", "origin", "refs/heads/status/report", check=False,
        )

    def test_a_manually_opened_report_is_withdrawn_with_only_contents_permission(self):
        self.assertEqual(self.lookup().returncode, 0)
        result = self.withdraw()
        self.assertEqual(result.returncode, 0, result.stderr)
        # The obsolete PR's head is gone, even though the token cannot close it.
        self.assertEqual(self.lookup().returncode, 2)

    def test_an_absent_report_branch_is_a_successful_no_op(self):
        self.git("push", "origin", "--delete", "status/report")
        self.assertEqual(self.lookup().returncode, 2)
        result = self.withdraw()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_failed_branch_lookup_fails_the_step(self):
        self.git("remote", "set-url", "origin", str(self.tmp / "missing.git"))
        lookup = self.lookup()
        self.assertNotIn(lookup.returncode, (0, 2))
        result = self.withdraw()
        self.assertEqual(result.returncode, lookup.returncode, result.stderr)
        self.assertIn("fatal:", result.stderr)
        self.git("remote", "set-url", "origin", str(self.remote))
        self.assertEqual(self.lookup().returncode, 0)
