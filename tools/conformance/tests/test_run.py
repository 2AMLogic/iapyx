import json
import os
import signal
import subprocess
import sys
import time
import unittest

from support import (
    CONFORMANCE,
    REVISION,
    STUB_TIMEOUT,
    ConformanceTestCase,
    test_file,
    write_pin,
    write_suite,
)

OK = 0
STRICT = 1
USAGE = 2
SIMULATOR = 5
CHILD_DELAY = 2
MARGIN = 0.3


def sim(name, tags, act, **extra):
    return test_file(
        name, tags, f"//@{act}\nmodule top(); endmodule\n", type="simulation", **extra
    )


FILES = {
    "chapter-5/5.7.1--ok.sv": sim("ok", "5.7.1", "ok"),
    "chapter-5/5.7.1--sorry.sv": sim("sorry", "5.7.1", "sorry"),
    "chapter-5/5.4--parse.sv": test_file(
        "parse", "5.4", "//@ok\nmodule top(); endmodule\n"
    ),
    "chapter-7/7.4--assert.sv": sim("assert", "7.4", "assert-ok"),
    "chapter-7/7.4--assert-bad.sv": sim("assert-bad", "7.4", "assert-bad"),
    "chapter-7/7.4--fatal.sv": sim("fatal", "7.4", "fatal"),
    "chapter-7/7.4--stop.sv": sim("stop", "7.4", "stop"),
    # Names its own limit: runs wait a second for the hang, not STUB_TIMEOUT.
    "chapter-9/9.2--hang.sv": sim("hang", "9.2", "hang", timeout="1"),
    "chapter-9/9.2--crash.sv": sim("crash", "9.2", "crash"),
    "chapter-9/9.2--bad.sv": sim(
        "bad", "9.2", "ok", should_fail_because="illegal construct"
    ),
    "chapter-9/9.2--illegal.sv": sim(
        "illegal", "9.2", "sorry", should_fail_because="illegal construct"
    ),
    "chapter-9/9.2--rt.sv": sim("rt", "9.2", "runtime-sorry"),
    "generic/uvm/uvm_1.sv": sim("uvm", "16.4 uvm", "ok"),
}

# Tests that name their inputs in their metadata, as the tests of FILES do
# not: files, include directories, defines, runner flags and a top module.
INPUTS = {
    "chapter-6/6.20.2--parts.sv": test_file(
        "parts",
        "6.20.2",
        "module chip(); endmodule\n",
        type="elaboration",
        files="chapter-6/6.20.2--parts.sv chapter-6/6.20.2--helper.svh",
        incdirs="chapter-6/include",
        defines="WIDTH=8 DEBUG",
        top_module="chip",
        runner_iverilog_flags="-gstrict-expr-width",
        runner_VERILATOR_flags="-Werror-WIDTH  --assert",
    ),
    "chapter-6/6.20.5--specparam_inv.sv": test_file(
        "specparam_inv",
        "6.20.5",
        type="elaboration",
        should_fail_because="a specparam read in a constant expression",
    ),
    "chapter-6/6.20.6--const.sv": test_file("const", "6.20.6", "/* no module */\n"),
    "chapter-7/7.4--arrays.sv": test_file("arrays", "7.4", type="simulation"),
    "generic/uvm/uvm_1.sv": test_file("uvm-one", "16.4 uvm", type="elaboration"),
}

EXPECTED = {
    "chapter-5/5.7.1--ok.sv": ("pass", "accepted"),
    "chapter-5/5.7.1--sorry.sv": ("unsupported", "unsupported"),
    "chapter-7/7.4--assert.sv": ("pass", "accepted"),
    "chapter-7/7.4--assert-bad.sv": ("fail", "asserted-false"),
    "chapter-7/7.4--fatal.sv": ("fail", "rejected"),
    "chapter-7/7.4--stop.sv": ("fail", "stopped"),
    "chapter-9/9.2--hang.sv": ("timeout", "timeout"),
    "chapter-9/9.2--crash.sv": ("fail", "crashed"),
    "chapter-9/9.2--bad.sv": ("fail", "accepted"),
    "chapter-9/9.2--illegal.sv": ("pass", "unsupported"),
    "chapter-9/9.2--rt.sv": ("unsupported", "unsupported"),
}

BUILD_TEMPLATE = "{iverilog} -g2012 -o {{work}}/top.vvp -I{{include}} -D{{defines}} {{tool_flags}} {{sources}}"
RUN_TEMPLATE = "{vvp} {{work}}/top.vvp"


class SuiteTestCase(ConformanceTestCase):
    def setUp(self):
        super().setUp()
        self.archive = self.archive(FILES)
        write_pin(self.pin, self.archive)
        self.results = self.tmp / "results.json"

    def by_path(self, doc):
        return {t["path"]: t for t in doc["tests"]}


