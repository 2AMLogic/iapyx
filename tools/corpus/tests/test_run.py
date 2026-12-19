"""`run`, `ci` and `list` against the fake simulators: what completes, what does not."""

import json
import os
import signal
import sys
import time
import unittest

from support import REPO, SCRIPT, TINY, CorpusCase, design, manifest, recorded
from testsupport import assert_cli_cancellation

CHILD_DELAY = 2
MARGIN = 0.3


class Run(CorpusCase):
    def run_fake(self, path, *arguments, env=None, sim_bin=True):
        return self.corpus("run", "--manifest", str(path), *arguments, sim_bin=self.sims if sim_bin else None, env=env)

    def test_a_verilog_design_completes_under_both_references(self):
        path = self.fetched()
        result = self.run_fake(path, "--json", "--repeat", "3")
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        for sim in ("icarus", "verilator"):
            self.assertEqual(report["tiny"][sim]["status"], "completes")
            self.assertEqual(sorted(report["tiny"][sim]["run"]), ["max", "median", "min"])
        self.assertIn("hello from the testbench", (self.home / "build" / "tiny" / "icarus.log").read_text())

    def test_the_verilog_commands_carry_every_manifest_option_in_order(self):
        entry = design(
            paths=["rtl/tiny.v", "tb/tb.v", "inc/defs.vh"],
            defines=["FEATURE"],
            includes=["inc"],
            build_args={"icarus": ["-gno-icarus-misc"], "verilator": ["-Wno-lint"]},
            plusargs=["+seed=7"],
        )
        path = self.fetched(entry, files={**TINY, "inc/defs.vh": "`define FEATURE 1\n"})
        calls = self.recording()
        result = self.run_fake(path, "--json", env={"FAKE_SIM_ARGS": str(calls), "IAPYX_CORPUS_JOBS": "3"})
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)["tiny"]
        self.assertEqual([report[sim]["status"] for sim in ("icarus", "verilator")], ["completes"] * 2)
        source, build = self.design_home(), self.home / "build" / "tiny"
        files = [str(source / "rtl/tiny.v"), str(source / "tb/tb.v")]
        options = ["-DFEATURE", f"-I{source / 'inc'}"]
        self.assertEqual(
            recorded(calls),
            [
                [
                    str(self.sims / "iverilog"),
                    "-g2012",
                    "-o",
                    str(build / "icarus" / "tb.vvp"),
                    "-s",
                    "tb",
                    *options,
                    "-gno-icarus-misc",
                    *files,
                ],
                [str(self.sims / "vvp"), str(build / "icarus" / "tb.vvp"), "+seed=7"],
                [
                    str(self.sims / "verilator"),
                    "--binary",
                    "--timing",
                    "-j",
                    "3",
                    "--Mdir",
                    str(build / "verilator"),
                    "--top-module",
                    "tb",
                    *options,
                    "-Wno-lint",
                    *files,
                ],
                [str(build / "verilator" / "Vtb")],
            ],
        )

    def test_only_one_reference_runs_when_asked(self):
        path = self.fetched()
        result = self.run_fake(path, "--json", "--sim", "verilator")
        self.assertEqual(list(json.loads(result.stdout)["tiny"]), ["verilator"])

    def test_a_stop_does_not_count_as_completion(self):
        path = self.fetched()
        result = self.run_fake(path, "--json", env={"FAKE_STOP": "1"})
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["tiny"]["icarus"]["status"], "fails")

    def test_a_crashing_simulator_does_not_count_as_completion(self):
        path = self.fetched()
        result = self.run_fake(path, "--json", env={"FAKE_EXIT": "3"})
        self.assertEqual(result.returncode, 1)
        record = json.loads(result.stdout)["tiny"]["icarus"]
        self.assertEqual((record["status"], record["reason"]), ("fails", "exit 3"))

    def test_a_build_failure_is_reported(self):
        path = self.fetched()
        result = self.run_fake(path, "--json", env={"FAKE_BUILD_FAIL": "1"})
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["tiny"]["verilator"]["status"], "fails")

    def test_a_hanging_simulator_is_killed_at_the_timeout(self):
        path = self.fetched()
        result = self.run_fake(path, "--json", "--timeout", "2", env={"FAKE_HANG": "1"})
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["tiny"]["icarus"]["reason"], "timed out or crashed")

    def test_a_simulator_that_leaves_a_child_behind_takes_it_down_at_the_timeout(self):
        path = self.fetched()
        marker = self.tmp / "late"
        launched = time.monotonic()
        result = self.run_fake(path, "--json", "--timeout", "1", env={"FAKE_CHILD": str(marker)})
        time.sleep(max(0, launched + CHILD_DELAY + MARGIN - time.monotonic()))
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["tiny"]["icarus"]["reason"], "timed out or crashed")
        self.assertIn("started", (self.home / "build" / "tiny" / "icarus.log").read_text())
        self.assertFalse(marker.exists())

    def test_external_cancellation_takes_down_the_simulator_group(self):
        path = self.fetched()
        environment = {k: v for k, v in os.environ.items() if not k.startswith("IAPYX_CORPUS_")}
        environment.update(IAPYX_CORPUS_HOME=str(self.home), IAPYX_CORPUS_SIM_BIN=str(self.sims))
        for signum in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
            with self.subTest(signal=signum):
                assert_cli_cancellation(
                    self, SCRIPT, ["run", "--manifest", str(path), "--sim", "icarus", "--timeout", "30"],
                    environment, self.sims, signum,
                )

    def test_ci_requires_enough_designs_under_both(self):
        entries = self.fetched_entries(design(), design(name="second"))
        both = manifest(self.tmp / "both.toml", entries)
        result = self.corpus("ci", "--manifest", str(both), sim_bin=self.sims)
        self.assertEqual(result.returncode, 1)
        self.assertIn("asks for 10", result.stderr)
        result = self.corpus("ci", "--manifest", str(both), "--min", "2", sim_bin=self.sims)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_measure_prints_the_whole_report_as_json(self):
        path = self.fetched()
        result = self.corpus("measure", "--manifest", str(path), sim_bin=self.sims)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["tiny"]["icarus"]["status"], "completes")

    def test_sizes_on_an_unfetched_corpus_names_the_missing_files(self):
        path = self.fetched()
        result = self.corpus("sizes", "--manifest", str(path))
        self.assertEqual(result.returncode, 4)
        self.assertIn("tiny: missing", result.stderr)
        self.assertNotIn("Traceback", result.stderr)

    def test_ci_fails_when_a_ci_design_does_not_complete(self):
        path = self.fetched()
        result = self.corpus("ci", "--manifest", str(path), "--min", "1", sim_bin=self.sims, env={"FAKE_STOP": "1"})
        self.assertEqual(result.returncode, 1)

    def test_run_skips_the_designs_ci_leaves_out(self):
        entries = self.fetched_entries(design(), design(name="skipped", ci=False))
        both = manifest(self.tmp / "both.toml", entries)
        result = self.corpus("run", "--manifest", str(both), "--json", "--ci", sim_bin=self.sims)
        self.assertEqual(list(json.loads(result.stdout)), ["tiny"])

    def test_a_vendored_design_runs_from_the_repository(self):
        result = self.corpus("run", "gate-counter", "--json", sim_bin=self.sims)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)["gate-counter"]
        self.assertEqual([report[s]["status"] for s in ("icarus", "verilator")], ["completes", "completes"])

    def test_an_unknown_design_is_a_usage_error(self):
        self.assertEqual(self.corpus("run", "no-such-design").returncode, 2)

    def test_a_cocotb_bench_needs_a_python_with_cocotb(self):
        entry = design(testbench="cocotb", sources=["rtl/tiny.v"], test_module="test_tiny")
        path = self.fetched(entry)
        result = self.run_fake(path, "--python", "/bin/false")
        self.assertEqual(result.returncode, 5)
        self.assertIn("requirements.txt", result.stderr)

    def test_a_cocotb_bench_runs_through_the_runner_without_a_dump(self):
        path = self.fetched_cocotb()
        result = self.run_fake(path, "--json", "--python", sys.executable, env=self.cocotb_env)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)["tiny"]
        self.assertEqual([report[s]["status"] for s in ("icarus", "verilator")], ["completes"] * 2)
        self.assertEqual(report["icarus"]["tests"], 1)
        for sim in ("icarus", "verilator"):
            build = self.home / "build" / "tiny" / sim
            self.assertFalse((build / "dump.vcd").exists(), sim)
            self.assertFalse((build / "iapyx_dump.v").exists(), sim)
            self.assertFalse(json.loads((build / "recipe.json").read_text())["dump"])
            call = json.loads((build / "test-call.json").read_text())
            self.assertEqual((call["waves"], call["suffix"]), (False, None))

    def test_a_relative_python_path_is_resolved_before_the_bench_changes_directory(self):
        path = self.fetched_cocotb()
        relative = os.path.relpath(sys.executable, REPO)
        result = self.run_fake(path, "--json", "--python", relative, env=self.cocotb_env)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["tiny"]["icarus"]["status"], "completes")


