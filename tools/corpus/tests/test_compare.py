"""`compare` against the fake simulators and a stand-in for result-compare."""

import json
import unittest

from support import CorpusCase, design

FAKE_COMPARE = """#!/bin/sh
echo "$@" > "$FAKE_ARGS"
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
        return self.args.read_text(encoding="utf-8").split()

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
        self.assertEqual(record["verilator"]["status"], "fails")
        self.assertFalse(self.args.exists())

    def test_a_cocotb_design_is_named_and_skipped(self):
        entry = design(testbench="cocotb", test_module="test_module")
        path = self.fetched(entry)
        result = self.compare_designs(path, "--json")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout), {})
        self.assertIn("tiny: not compared, a cocotb bench gives no dump", result.stderr)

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