class RunTest(SuiteTestCase):
    def test_runs_every_selected_test_and_records_its_outcome(self):
        doc = self.outcomes("--simulator", "iverilog")
        self.assertEqual(
            {
                path: (t["outcome"], t["observed"])
                for path, t in self.by_path(doc).items()
            },
            EXPECTED,
        )
        self.assertEqual(
            doc["outcomes"], {"pass": 3, "fail": 5, "unsupported": 2, "timeout": 1}
        )
        self.assertEqual(doc["observed"]["rejected"], 1)
        self.assertEqual(
            doc["counts"],
            {
                "tests": 13,
                "selected": 11,
                "excluded": {"type": 1, "library": 1, "filter": 0},
            },
        )

    def test_the_results_record_the_suite_the_simulator_and_the_command(self):
        doc = self.outcomes("--simulator", "iverilog")
        self.assertEqual(doc["format"], 1)
        self.assertEqual(doc["kind"], "iapyx-conformance-results")
        self.assertEqual(
            doc["suite"],
            {
                "name": "sv-tests",
                "revision": REVISION,
                "sha256": self.archive["sha256"],
                "licence": "ISC",
            },
        )
        self.assertEqual(doc["simulator"]["name"], "iverilog")
        self.assertEqual(
            doc["simulator"]["version"], "Icarus Verilog version 99.0 (stable) (fake)"
        )
        self.assertEqual(doc["command"][:2], ["tools/conformance/conformance", "run"])
        self.assertEqual(
            doc["selection"],
            {
                "types": ["simulation"],
                "tags": [],
                "chapters": [],
                "match": None,
                "shard": None,
            },
        )
        self.assertEqual(doc["options"]["timeout"], STUB_TIMEOUT)
        self.assertEqual(doc["options"]["jobs"], 2)
        self.assertRegex(doc["date"], r"^\d{4}-\d{2}-\d{2}$")
        self.assertIn("platform", doc["host"])

    def test_each_test_keeps_the_evidence_behind_its_outcome(self):
        tests = self.by_path(self.outcomes("--simulator", "iverilog"))
        sorry = tests["chapter-5/5.7.1--sorry.sv"]
        self.assertEqual((sorry["phase"], sorry["returncode"]), ("build", 1))
        self.assertIn("sorry: fake construct not supported.", sorry["build"]["log"])
        self.assertEqual(sorry["run"], None)
        self.assertEqual(sorry["expected"], "pass")
        self.assertEqual(sorry["clause"], "5.7.1")
        bad = tests["chapter-9/9.2--bad.sv"]
        self.assertEqual(
            (bad["expected"], bad["should_fail_because"]), ("fail", "illegal construct")
        )
        assert_bad = tests["chapter-7/7.4--assert-bad.sv"]
        self.assertEqual(assert_bad["asserts"], 1)
        self.assertEqual(assert_bad["failures"], [":assert: (1 == 2)"])
        rt = tests["chapter-9/9.2--rt.sv"]
        self.assertEqual(
            (rt["phase"], rt["returncode"], rt["observed"]), ("run", 1, "unsupported")
        )
        self.assertIn("sorry: not supported at run time", rt["run"]["log"])
        crash = tests["chapter-9/9.2--crash.sv"]
        self.assertEqual(
            (crash["phase"], crash["returncode"], crash["run"]), ("build", -11, None)
        )
        hang = tests["chapter-9/9.2--hang.sv"]
        self.assertEqual(hang["phase"], "run")

    def test_results_are_grouped_by_chapter_and_by_clause(self):
        doc = self.outcomes("--simulator", "iverilog")
        self.assertEqual(
            [
                (
                    c["chapter"],
                    c["tests"],
                    c["pass"],
                    c["fail"],
                    c["unsupported"],
                    c["timeout"],
                )
                for c in doc["chapters"]
            ],
            [(5, 2, 1, 0, 1, 0), (7, 4, 1, 3, 0, 0), (9, 5, 1, 2, 1, 1)],
        )
        self.assertEqual(doc["chapters"][0]["title"], "Lexical conventions")
        clauses = [(c["clause"], c["tests"], c["pass"]) for c in doc["clauses"]]
        self.assertEqual(clauses, [("5.7.1", 2, 1), ("7.4", 4, 1), ("9.2", 5, 1)])
        self.assertEqual(doc["clauses"][0]["title"], "Integer literal constants")

    def test_the_table_goes_to_stdout_and_progress_to_stderr(self):
        self.assertEqual(self.conformance("fetch").returncode, OK)
        result = self.conformance(
            "run",
            "--simulator",
            "iverilog",
            "--timeout",
            STUB_TIMEOUT,
            "--build-timeout",
            STUB_TIMEOUT,
            "--out",
            self.results,
        )
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertIn(
            "| Chapter | Title | Tests | Pass | Fail | Unsupported | Timeout | Pass rate |",
            result.stdout,
        )
        self.assertIn(
            "| 5 | Lexical conventions | 2 | 1 | 0 | 1 | 0 | 50.0% |", result.stdout
        )
        self.assertIn("| 9 | Processes | 5 | 1 | 2 | 1 | 1 | 20.0% |", result.stdout)
        self.assertIn("| All | | 11 | 3 | 5 | 2 | 1 | 27.3% |", result.stdout)
        self.assertEqual(result.stderr.count("\n"), 12)
        self.assertIn(
            "selected 11 of 13 tests; 1 need a library the suite tree lacks (uvm)\n",
            result.stderr,
        )
        self.assertIn("[11/11] unsupported chapter-9/9.2--rt.sv", result.stderr)

    def test_strict_exits_one_when_a_selected_test_did_not_pass(self):
        result = self.conformance("run", "--simulator", "iverilog", "--strict")
        self.assertEqual(result.returncode, STRICT, result.stderr)
        result = self.conformance(
            "run", "--simulator", "iverilog", "--match", "^ok$", "--strict"
        )
        self.assertEqual(result.returncode, OK, result.stderr)

    def test_the_summary_file_is_the_results_without_the_evidence(self):
        summary = self.tmp / "summary.json"
        self.assertEqual(
            self.conformance(
                "run",
                "--simulator",
                "iverilog",
                "--timeout",
                STUB_TIMEOUT,
                "--build-timeout",
                STUB_TIMEOUT,
                "--out",
                self.results,
                "--summary",
                summary,
            ).returncode,
            OK,
        )
        doc = json.loads(summary.read_text(encoding="utf-8"))
        self.assertEqual(doc["kind"], "iapyx-conformance-summary")
        self.assertEqual(
            sorted(doc["tests"][0]),
            [
                "chapter",
                "clause",
                "expected",
                "name",
                "observed",
                "outcome",
                "path",
                "should_fail_because",
                "tags",
                "type",
            ],
        )
        for key in ("host", "elapsed_s"):
            self.assertNotIn(key, doc)
        self.assertTrue(summary.read_text(encoding="utf-8").endswith("}\n"))

    def test_the_work_directory_is_removed_unless_kept(self):
        work = self.tmp / "work"
        self.conformance(
            "run",
            "--simulator",
            "iverilog",
            "--match",
            "^ok$",
            "--out",
            self.results,
            "--work",
            work,
        )
        self.assertEqual(sorted(p.name for p in work.iterdir()), [])
        self.conformance(
            "run",
            "--simulator",
            "iverilog",
            "--match",
            "^ok$",
            "--out",
            self.results,
            "--work",
            work,
            "--keep",
        )
        self.assertEqual([p.name for p in work.iterdir()], ["chapter-5"])

    def test_jobs_run_tests_in_parallel_and_results_stay_in_path_order(self):
        doc = self.outcomes("--simulator", "iverilog", "--jobs", "4")
        self.assertEqual([t["path"] for t in doc["tests"]], sorted(EXPECTED))
        self.assertEqual(doc["options"]["jobs"], 4)

    def test_shards_tags_chapters_and_patterns_narrow_what_runs(self):
        first = self.outcomes("--simulator", "iverilog", "--shard", "1/2")
        second = self.outcomes("--simulator", "iverilog", "--shard", "2/2")
        self.assertEqual([t["path"] for t in first["tests"]], sorted(EXPECTED)[0::2])
        self.assertEqual([t["path"] for t in second["tests"]], sorted(EXPECTED)[1::2])
        self.assertEqual(first["selection"]["shard"], [1, 2])
        doc = self.outcomes(
            "--simulator", "iverilog", "--chapter", "7", "--match", "assert"
        )
        self.assertEqual(
            [t["path"] for t in doc["tests"]],
            ["chapter-7/7.4--assert-bad.sv", "chapter-7/7.4--assert.sv"],
        )
        self.assertEqual(
            doc["counts"],
            {
                "tests": 13,
                "selected": 2,
                "excluded": {"type": 1, "library": 1, "filter": 9},
            },
        )
        doc = self.outcomes("--simulator", "iverilog", "--type", "all", "--tag", "5.4")
        self.assertEqual([t["path"] for t in doc["tests"]], ["chapter-5/5.4--parse.sv"])
        self.assertEqual(
            doc["selection"],
            {
                "types": "all",
                "tags": ["5.4"],
                "chapters": [],
                "match": None,
                "shard": None,
            },
        )

    def test_an_extra_unsupported_pattern_is_applied_to_failing_phases(self):
        doc = self.outcomes("--simulator", "iverilog", "--unsupported-regex", r"bad source")
        sorry = self.by_path(doc)["chapter-5/5.7.1--sorry.sv"]
        self.assertEqual(sorry["outcome"], "unsupported")
        self.assertIn(r"bad source", doc["options"]["unsupported"])

    def test_a_named_exit_status_marks_a_failing_step_unsupported(self):
        """`//@fatal` exits 1 while simulating and prints nothing a pattern
        matches."""
        path = "chapter-7/7.4--fatal.sv"
        doc = self.outcomes("--simulator", "iverilog", "--unsupported-exit", "1")
        fatal = self.by_path(doc)[path]
        self.assertEqual(
            (fatal["outcome"], fatal["observed"], fatal["phase"], fatal["returncode"]),
            ("unsupported", "unsupported", "run", 1),
        )
        self.assertEqual(doc["options"]["unsupported_exit"], 1)
        self.assertEqual(
            {
                test["path"]: (test["outcome"], test["observed"])
                for test in doc["tests"]
                if test["path"] != path
            },
            {key: value for key, value in EXPECTED.items() if key != path},
        )

    def test_another_exit_status_than_the_named_one_is_still_a_rejection(self):
        doc = self.outcomes("--simulator", "iverilog", "--unsupported-exit", "3")
        fatal = self.by_path(doc)["chapter-7/7.4--fatal.sv"]
        self.assertEqual((fatal["outcome"], fatal["observed"]), ("fail", "rejected"))
        self.assertEqual(doc["options"]["unsupported_exit"], 3)

    def test_no_exit_status_is_named_unless_the_option_is_given(self):
        doc = self.outcomes("--simulator", "iverilog")
        self.assertIsNone(doc["options"]["unsupported_exit"])

    def test_an_exit_status_that_no_failing_step_can_have_is_a_usage_error(self):
        for status in ("0", "-1", "256", "three"):
            with self.subTest(status=status):
                result = self.conformance(
                    "run", "--simulator", "iverilog", "--unsupported-exit", status
                )
                self.assertEqual(result.returncode, USAGE, result.stderr)
                self.assertIn("--unsupported-exit", result.stderr)
                self.assertEqual(self.calls(), [])

    def test_build_timeout_ends_a_build_that_hangs(self):
        suite = write_suite(
            self.tmp / "suite",
            {"chapter-9/9.2--hang-build.sv": sim("hang-build", "9.2", "hang-build")},
        )
        doc = self.outcomes(
            "--simulator", "iverilog", "--suite", suite, "--build-timeout", "1"
        )
        (hang,) = doc["tests"]
        self.assertEqual(hang["path"], "chapter-9/9.2--hang-build.sv")
        self.assertEqual(
            (hang["outcome"], hang["observed"], hang["phase"]),
            ("timeout", "timeout", "build"),
        )
        self.assertTrue(hang["build"]["timed_out"])
        self.assertLess(hang["build"]["seconds"], 4)
        self.assertIsNone(hang["run"])
        self.assertEqual(doc["options"]["build_timeout"], 1)

    def test_a_simulator_that_leaves_a_child_behind_takes_it_down_at_the_timeout(self):
        """`//@spawn`: while simulating, the simulator starts a child that
        writes $FAKE_MARKER two seconds in, then hangs past its limit."""
        suite = write_suite(
            self.tmp / "suite",
            {"chapter-9/9.2--spawn.sv": sim("spawn", "9.2", "spawn", timeout="1")},
        )
        marker = self.tmp / "late"
        launched = time.monotonic()
        doc = self.outcomes("--simulator", "iverilog", "--suite", suite, FAKE_MARKER=str(marker))
        time.sleep(max(0, launched + CHILD_DELAY + MARGIN - time.monotonic()))
        (spawn,) = doc["tests"]
        self.assertEqual(
            (spawn["outcome"], spawn["observed"], spawn["phase"], spawn["returncode"]),
            ("timeout", "timeout", "run", -9),
        )
        self.assertTrue(spawn["run"]["timed_out"])
        self.assertIn("started", spawn["run"]["log"])
        self.assertFalse(marker.exists())

    def test_an_interrupted_run_ends_the_simulator_and_removes_its_default_scratch(self):
        """SIGINT after the simulator is ready: the runner unwinds, so the
        compiled output in the default scratch directory goes with it, the
        simulator's child never writes its marker, and the status is SIGINT's."""
        suite = write_suite(
            self.tmp / "suite",
            {"chapter-9/9.2--spawn.sv": sim("spawn", "9.2", "spawn")},
        )
        scratch_root = self.tmp / "scratch-root"
        scratch_root.mkdir()
        marker = self.tmp / "late"
        runner = subprocess.Popen(
            [
                sys.executable, str(CONFORMANCE), "run", "--simulator", "iverilog",
                "--suite", str(suite), "--jobs", "1", "--timeout", "60",
                "--out", str(self.tmp / "results.json"),
            ],
            env=self.environment(FAKE_MARKER=str(marker), TMPDIR=str(scratch_root)),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )
        self.addCleanup(runner.kill)
        deadline = time.monotonic() + 10
        # "started" is printed once the simulator is running; the compiled
        # output already sits in the scratch directory by then.
        while time.monotonic() < deadline and not list(scratch_root.glob("iapyx-conformance-*/**/top.vvp")):
            time.sleep(0.02)
        self.assertTrue(list(scratch_root.glob("iapyx-conformance-*/**/top.vvp")), "the build never finished")
        time.sleep(0.3)  # let the simulator start its child
        launched = time.monotonic()
        os.killpg(runner.pid, signal.SIGINT)
        runner.communicate(timeout=15)
        self.assertEqual(runner.returncode, -signal.SIGINT)
        self.assertEqual(list(scratch_root.iterdir()), [])
        time.sleep(max(0, launched + CHILD_DELAY + MARGIN - time.monotonic()))
        self.assertFalse(marker.exists())

    def test_a_missing_library_is_reported_not_run(self):
        result = self.conformance("run", "--simulator", "iverilog", "--match", "uvm")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertIn(
            "selected 0 of 13 tests; 1 need a library the suite tree lacks (uvm)",
            result.stderr,
        )

    def test_a_simulator_that_cannot_run_stops_before_any_test_runs(self):
        missing = self.tmp / "nowhere" / "iverilog"
        result = self.conformance(
            "run", "--simulator", "iverilog", IAPYX_CONFORMANCE_IVERILOG=str(missing)
        )
        self.assertEqual(result.returncode, SIMULATOR)
        self.assertIn(f"cannot run {missing}", result.stderr)
        self.assertEqual(self.calls(), [])
        result = self.conformance(
            "run", "--build", "/nonexistent/sim {sources}", "--run", "{work}/a.out"
        )
        self.assertEqual(result.returncode, SIMULATOR)
        self.assertIn("cannot run /nonexistent/sim", result.stderr)

    def test_an_unknown_simulator_or_bad_selection_is_a_usage_error(self):
        result = self.conformance("run", "--simulator", "gtkwave")
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("unknown simulator 'gtkwave'", result.stderr)
        result = self.conformance("run")
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("--simulator", result.stderr)
        result = self.conformance("run", "--build", "{file} {tests}", "--run", "x")
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("unknown placeholder", result.stderr)


