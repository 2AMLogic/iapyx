"""tools/bench/bench against the fake simulators: the spans it reports, the
runs it refuses, the table it validates and the rows it prints."""

import json
import os
import signal
import tomllib
import unittest
from pathlib import Path

from support import (
    ROOT_BENCHMARKS,
    SCRIPT,
    BenchCase,
    design,
    digest_of,
    gate,
    load_script,
    recorded,
)
from testsupport import assert_cli_cancellation


class Spans(BenchCase):
    def test_a_single_run_reports_every_span_the_protocol_names(self):
        path = self.fetched(design())
        result = self.run_bench(path, "rtl-run", "--repeat", "2", "--sim", "icarus")
        self.assertEqual(result.returncode, 0, result.stderr)
        record = json.loads(result.stdout)["runs"]["tiny"]["icarus"]
        self.assertEqual((record["seed"], record["checksum"]), (1, "00000001"))
        self.assertGreater(record["compile"], 0)
        for span in ("startup", "run", "simulate", "end_to_end"):
            self.assertEqual(sorted(record[span]), ["max", "median", "min"], span)
        self.assertAlmostEqual(record["simulate"]["median"], record["run"]["median"] - record["startup"]["median"], places=3)
        self.assertAlmostEqual(record["end_to_end"]["median"], record["compile"] + record["run"]["median"], places=3)

    def test_a_design_without_a_seed_runs_its_corpus_testbench(self):
        path = self.fetched(design(name="plain"))
        self.table.write_text(
            '[[benchmark]]\nname = "rtl-run"\ndescription = "d"\ndesigns = ["plain"]\nsims = ["icarus"]\n',
            encoding="utf-8",
        )
        result = self.run_bench(path, "rtl-run", "--repeat", "1")
        self.assertEqual(result.returncode, 0, result.stderr)
        record = json.loads(result.stdout)["runs"]["plain"]["icarus"]
        self.assertEqual((record["seed"], record["checksum"]), (None, None))

    def test_the_bench_compiles_through_the_corpus_recipe_and_runs_what_it_built(self):
        entry = design(
            name="plain",
            defines=["FEATURE"],
            includes=["inc"],
            build_args={"icarus": ["-gno-icarus-misc"], "verilator": ["-Wno-lint"]},
        )
        path = self.fetched(entry)
        self.table.write_text(
            '[[benchmark]]\nname = "rtl-run"\ndescription = "d"\ndesigns = ["plain"]\nsims = ["icarus", "verilator"]\n',
            encoding="utf-8",
        )
        calls = self.recording()
        result = self.run_bench(
            path, "rtl-run", "--repeat", "1", "--warmup", "0", env={"FAKE_SIM_ARGS": str(calls), "IAPYX_CORPUS_JOBS": "3"}
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        empty, build = self.home / "build" / "empty", self.home / "build" / "plain"
        source = self.home / "designs" / "plain"
        files = [str(source / "rtl/tiny.v"), str(source / "tb/tb.v")]
        options = ["-DFEATURE", f"-I{source / 'inc'}"]
        iverilog, verilator = str(self.sims / "iverilog"), str(self.sims / "verilator")
        self.assertEqual(
            recorded(calls),
            [
                [iverilog, "-g2012", "-o", str(empty / "icarus" / "empty_tb.vvp"), "-s", "empty_tb", str(empty / "empty_tb.v")],
                [str(self.sims / "vvp"), str(empty / "icarus" / "empty_tb.vvp")],
                [iverilog, "-g2012", "-o", str(build / "icarus" / "tb.vvp"), "-s", "tb", *options, "-gno-icarus-misc", *files],
                [str(self.sims / "vvp"), str(build / "icarus" / "tb.vvp")],
                [
                    verilator,
                    "--binary",
                    "--timing",
                    "-j",
                    "3",
                    "--Mdir",
                    str(empty / "verilator"),
                    "--top-module",
                    "empty_tb",
                    str(empty / "empty_tb.v"),
                ],
                [str(empty / "verilator" / "Vempty_tb")],
                [
                    verilator,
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
                [iverilog, "-V"],
                [verilator, "--version"],
            ],
        )

    def test_a_plus_argument_of_the_manifest_never_reaches_the_launch_command(self):
        path = self.fetched(design(name="plain", plusargs=["+seed=7"]))
        self.table.write_text(
            '[[benchmark]]\nname = "rtl-run"\ndescription = "d"\ndesigns = ["plain"]\nsims = ["icarus", "verilator"]\n',
            encoding="utf-8",
        )
        calls = self.recording()
        result = self.run_bench(
            path, "rtl-run", "--repeat", "1", "--warmup", "0", env={"FAKE_SIM_ARGS": str(calls)}
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        empty, plain, vvp = self.home / "build" / "empty", self.home / "build" / "plain", str(self.sims / "vvp")
        self.assertEqual(
            [call for call in recorded(calls) if Path(call[0]).name == "vvp" or Path(call[0]).name.startswith("V")],
            [
                [vvp, str(empty / "icarus" / "empty_tb.vvp")],
                [vvp, str(plain / "icarus" / "tb.vvp")],
                [str(empty / "verilator" / "Vempty_tb")],
                [str(plain / "verilator" / "Vtb")],
            ],
        )

    def test_the_regression_runs_one_process_per_test(self):
        path = self.fetched(design())
        result = self.run_bench(path, "regression", "--tests", "4", "--jobs", "2", "--repeat", "1", "--sim", "icarus")
        self.assertEqual(result.returncode, 0, result.stderr)
        record = json.loads(result.stdout)["runs"]["tiny"]["icarus"]
        self.assertEqual((record["tests"], record["jobs"]), (4, 2))
        self.assertAlmostEqual(record["per_test"]["median"] * 4, record["wall"]["median"], places=2)
        self.assertAlmostEqual(record["end_to_end"]["median"], record["compile"] + record["wall"]["median"], places=3)
        self.assertGreaterEqual(record["serial"]["median"], record["wall"]["median"])
        self.assertEqual(record["checksum"], digest_of(4))

    def test_external_cancellation_stops_all_parallel_simulators(self):
        path = self.fetched(design())
        environment = {
            k: v for k, v in os.environ.items()
            if not k.startswith(("IAPYX_CORPUS_", "IAPYX_BENCH_"))
        }
        environment.update(IAPYX_CORPUS_HOME=str(self.home), IAPYX_CORPUS_SIM_BIN=str(self.sims))
        assert_cli_cancellation(
            self, SCRIPT, [
                "run", "regression", "--manifest", str(path), "--benchmarks", str(self.table),
                "--sim", "icarus", "--tests", "4", "--jobs", "2", "--repeat", "1",
                "--warmup", "0", "--timeout", "30",
            ], environment, self.sims, signal.SIGTERM, seeds=(1, 2),
        )

    def test_the_regression_takes_its_test_count_from_the_benchmark(self):
        path = self.fetched(design())
        result = self.run_bench(path, "regression", "--repeat", "1", "--jobs", "3", "--sim", "icarus")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["runs"]["tiny"]["icarus"]["tests"], 100)

    def test_every_reference_of_the_benchmark_runs_and_the_results_are_compared(self):
        path = self.fetched(design())
        result = self.run_bench(path, "rtl-run", "--repeat", "1")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(sorted(json.loads(result.stdout)["runs"]["tiny"]), ["icarus", "verilator"])

    def test_a_reference_that_disagrees_on_the_results_is_refused(self):
        path = self.fetched(design())
        result = self.run_bench(path, "rtl-run", "--repeat", "1", env={"FAKE_OTHER_CHECKSUM": "1"})
        self.assertEqual(result.returncode, 1)
        self.assertIn("disagrees with icarus", result.stderr)

    def test_a_run_without_the_pass_line_does_not_count(self):
        path = self.fetched(design())
        result = self.run_bench(path, "rtl-run", "--repeat", "1", env={"FAKE_NO_PASS_LINE": "1"})
        self.assertEqual(result.returncode, 1)
        self.assertIn("does not complete", result.stderr)
        self.assertIn("icarus.log", result.stderr)

    def test_a_design_whose_checksum_changes_between_samples_fails_the_run(self):
        path = self.fetched(design())
        drift = str(self.tmp / "drift")
        result = self.run_bench(
            path, "rtl-run", "--repeat", "2", "--warmup", "1", "--sim", "icarus", env={"FAKE_DRIFT_CHECKSUM": drift}
        )
        self.assertEqual(result.returncode, 1)
        self.assertIn("tiny [icarus] changed its checksum", result.stderr)
        self.assertIn("icarus.log", result.stderr)
        self.assertEqual(result.stdout, "")
        stable = self.run_bench(path, "rtl-run", "--repeat", "2", "--sim", "icarus")
        self.assertEqual(stable.returncode, 0, stable.stderr)
        self.assertEqual(json.loads(stable.stdout)["runs"]["tiny"]["icarus"]["checksum"], "00000001")

    def test_a_crashing_simulator_does_not_count(self):
        path = self.fetched(design())
        result = self.run_bench(path, "regression", "--tests", "2", "--jobs", "1", env={"FAKE_EXIT": "3"})
        self.assertEqual(result.returncode, 1)
        self.assertIn("test 1 does not complete", result.stderr)

    def test_a_dropped_sdf_delay_fails_a_gate_level_run(self):
        path = self.fetched(gate())
        result = self.run_bench(path, "gate", "--repeat", "1", env={"FAKE_SDF_ERROR": "1"})
        self.assertEqual(result.returncode, 1)
        self.assertIn("does not complete", result.stderr)
        result = self.run_bench(path, "gate", "--repeat", "1")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIsNone(json.loads(result.stdout)["runs"]["g"]["icarus"]["checksum"])

    def test_a_build_failure_names_the_log(self):
        path = self.fetched(design())
        result = self.run_bench(path, "rtl-run", "--repeat", "1", env={"FAKE_BUILD_FAIL": "1"})
        self.assertEqual(result.returncode, 1)
        self.assertIn("does not compile", result.stderr)
        self.assertIn("icarus.log", result.stderr)

    def test_the_rows_have_every_column_of_the_results_table(self):
        path = self.fetched(design())
        result = self.run_bench(path, "rtl-run", "--repeat", "1", "--md")
        self.assertEqual(result.returncode, 0, result.stderr)
        lines = [line for line in result.stdout.splitlines() if line.startswith("|")]
        header = [cell.strip() for cell in lines[0].strip("|").split("|")]
        self.assertEqual(header, list(load_script().COLUMNS))
        self.assertEqual(len(lines), 2 + 2)
        for line in lines[2:]:
            cells = [cell.strip() for cell in line.strip("|").split("|")]
            self.assertEqual(len(cells), len(header))
            self.assertTrue(all(cells), cells)
            self.assertIn("not yet measured", cells[-2])

    def test_the_conditions_of_the_run_travel_with_the_report(self):
        path = self.fetched(design())
        result = self.run_bench(path, "rtl-run", "--repeat", "1", "--sim", "icarus")
        found = json.loads(result.stdout)["conditions"]
        for field in ("date", "host", "toolchain", "references", "threads", "command", "samples"):
            self.assertTrue(found[field], field)
        self.assertIn("tools/bench/bench run rtl-run", found["command"])
        self.assertIn("iverilog", found["references"]["tiny"]["icarus"])

    def two_designs(self):
        """Two designs of one benchmark whose options differ."""
        first = design(build_args={"icarus": ["-FIRST"], "verilator": ["-Wno-lint"]})
        second = design(name="second", build_args={"icarus": ["-SECOND"], "verilator": ["-Wno-fatal"]})
        self.table.write_text(
            '[[benchmark]]\nname = "rtl-run"\ndescription = "d"\ndesigns = ["tiny", "second"]\n'
            'sims = ["icarus", "verilator"]\n\n'
            '[[benchmark]]\nname = "regression"\ndescription = "d"\ndesigns = ["tiny"]\n'
            'sims = ["icarus", "verilator"]\ntests = 4\n',
            encoding="utf-8",
        )
        return self.fetched(first, second)

    def test_each_design_records_its_own_reference_options(self):
        path = self.two_designs()
        result = self.run_bench(path, "rtl-run", "--repeat", "1")
        self.assertEqual(result.returncode, 0, result.stderr)
        references = json.loads(result.stdout)["conditions"]["references"]
        self.assertIn("-FIRST", references["tiny"]["icarus"])
        self.assertIn("-Wno-lint", references["tiny"]["verilator"])
        self.assertIn("-SECOND", references["second"]["icarus"])
        self.assertIn("-Wno-fatal", references["second"]["verilator"])
        self.assertNotIn("-FIRST", references["second"]["icarus"])
        rows = self.run_bench(path, "rtl-run", "--repeat", "1", "--md").stdout.splitlines()[2:]
        for row in rows:
            name = row.strip("|").split("|")[0].strip()
            mine, other = ("-SECOND", "-FIRST") if name.endswith("second") else ("-FIRST", "-SECOND")
            if "iverilog" in row:
                self.assertIn(mine, row, row)
                self.assertNotIn(other, row, row)

    def test_the_regression_records_the_build_thread_count_it_used(self):
        path = self.two_designs()
        result = self.run_bench(
            path, "regression", "--repeat", "1", "--jobs", "3", env={"IAPYX_CORPUS_JOBS": "2"}
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        found = json.loads(result.stdout)["conditions"]
        self.assertIn("3 processes at a time", found["threads"])
        self.assertIn("built with -j 3", found["threads"])
        self.assertIn("-j 3", found["references"]["tiny"]["verilator"])
        single = json.loads(self.run_bench(path, "rtl-run", "--repeat", "1", env={"IAPYX_CORPUS_JOBS": "2"}).stdout)
        self.assertIn("built with -j 2", single["conditions"]["threads"])
        self.assertIn("-j 2", single["conditions"]["references"]["tiny"]["verilator"])


class Refusals(BenchCase):
    def test_an_unsupported_reference_is_refused_with_its_reason(self):
        path = self.fetched(gate())
        result = self.run_bench(path, "gate", "--sim", "verilator")
        self.assertEqual(result.returncode, 2)
        self.assertIn("has no SDF annotation", result.stderr)

    def test_an_unknown_benchmark_or_a_design_outside_it_is_a_usage_error(self):
        path = self.fetched(design())
        self.assertEqual(self.run_bench(path, "no-such-benchmark").returncode, 2)
        result = self.run_bench(path, "gate", "tiny")
        self.assertEqual(result.returncode, 2)
        self.assertIn("not a design of gate", result.stderr)

    def test_a_regression_design_must_take_a_seed(self):
        path = self.fetched(design(name="plain"))
        self.table.write_text(
            '[[benchmark]]\nname = "regression"\ndescription = "d"\ndesigns = ["plain"]\nsims = ["icarus"]\ntests = 2\n',
            encoding="utf-8",
        )
        result = self.run_bench(path, "regression")
        self.assertEqual(result.returncode, 3)
        self.assertIn("takes no +seed", result.stderr)

    def test_a_benchmark_naming_a_design_outside_the_corpus_is_refused(self):
        path = self.fetched(design())
        self.table.write_text(
            '[[benchmark]]\nname = "b"\ndescription = "d"\ndesigns = ["elsewhere"]\nsims = ["icarus"]\n',
            encoding="utf-8",
        )
        result = self.bench("list", "--manifest", str(path), "--benchmarks", str(self.table))
        self.assertEqual(result.returncode, 3)
        self.assertIn("not in corpus/manifest.toml", result.stderr)

    def test_bad_counts_are_usage_errors(self):
        path = self.fetched(design())
        for flag in ("--repeat", "--jobs", "--tests"):
            with self.subTest(flag=flag):
                result = self.run_bench(path, "regression", flag, "0", "--sim", "icarus")
                self.assertEqual(result.returncode, 2, result.stderr)


class TheTable(unittest.TestCase):
    def setUp(self):
        self.module = load_script()
        self.load = self.module.load_benchmarks

    def entry(self, **overrides):
        entry = {"name": "b", "description": "d", "designs": ["x"], "sims": ["icarus"]}
        entry.update(overrides)
        return entry

    def toml(self, *entries):
        text = ""
        for entry in entries:
            text += "[[benchmark]]\n" + "".join(f"{key} = {json.dumps(value)}\n" for key, value in entry.items())
        return text

    def test_a_well_formed_table_loads(self):
        table = self.load(self.toml(self.entry(), self.entry(name="c", tests=4)), {"x"})
        self.assertEqual([b["name"] for b in table], ["b", "c"])

    def test_every_rule_of_the_table_is_enforced(self):
        bad = [
            self.entry(name="Bad Name"),
            self.entry(description=""),
            self.entry(designs=[]),
            self.entry(designs=["nope"]),
            self.entry(sims=[]),
            self.entry(sims=["modelsim"]),
            self.entry(unsupported={"verilator": ""}),
            self.entry(unsupported={"icarus": "runs anyway"}),
            self.entry(unsupported={"modelsim": "x"}),
            self.entry(tests=0),
            self.entry(tests="100"),
        ]
        for entry in bad:
            with self.subTest(entry=entry):
                with self.assertRaises(self.module.BenchError):
                    self.load(self.toml(entry), {"x"})
        with self.assertRaises(self.module.BenchError):
            self.load(self.toml(self.entry(), self.entry()), {"x"})
        with self.assertRaises(self.module.BenchError):
            self.load("schema = \n", {"x"})

    def test_the_committed_table_names_committed_designs(self):
        corpus = tomllib.loads((ROOT_BENCHMARKS.parents[2] / "corpus" / "manifest.toml").read_text(encoding="utf-8"))
        by_name = {d["name"]: d for d in corpus["design"]}
        table = self.load(ROOT_BENCHMARKS.read_text(encoding="utf-8"), by_name)
        self.assertEqual([b["name"] for b in table], ["rtl-run", "gate-level-sdf", "regression"])
        for benchmark in table:
            self.assertGreaterEqual(len(benchmark["designs"]), 2, benchmark["name"])
            for name in benchmark["designs"]:
                for sim in benchmark["sims"]:
                    self.assertEqual(by_name[name][sim]["status"], "completes", f"{name} under {sim}")
        self.assertEqual(table[2]["tests"], 100)
        self.assertEqual({by_name[name]["level"] for name in table[1]["designs"]}, {"gate"})
        self.assertEqual(table[1]["sims"], ["icarus"])
        self.assertIn("verilator", table[1]["unsupported"])
        self.assertEqual({by_name[name]["level"] for name in table[2]["designs"]}, {"rtl"})


class List(BenchCase):
    def test_list_prints_the_committed_benchmarks(self):
        result = self.bench("list")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("rtl-run", result.stdout)
        self.assertIn("regression", result.stdout)
        self.assertIn("unsupported (has no SDF annotation", result.stdout)


if __name__ == "__main__":
    unittest.main()
