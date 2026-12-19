"""`compare` against the fake simulators, a stand-in for result-compare and a stand-in for the cocotb runner."""

import json
import sys
import unittest

from support import TINY, CorpusCase, design, recorded

FAKE_COMPARE = """#!/bin/sh
printf '%s\\n' "$@" > "$FAKE_ARGS"
if [ -n "$FAKE_DIFFER" ]; then
    echo '{"equal": false, "divergences": [{"aspect": "waveform", "message": "tb.q at time 5 (1ps): reference 1, actual 0"}], "waveform": {"signals": 3, "time_steps": 4, "first_time_fs": 0, "last_time_fs": 5000, "only_in_reference": [], "only_in_actual": []}, "lines": 1, "finish": ["5 (1ps)", "5ps"], "exit": [0, 0]}'
    exit 1
fi
echo '{"equal": true, "divergences": [], "waveform": {"signals": 3, "time_steps": 4, "first_time_fs": 0, "last_time_fs": 5000, "only_in_reference": [], "only_in_actual": []}, "lines": 1, "finish": ["5 (1ps)", "5ps"], "exit": [0, 0]}'
"""


class Compare(CorpusCase):
    def setUp(self):
        super().setUp()
        self.compare = self.tmp / "result-compare"
        self.compare.write_text(FAKE_COMPARE, encoding="utf-8")
        self.compare.chmod(0o755)
        self.args = self.tmp / "args.txt"
        self.env = {"IAPYX_RESULT_COMPARE": str(self.compare), "FAKE_ARGS": str(self.args)}

    def compare_designs(self, path, *arguments, env=None):
        return self.corpus(
            "compare", "--manifest", str(path), *arguments, env={**self.env, **(env or {})}
        )

    def arguments_seen(self):
        return self.args.read_text(encoding="utf-8").splitlines()

    def test_both_references_run_under_the_dump_wrapper_and_are_compared(self):
        path = self.fetched()
        result = self.compare_designs(path, "--json")
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertTrue(report["tiny"]["equal"])
        self.assertEqual(report["tiny"]["waveform"]["signals"], 3)
        build = self.home / "build" / "tiny" / "compare"
        for sim in ("icarus", "verilator"):
            wrapper = (build / sim / "iapyx_top.v").read_text(encoding="utf-8")
            self.assertIn("module iapyx_top;", wrapper)
            self.assertIn("tb tb_i();", wrapper)
            self.assertIn(f'$dumpfile("{build / sim / "dump.vcd"}");', wrapper)
            self.assertIn("$dumpvars(0, iapyx_top);", wrapper)
            self.assertIn("hello from the testbench", (build / sim / "output.log").read_text())
        seen = self.arguments_seen()
        self.assertEqual(seen[:1], ["--vcd"])
        self.assertEqual(
            seen[1:3],
            [str(build / "icarus" / "dump.vcd"), str(build / "verilator" / "dump.vcd")],
        )
        self.assertIn("--log", seen)
        self.assertEqual(seen[seen.index("--exit") : seen.index("--exit") + 3], ["--exit", "0", "0"])
        self.assertIn("--known-only", seen)
        self.assertNotIn("--intersection", seen)
        self.assertIn("--all", seen)
        self.assertIn("--json", seen)

    def test_the_options_are_passed_through(self):
        path = self.fetched()
        result = self.compare_designs(path, "--json", "--strict", "--intersection")
        self.assertEqual(result.returncode, 0, result.stderr)
        seen = self.arguments_seen()
        self.assertNotIn("--known-only", seen)
        self.assertIn("--intersection", seen)

    def test_both_references_build_the_dump_wrapper_as_the_root_and_run_what_they_built(self):
        entry = design(
            paths=["rtl/tiny.v", "tb/tb.v", "inc/defs.vh"],
            defines=["FEATURE"],
            includes=["inc"],
            build_args={"icarus": ["-gno-icarus-misc"], "verilator": ["-Wno-lint"]},
            plusargs=["+seed=7"],
        )
        path = self.fetched(entry, files={**TINY, "inc/defs.vh": "`define FEATURE 1\n"})
        calls = self.recording()
        result = self.compare_designs(path, "--json", env={"FAKE_SIM_ARGS": str(calls), "IAPYX_CORPUS_JOBS": "3"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(json.loads(result.stdout)["tiny"]["equal"])
        source, build = self.design_home(), self.home / "build" / "tiny" / "compare"
        files = [str(source / "rtl/tiny.v"), str(source / "tb/tb.v")]
        options = ["-DFEATURE", f"-I{source / 'inc'}"]
        self.assertEqual(
            recorded(calls),
            [
                [
                    str(self.sims / "iverilog"),
                    "-g2012",
                    "-o",
                    str(build / "icarus" / "iapyx_top.vvp"),
                    "-s",
                    "iapyx_top",
                    *options,
                    "-gno-icarus-misc",
                    *files,
                    str(build / "icarus" / "iapyx_top.v"),
                ],
                [str(self.sims / "vvp"), str(build / "icarus" / "iapyx_top.vvp")],
                [
                    str(self.sims / "verilator"),
                    "--binary",
                    "--timing",
                    "--trace",
                    "-Wno-fatal",
                    "-j",
                    "3",
                    "--Mdir",
                    str(build / "verilator"),
                    "--top-module",
                    "iapyx_top",
                    *options,
                    "-Wno-lint",
                    *files,
                    str(build / "verilator" / "iapyx_top.v"),
                ],
                [str(build / "verilator" / "Viapyx_top")],
            ],
        )

    def test_a_divergence_exits_one_and_the_report_names_it(self):
        path = self.fetched()
        result = self.compare_designs(path, "--json", env={"FAKE_DIFFER": "1"})
        self.assertEqual(result.returncode, 1)
        self.assertIn("the references differ on a design", result.stderr)
        self.assertIn("tb.q at time 5 (1ps)", result.stderr)
        record = json.loads(result.stdout)["tiny"]
        self.assertFalse(record["equal"])
        self.assertEqual(record["divergences"][0]["aspect"], "waveform")

    def test_a_reference_that_does_not_complete_is_not_compared(self):
        path = self.fetched()
        result = self.compare_designs(path, "--json", env={"FAKE_BUILD_FAIL": "1"})
        self.assertEqual(result.returncode, 1)
        record = json.loads(result.stdout)["tiny"]
        self.assertEqual(record["verilator"], {"status": "fails", "reason": "build exit 1"})
        self.assertFalse(self.args.exists())
        result = self.compare_designs(path, "--json", env={"FAKE_EXIT": "3"})
        self.assertEqual(result.returncode, 1)
        record = json.loads(result.stdout)["tiny"]
        self.assertEqual(record["icarus"], {"status": "fails", "reason": "run exit 3"})
        self.assertFalse(self.args.exists())

    def compare_cocotb(self, path, *arguments, env=None):
        return self.compare_designs(
            path, "--python", sys.executable, *arguments, env={**self.cocotb_env, **(env or {})}
        )

    def call(self, sim, name):
        return json.loads((self.home / "build" / "tiny" / "compare" / sim / name).read_text())

    def test_a_cocotb_bench_is_compared_from_the_dump_each_reference_writes(self):
        path = self.fetched_cocotb()
        result = self.compare_cocotb(path, "--json")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(json.loads(result.stdout)["tiny"]["equal"])
        build = self.home / "build" / "tiny" / "compare"
        for sim in ("icarus", "verilator"):
            self.assertTrue((build / sim / "dump.vcd").is_file(), sim)
            self.assertEqual(
                (build / sim / "output.log").read_text(), "hello from the bench\n"
            )
            recipe = self.call(sim, "recipe.json")
            self.assertTrue(recipe["dump"])
            self.assertEqual(recipe["extra_env"]["COCOTB_RANDOM_SEED"], "0")
            self.assertEqual(recipe["repeat"], 1)
        seen = self.arguments_seen()
        self.assertEqual(
            seen[1:3],
            [str(build / "icarus" / "dump.vcd"), str(build / "verilator" / "dump.vcd")],
        )
        at = seen.index("--log")
        self.assertEqual(
            seen[at + 1 : at + 3],
            [
                str(build / "icarus" / "output.log"),
                str(build / "verilator" / "output.log"),
            ],
        )
        ignores = [seen[i + 1] for i, a in enumerate(seen) if a == "--ignore-line"]
        self.assertEqual(ignores, ["Running on ", "  **"])
        self.assertIn("--known-only", seen)

    def test_icarus_dumps_from_a_dump_root_and_verilator_from_the_waves_option(self):
        path = self.fetched_cocotb()
        self.compare_cocotb(path, "--json")
        build = self.home / "build" / "tiny" / "compare"
        root = (build / "icarus" / "iapyx_dump.v").read_text()
        self.assertIn(f'$dumpfile("{build / "icarus" / "dump.vcd"}");', root)
        self.assertIn("$dumpvars(0, tb);", root)
        self.assertNotIn("timescale", root)
        icarus = self.call("icarus", "build-call.json")
        self.assertEqual(icarus["sources"][-1], str(build / "icarus" / "iapyx_dump.v"))
        self.assertEqual(icarus["build_args"][-2:], ["-s", "iapyx_dump"])
        self.assertFalse(icarus["waves"])
        self.assertFalse(self.call("icarus", "test-call.json")["waves"])
        self.assertEqual(self.call("icarus", "test-call.json")["suffix"], "-vcd")
        verilator = self.call("verilator", "build-call.json")
        self.assertTrue(verilator["waves"])
        self.assertIn("--timing", verilator["build_args"])
        self.assertFalse((build / "verilator" / "iapyx_dump.v").exists())
        self.assertTrue(self.call("verilator", "test-call.json")["waves"])
        self.assertIsNone(self.call("verilator", "test-call.json")["suffix"])

    def test_a_verilog_testbench_logs_are_compared_without_the_cocotb_normalisations(self):
        path = self.fetched()
        result = self.compare_designs(path, "--json")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotIn("--ignore-line", self.arguments_seen())

    def test_a_cocotb_bench_that_does_not_complete_is_not_compared(self):
        path = self.fetched_cocotb()
        result = self.compare_cocotb(path, "--json", env={"FAKE_COCOTB_FAIL": "1"})
        self.assertEqual(result.returncode, 1)
        record = json.loads(result.stdout)["tiny"]
        self.assertEqual(record["icarus"]["status"], "fails")
        self.assertIn("a reference did not complete", result.stderr)
        self.assertFalse(self.args.exists())

    def test_a_compare_command_that_prints_no_report_is_an_environment_error(self):
        path = self.fetched()
        silent = self.tmp / "silent"
        silent.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        silent.chmod(0o755)
        result = self.compare_designs(path, "--json", env={"IAPYX_RESULT_COMPARE": str(silent)})
        self.assertEqual(result.returncode, 5)
        self.assertIn("printed no report", result.stderr)


if __name__ == "__main__":
    unittest.main()