class TemplateTest(SuiteTestCase):
    def templates(self):
        build = BUILD_TEMPLATE.format(iverilog=self.bin / "iverilog")
        run = RUN_TEMPLATE.format(vvp=self.bin / "vvp")
        return ("--build", build, "--run", run), build, run

    def test_templates_expand_to_the_test_itself(self):
        templates, build, run = self.templates()
        doc = self.outcomes(*templates, "--work", self.tmp / "work")
        tests = self.by_path(doc)
        ok = tests["chapter-5/5.7.1--ok.sv"]
        work = f"{self.tmp}/work/chapter-5/5.7.1--ok"
        tests_dir = f"{self.home}/sv-tests-{REVISION}/tests/chapter-5"
        self.assertEqual(
            ok["build"]["command"],
            [
                str(self.bin / "iverilog"),
                "-g2012",
                "-o",
                f"{work}/top.vvp",
                f"-I{tests_dir}",
                f"{tests_dir}/5.7.1--ok.sv",
            ],
        )
        self.assertEqual(
            ok["run"]["command"], [str(self.bin / "vvp"), f"{work}/top.vvp"]
        )
        self.assertEqual(doc["simulator"]["name"], "command")
        self.assertIsNone(doc["simulator"]["version"])
        self.assertEqual(
            (doc["simulator"]["build"], doc["simulator"]["run"]), (build, run)
        )
        self.assertEqual(
            {p: (t["outcome"], t["observed"]) for p, t in tests.items()}, EXPECTED
        )

    def test_defines_tool_flags_and_the_top_come_from_the_metadata(self):
        templates = self.templates()[0]
        write_suite(
            self.tmp / "suite",
            {
                "chapter-5/5.4--flags.sv": sim(
                    "flags",
                    "5.4",
                    "ok",
                    defines="W=8 DEBUG",
                    runner_command_flags="-Wall --fast",
                )
            },
        )
        doc = self.outcomes(
            *templates, "--suite", self.tmp / "suite", "--work", self.tmp / "work"
        )
        build = doc["tests"][0]["build"]["command"]
        self.assertEqual(
            build[:5],
            [
                str(self.bin / "iverilog"),
                "-g2012",
                "-o",
                f"{self.tmp}/work/chapter-5/5.4--flags/top.vvp",
                f"-I{self.tmp}/suite/tests/chapter-5",
            ],
        )
        self.assertEqual(build[5:9], ["-DW=8", "-DDEBUG", "-Wall", "--fast"])
        self.assertEqual(
            build[-1], str(self.tmp / "suite" / "tests" / "chapter-5" / "5.4--flags.sv")
        )

    def test_timeout_limits_the_run_phase_of_a_test_that_names_none(self):
        # No build step, so only the run phase can hit the limit; the fake
        # vvp hangs for a minute, so the limit, not the stub, ends the phase.
        suite = write_suite(
            self.tmp / "suite",
            {"chapter-9/9.2--hang.sv": sim("hang", "9.2", "hang")},
        )
        doc = self.outcomes(
            "--run", f"{self.bin}/vvp {{sources}}", "--suite", suite, "--timeout", "1"
        )
        (hang,) = doc["tests"]
        self.assertEqual(hang["path"], "chapter-9/9.2--hang.sv")
        self.assertEqual((hang["outcome"], hang["observed"]), ("timeout", "timeout"))
        self.assertTrue(hang["run"]["timed_out"])
        self.assertLess(hang["run"]["seconds"], 4)
        self.assertEqual(doc["options"]["timeout"], 1)

    def test_a_run_template_alone_is_a_single_step_simulator(self):
        doc = self.outcomes("--run", f"{self.bin}/vvp {{sources}}")
        tests = self.by_path(doc)
        self.assertEqual(tests["chapter-5/5.7.1--ok.sv"]["build"], None)
        self.assertEqual(
            tests["chapter-5/5.7.1--ok.sv"]["run"]["command"][:1],
            [str(self.bin / "vvp")],
        )
        self.assertEqual(
            (
                tests["chapter-7/7.4--fatal.sv"]["outcome"],
                tests["chapter-7/7.4--fatal.sv"]["phase"],
            ),
            ("fail", "run"),
        )
        self.assertEqual(
            (
                tests["chapter-9/9.2--rt.sv"]["outcome"],
                tests["chapter-9/9.2--rt.sv"]["phase"],
            ),
            ("unsupported", "run"),
        )
        self.assertEqual(tests["chapter-5/5.7.1--sorry.sv"]["outcome"], "pass")

    def test_a_relative_executable_resolves_from_where_the_runner_was_started(self):
        relative = os.path.relpath(self.bin / "iverilog")
        runtime = os.path.relpath(self.bin / "vvp")
        doc = self.outcomes(
            "--build",
            BUILD_TEMPLATE.format(iverilog=relative),
            "--run",
            RUN_TEMPLATE.format(vvp=runtime),
            "--match",
            "^ok$",
        )
        ok = self.by_path(doc)["chapter-5/5.7.1--ok.sv"]
        self.assertEqual(
            (ok["outcome"], ok["build"]["command"][0], ok["run"]["command"][0]),
            ("pass", str(self.bin / "iverilog"), str(self.bin / "vvp")),
        )

    def test_a_version_command_is_recorded_for_a_template_simulator(self):
        doc = self.outcomes(
            *self.templates()[0],
            "--version-command",
            f"{self.bin}/iverilog -V",
            "--match",
            "^ok$",
        )
        self.assertEqual(
            doc["simulator"]["version"], "Icarus Verilog version 99.0 (stable) (fake)"
        )

    def test_a_suite_directory_replaces_the_pinned_fetch(self):
        suite = write_suite(
            self.tmp / "suite",
            {"chapter-5/5.7.1--ok.sv": FILES["chapter-5/5.7.1--ok.sv"]},
        )
        doc = self.outcomes("--simulator", "iverilog", "--suite", suite)
        self.assertEqual(doc["suite"], {"name": "sv-tests", "directory": str(suite)})
        self.assertFalse(self.home.exists())
        result = self.conformance("run", "--simulator", "iverilog", "--suite", self.tmp)
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("has no tests/ directory", result.stderr)