class List(CorpusCase):
    def names(self, path, *arguments):
        lines = self.corpus("list", "--manifest", str(path), *arguments).stdout.splitlines()
        return [line.split()[0] for line in lines[1:-1]]

    def test_filters_narrow_the_listing(self):
        cocotb = design(
            name="coco",
            testbench="cocotb",
            test_module="test_tiny",
            sources=["rtl/tiny.v"],
            ci=False,
            verilator={"status": "fails", "reason": "x"},
        )
        gate = design(name="gate", level="gate", cells=2, rtl=["rtl/g.v"], paths=["rtl/g.v"])
        gate["sources"] = ["rtl/g.v"]
        gate.pop("lines")
        path = manifest(self.tmp / "m.toml", [design(), cocotb, gate])
        self.assertEqual(self.names(path), ["tiny", "coco", "gate"])
        self.assertEqual(self.names(path, "--ci"), ["tiny", "gate"])
        self.assertEqual(self.names(path, "--testbench", "cocotb"), ["coco"])
        self.assertEqual(self.names(path, "--level", "gate"), ["gate"])
        self.assertEqual(self.names(path, "--completes"), ["tiny", "gate"])
        listed = json.loads(self.corpus("list", "--manifest", str(path), "--json").stdout)
        self.assertEqual([d["licence"] for d in listed], ["MIT"] * 3)


if __name__ == "__main__":
    unittest.main()
