"""`cocotb_run.py` beside the profiler's `build` and `test`, through the stand-in runner: one build call.

The profiler is meant to profile the bench the corpus runs, so both runner
entry points make the same call of `cocotb_tools.runner.build`, and each
keeps its own rebuild policy and wave setting. The stand-in records the call;
nothing here needs a simulator, and no design is fetched: the stand-in builds
nothing, so the files a recipe names need not exist. Both also read the
totals of a run's `results.xml` through the module the call comes from.
"""

import inspect
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path

from support import (
    PROFILE,
    ROOT_MANIFEST,
    TINY,
    TOOLS,
    CorpusCase,
    cocotb_design,
    fake_cocotb,
    load_module,
    load_profiler,
    load_script,
)

CORPUS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIMS = ("icarus", "verilator")
BUILD_LOG = "build.log"
CALL = "build-call.json"


class BuildCall(CorpusCase):
    def setUp(self):
        super().setUp()
        self.cocotb_env = {"PYTHONPATH": str(fake_cocotb(self.tmp / "fake"))}
        self.env = {**os.environ, **self.cocotb_env}
        self.designs = self.tmp / "designs"
        self.tool = load_script()
        self.profile = load_profiler()
        sys.path.insert(0, str(CORPUS))
        self.addCleanup(sys.path.remove, str(CORPUS))
        import cocotb_run

        self.runner_module = cocotb_run

    def read(self, build, name):
        return json.loads((build / name).read_text(encoding="utf-8"))

    def read_fresh(self, build):
        """The build call the entry point just made: the stand-in must have written it again."""
        return self.read(build, CALL)

    def corpus_build(self, design, sim, build, dump=False):
        """The build call `corpus run` and `compare` make for `design` under `sim`, through `cocotb_run.py`."""
        build.mkdir(parents=True, exist_ok=True)
        (build / CALL).unlink(missing_ok=True)
        result = self.tool.run_cocotb(
            design, self.designs, sim, build, self.env, 2, 10, 1, sys.executable, dump=dump
        )
        self.assertEqual(result["code"], 0, result)
        return self.read_fresh(build)

    def profile_build(self, design, sim, build, waves, sample=None):
        """The build call `cocotb_profile.py build` makes for `design`, or the
        one `test` makes before it writes `sample`, from the recipe its `run` writes."""
        build.mkdir(parents=True, exist_ok=True)
        (build / CALL).unlink(missing_ok=True)
        recipe = build / "profile-recipe.json"
        self.profile.write_json(
            recipe,
            self.profile.recipe(design, self.designs, sim, 2, waves, "clk", self.tmp / "none.so"),
        )
        command = ["build", str(recipe)] if sample is None else ["test", str(recipe), str(sample)]
        done = subprocess.run(
            [sys.executable, str(PROFILE), *command],
            cwd=build, env=self.env, capture_output=True, text=True, check=False,
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        return self.read_fresh(build)

    def test_the_build_call_carries_every_recipe_field(self):
        entry = cocotb_design(
            paths=["rtl/tiny.v", "inc/defs.vh"],
            includes=["inc"],
            defines={"FEATURE": "1"},
            parameters={"WIDTH": 8},
            build_args={"icarus": ["-gno-icarus-misc"], "verilator": ["-Wno-lint"]},
        )
        path = self.fetched(entry, files={**TINY, "inc/defs.vh": "`define FEATURE 1\n"})
        result = self.corpus(
            "run", "--manifest", str(path), "--json", "--python", sys.executable, env=self.cocotb_env
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        source, build = self.design_home(), self.home / "build" / "tiny"
        for sim in SIMS:
            timing = ["--timing"] if sim == "verilator" else []
            with self.subTest(sim=sim):
                self.assertEqual(
                    self.read(build / sim, "build-call.json"),
                    {
                        "sources": [str(source / "rtl/tiny.v")],
                        "includes": [str(source / "inc")],
                        "defines": {"FEATURE": "1"},
                        "parameters": {"WIDTH": 8},
                        "build_args": [*entry["build_args"][sim], *timing],
                        "hdl_toplevel": "tb",
                        "build_dir": str(build / sim),
                        "always": True,
                        "waves": False,
                        "log_file": str(build / sim / BUILD_LOG),
                    },
                )

    def test_both_entry_points_build_every_cocotb_design_of_the_manifest_alike(self):
        manifest = self.tool.load_manifest(ROOT_MANIFEST.read_text(encoding="utf-8"))
        designs = [d for d in manifest["design"] if d["testbench"] == "cocotb"]
        self.assertTrue(designs)
        for design in designs:
            for sim in SIMS:
                with self.subTest(design=design["name"], sim=sim):
                    build = self.tmp / "build" / design["name"] / sim
                    expected = self.corpus_build(design, sim, build)
                    self.assertEqual(self.profile_build(design, sim, build, waves=False), expected)
                    self.assertEqual(
                        (expected["sources"], expected["always"], expected["waves"]),
                        ([str(self.designs / s) for s in design["sources"]], True, False),
                    )

    def test_verilator_traces_for_both_and_only_the_corpus_comparison_gives_icarus_a_dump_root(self):
        entry = cocotb_design()
        for sim in SIMS:
            with self.subTest(sim=sim):
                build = self.tmp / "build" / sim
                plain = self.corpus_build(entry, sim, build)
                traced = self.profile_build(entry, sim, build, waves=True)
                compared = self.corpus_build(entry, sim, build, dump=True)
                self.assertEqual(traced, {**plain, "waves": True})
                if sim == "verilator":
                    self.assertEqual(compared, traced)
                    self.assertFalse((build / "iapyx_dump.v").exists())
                    continue
                root = build / "iapyx_dump.v"
                self.assertEqual(
                    compared,
                    {
                        **plain,
                        "sources": [*plain["sources"], str(root)],
                        "build_args": [*plain["build_args"], "-s", "iapyx_dump"],
                    },
                )
                test = self.read(build, "test-call.json")
                self.assertEqual((test["suffix"], test["waves"]), ("-vcd", False))

    def test_an_explicit_timing_argument_stays_once_in_both(self):
        entry = cocotb_design(build_args={"verilator": ["--timing", "-Wno-fatal"]})
        build = self.tmp / "build"
        for call in (
            self.corpus_build(entry, "verilator", build),
            self.profile_build(entry, "verilator", build, waves=False),
        ):
            self.assertEqual(call["build_args"], ["--timing", "-Wno-fatal"])

    def test_a_sample_reuses_what_the_profiler_built(self):
        entry = cocotb_design()
        for sim in SIMS:
            with self.subTest(sim=sim):
                build = self.tmp / "build" / sim
                built = self.profile_build(entry, sim, build, waves=True)
                sampled = self.profile_build(
                    entry, sim, build, waves=True, sample=build / "sample-0.json"
                )
                self.assertEqual(sampled, {**built, "always": False})
                self.assertEqual(self.read(build, "test-call.json")["waves"], True)

    def test_preparing_the_call_makes_no_build_so_the_corpus_timer_brackets_the_build_alone(self):
        calls = []

        class Runner:
            def build(self, **kwargs):
                calls.append(kwargs)

        build_module = self.runner_module.cocotb_build_module()
        recipe = {
            "sim": "verilator", "sources": ["a.v"], "includes": [], "defines": {},
            "parameters": {}, "build_args": [], "top": "tb",
        }
        recipe["includes"] = [None]
        make = build_module.prepare(Runner(), recipe, self.tmp, always=True, waves=False)
        self.assertEqual(calls, [])
        with self.assertRaises(TypeError):
            make()
        self.assertEqual(calls, [])
        recipe["includes"] = ["inc"]
        make = build_module.prepare(Runner(), recipe, self.tmp, always=True, waves=False)
        make()
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0]["build_args"], ["--timing"])

    def test_a_build_that_fails_is_reported_with_its_log(self):
        result = self.tool.run_cocotb(
            cocotb_design(), self.designs, "icarus", self.tmp / "build",
            {**self.env, "FAKE_COCOTB_BUILD_FAIL": "1"}, 2, 10, 3, sys.executable,
        )
        self.assertEqual(
            (result["code"], result["error"], result["output"]),
            (None, "the build failed", "the compiler refused the design\n"),
        )