class PresetTest(SuiteTestCase):
    def test_icarus_is_built_once_and_run_once_per_test(self):
        self.outcomes(
            "--simulator", "iverilog", "--match", "^ok$", "--work", self.tmp / "work"
        )
        tests_dir = f"{self.home}/sv-tests-{REVISION}/tests/chapter-5"
        work = f"{self.tmp}/work/chapter-5/5.7.1--ok"
        self.assertEqual(
            self.calls(),
            [
                "iverilog -V",
                f"iverilog -g2012 -o {work}/top.vvp -I{tests_dir} {tests_dir}/5.7.1--ok.sv",
                f"vvp {work}/top.vvp",
            ],
        )

    def test_icarus_passes_defines_and_the_runner_flags_of_the_test(self):
        suite = write_suite(
            self.tmp / "suite",
            {
                "chapter-5/5.4--flags.sv": sim(
                    "flags",
                    "5.4",
                    "ok",
                    defines="DEBUG",
                    runner_iverilog_flags="-gstrict-expr-width",
                )
            },
        )
        self.outcomes(
            "--simulator", "iverilog", "--suite", suite, "--work", self.tmp / "work"
        )
        build = self.calls()[1]
        self.assertIn(
            f"-o {self.tmp}/work/chapter-5/5.4--flags/top.vvp -I{suite}/tests/chapter-5 -DDEBUG -gstrict-expr-width",
            build,
        )
        self.assertTrue(build.endswith("5.4--flags.sv"))

    def test_icarus_load_errors_count_as_unsupported(self):
        suite = write_suite(
            self.tmp / "suite",
            {"chapter-5/5.7.1--load.sv": sim("load", "5.7.1", "load-error")},
        )
        doc = self.outcomes("--simulator", "iverilog", "--suite", suite)
        test = doc["tests"][0]
        self.assertEqual(
            (test["outcome"], test["observed"], test["phase"]),
            ("unsupported", "unsupported", "run"),
        )
        self.assertIn("Program not runnable", test["run"]["log"])

    def test_icarus_records_the_pinned_version_and_its_command_shapes(self):
        doc = self.outcomes(
            "--simulator", "iverilog", "--match", "^ok$", "--work", self.tmp / "work"
        )
        self.assertEqual(
            doc["simulator"]["version"], "Icarus Verilog version 99.0 (stable) (fake)"
        )
        self.assertIn("iverilog -g2012", doc["simulator"]["build"])
        self.assertIn("vvp {work}/top.vvp", doc["simulator"]["run"])

    def test_verilator_builds_a_model_into_the_work_directory_and_runs_it(self):
        suite = write_suite(
            self.tmp / "suite",
            {
                "chapter-5/5.7.1--ok.sv": sim("ok", "5.7.1", "ok"),
                "chapter-5/5.7.1--bad.sv": sim("bad", "5.7.1", "reject"),
            },
        )
        doc = self.outcomes(
            "--simulator",
            "verilator",
            "--suite",
            suite,
            "--build-jobs",
            "3",
            "--jobs",
            "1",
            "--work",
            self.tmp / "work",
        )
        work = f"{self.tmp}/work/chapter-5"
        self.assertEqual(
            self.calls()[:4],
            [
                "verilator --version",
                f"verilator --binary --timing -Wno-fatal -j 3 --Mdir {work}/5.7.1--bad/obj_dir --top-module top -I{suite}/tests/chapter-5 {suite}/tests/chapter-5/5.7.1--bad.sv",
                f"verilator --binary --timing -Wno-fatal -j 3 --Mdir {work}/5.7.1--ok/obj_dir --top-module top -I{suite}/tests/chapter-5 {suite}/tests/chapter-5/5.7.1--ok.sv",
                f"Vtop {suite}/tests/chapter-5/5.7.1--ok.sv",
            ],
        )
        tests = self.by_path(doc)
        self.assertEqual(
            (
                tests["chapter-5/5.7.1--ok.sv"]["outcome"],
                tests["chapter-5/5.7.1--bad.sv"]["outcome"],
            ),
            ("pass", "unsupported"),
        )
        self.assertEqual(
            doc["simulator"]["version"], "Verilator 99.1 2099-01-01 rev vUNKNOWN"
        )
        self.assertEqual(doc["options"]["build_jobs"], 3)

    def test_verilator_names_the_top_from_the_metadata_or_the_first_module(self):
        suite = write_suite(
            self.tmp / "suite",
            {
                "chapter-5/5.7.1--named.sv": sim(
                    "named", "5.7.1", "ok", top_module="first"
                ).replace("module top()", "module first()"),
                "chapter-5/5.7.1--plain.sv": sim("plain", "5.7.1", "ok").replace(
                    "module top()", "module tb()"
                ),
            },
        )
        self.outcomes("--simulator", "verilator", "--suite", suite)
        self.assertEqual(
            sorted(
                c.split(" --top-module ")[1].split(" ")[0] for c in self.calls()[1:3]
            ),
            ["first", "tb"],
        )

    def test_verilator_runs_without_a_top_when_the_test_declares_no_module(self):
        suite = write_suite(
            self.tmp / "suite",
            {
                "chapter-22/22.7--bad.sv": sim(
                    "bad", "22.7", "ok", should_fail_because="illegal"
                ).replace("module top(); endmodule\n", "")
            },
        )
        doc = self.outcomes("--simulator", "verilator", "--suite", suite)
        self.assertNotIn("--top-module", self.calls()[1])
        self.assertEqual(doc["tests"][0]["outcome"], "fail")


class ListAndSummarizeTest(SuiteTestCase):
    def test_list_prints_the_selected_tests(self):
        result = self.conformance("list")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(
            result.lines,
            [
                "chapter-5/5.7.1--ok.sv\t5.7.1\tsimulation\tpass",
                "chapter-5/5.7.1--sorry.sv\t5.7.1\tsimulation\tpass",
                "chapter-7/7.4--assert-bad.sv\t7.4\tsimulation\tpass",
                "chapter-7/7.4--assert.sv\t7.4\tsimulation\tpass",
                "chapter-7/7.4--fatal.sv\t7.4\tsimulation\tpass",
                "chapter-7/7.4--stop.sv\t7.4\tsimulation\tpass",
                "chapter-9/9.2--bad.sv\t9.2\tsimulation\tfail",
                "chapter-9/9.2--crash.sv\t9.2\tsimulation\tpass",
                "chapter-9/9.2--hang.sv\t9.2\tsimulation\tpass",
                "chapter-9/9.2--illegal.sv\t9.2\tsimulation\tfail",
                "chapter-9/9.2--rt.sv\t9.2\tsimulation\tpass",
            ],
        )
        self.assertEqual(
            [len(line.split("\t")) for line in result.lines],
            [4] * len(result.lines),
            "a line of the listing has four columns",
        )
        self.assertEqual(self.calls(), [])

    def inputs_suite(self):
        return write_suite(
            self.tmp / "inputs", INPUTS, third_party=("tests/uvm/src/uvm_pkg.sv",)
        )

    def test_list_json_gives_what_a_run_passes_to_a_simulator(self):
        suite = self.inputs_suite()
        tests = f"{suite}/tests"
        library = f"{suite}/third_party/tests/uvm/src"
        result = self.conformance("list", "--json", "--suite", suite, "--type", "elaboration")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(
            json.loads(result.stdout),
            [
                {
                    "path": "chapter-6/6.20.2--parts.sv",
                    "clause": "6.20.2",
                    "type": ["elaboration"],
                    "expected": "pass",
                    "files": [
                        f"{tests}/chapter-6/6.20.2--parts.sv",
                        f"{tests}/chapter-6/6.20.2--helper.svh",
                    ],
                    "incdirs": [f"{tests}/chapter-6/include"],
                    "defines": ["WIDTH=8", "DEBUG"],
                    "top": "chip",
                    "tool_flags": {
                        "iverilog": ["-gstrict-expr-width"],
                        "verilator": ["-Werror-WIDTH", "--assert"],
                    },
                },
                {
                    "path": "chapter-6/6.20.5--specparam_inv.sv",
                    "clause": "6.20.5",
                    "type": ["elaboration"],
                    "expected": "fail",
                    "files": [f"{tests}/chapter-6/6.20.5--specparam_inv.sv"],
                    "incdirs": [f"{tests}/chapter-6"],
                    "defines": [],
                    "top": "top",
                    "tool_flags": {},
                },
                {
                    "path": "chapter-6/6.20.6--const.sv",
                    "clause": "6.20.6",
                    "type": ["parsing", "elaboration"],
                    "expected": "pass",
                    "files": [f"{tests}/chapter-6/6.20.6--const.sv"],
                    "incdirs": [f"{tests}/chapter-6"],
                    "defines": [],
                    "top": None,
                    "tool_flags": {},
                },
                {
                    "path": "generic/uvm/uvm_1.sv",
                    "clause": "16.4",
                    "type": ["elaboration"],
                    "expected": "pass",
                    "files": [f"{library}/uvm_pkg.sv", f"{tests}/generic/uvm/uvm_1.sv"],
                    "incdirs": [library, f"{tests}/generic/uvm"],
                    "defines": [],
                    "top": "top",
                    "tool_flags": {},
                },
            ],
        )
        listing = self.conformance("list", "--suite", suite, "--type", "elaboration")
        self.assertEqual(
            [test["path"] for test in json.loads(result.stdout)],
            [line.split("\t")[0] for line in listing.lines],
        )
        self.assertEqual(self.calls(), [])

    def test_list_json_is_what_the_presets_pass_the_simulator(self):
        suite = self.inputs_suite()
        selecting = ("--suite", suite, "--type", "elaboration", "--match", "^parts$")
        (record,) = json.loads(self.conformance("list", "--json", *selecting).stdout)
        work = self.tmp / "work" / "chapter-6" / "6.20.2--parts"
        self.outcomes("--simulator", "iverilog", *selecting, "--work", self.tmp / "work")
        build = next(c for c in self.calls() if c.startswith("iverilog -g2012"))
        self.assertEqual(
            build.split(),
            [
                "iverilog",
                "-g2012",
                "-o",
                f"{work}/top.vvp",
                *("-I" + directory for directory in record["incdirs"]),
                *("-D" + define for define in record["defines"]),
                *record["tool_flags"]["iverilog"],
                *record["files"],
            ],
        )
        self.outcomes("--simulator", "verilator", *selecting, "--work", self.tmp / "work")
        build = next(c for c in self.calls() if c.startswith("verilator --binary"))
        self.assertEqual(
            build.split()[build.split().index("--top-module") :],
            [
                "--top-module",
                record["top"],
                *("-I" + directory for directory in record["incdirs"]),
                *("-D" + define for define in record["defines"]),
                *record["tool_flags"]["verilator"],
                *record["files"],
            ],
        )

    def test_summarize_prints_the_table_from_a_results_file(self):
        self.outcomes("--simulator", "iverilog", "--out", self.results)
        result = self.conformance("summarize", self.results)
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertIn("| 9 | Processes | 5 | 1 | 2 | 1 | 1 | 20.0% |", result.stdout)
        self.assertEqual(result.stderr, "")

    def test_summarize_json_is_the_summary_of_that_file(self):
        summary = self.tmp / "summary.json"
        self.outcomes(
            "--simulator", "iverilog", "--out", self.results, "--summary", summary
        )
        result = self.conformance("summarize", self.results, "--json")
        self.assertEqual(result.stdout, summary.read_text(encoding="utf-8"))
        again = self.conformance("summarize", summary)
        self.assertEqual(again.returncode, OK, again.stderr)
        self.assertIn("| All | | 11 | 3 | 5 | 2 | 1 | 27.3% |", again.stdout)

    def test_summarize_refuses_a_file_that_is_not_a_results_file(self):
        self.results.write_text(
            '{"format": 1, "kind": "something else"}\n', encoding="utf-8"
        )
        result = self.conformance("summarize", self.results)
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("not a conformance results file", result.stderr)


if __name__ == "__main__":
    unittest.main()