class Counts(CorpusCase):
    """`counts` of tools/cocotb_build.py: the totals of a run's results.xml, read
    the same way by the corpus runner and the profiler."""

    BUILD = TOOLS.parent / "cocotb_build.py"
    SUITE = (
        '<testsuite name="tb" tests="4" failures="1" errors="2" skipped="0" time="0.01">'
        '<testcase classname="test_module" name="test_ok" time="0.001"/>'
        '<testcase classname="test_module" name="test_fails" time="0.001"><failure/></testcase>'
        "</testsuite>"
    )
    SUITES = f'<testsuites name="tiny">{SUITE}</testsuites>'
    TOTALS = {"tests": 4, "failures": 1, "errors": 2}

    def setUp(self):
        super().setUp()
        self.counts = load_module("cocotb_build", self.BUILD).counts
        sys.path.insert(0, str(CORPUS))
        self.addCleanup(sys.path.remove, str(CORPUS))
        import cocotb_run

        self.runner = cocotb_run

    def write(self, text, name="results.xml"):
        path = self.tmp / name
        path.write_text(text, encoding="utf-8")
        return path

    def test_a_testsuite_root_gives_its_totals(self):
        self.assertEqual(self.counts(self.write(self.SUITE)), self.TOTALS)

    def test_a_testsuites_root_gives_the_totals_of_its_testsuite(self):
        self.assertEqual(self.counts(self.write(self.SUITES)), self.TOTALS)

    def test_a_missing_or_malformed_file_gives_no_totals(self):
        cases = {
            "missing": self.tmp / "missing.xml",
            "truncated": self.write('<testsuite tests="4" fail', "truncated.xml"),
            "no suite": self.write("<testsuites/>", "no-suite.xml"),
        }
        for case, path in cases.items():
            with self.subTest(case):
                self.assertEqual(self.counts(path), {})

    def test_the_runner_and_the_profiler_read_the_totals_through_the_one_definition(self):
        for tool in (self.runner, load_profiler()):
            with self.subTest(tool.__name__):
                self.assertFalse(hasattr(tool, "counts"))
                build = tool.cocotb_build_module()
                self.assertEqual(Path(inspect.getsourcefile(build.counts)), self.BUILD)


if __name__ == "__main__":
    unittest.main()
