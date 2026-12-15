"""corpus/manifest.toml keeps the promises the corpus issue makes."""

import tomllib
import unittest
from pathlib import Path

from support import MEASUREMENT, REPO, ROOT_MANIFEST, CorpusCase, design, manifest

FIELDS = ("date", "host", "threads", "icarus", "verilator", "cocotb", "command", "span", "samples")


def load(path=ROOT_MANIFEST):
    return tomllib.loads(Path(path).read_text(encoding="utf-8"))


class TheManifest(CorpusCase):
    def test_the_tool_accepts_it(self):
        result = self.corpus("list")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("design(s)", result.stdout)

    def test_at_least_thirty_designs(self):
        self.assertGreaterEqual(len(load()["design"]), 30)

    def test_every_design_records_its_licence_and_pin(self):
        for entry in load()["design"]:
            with self.subTest(entry["name"]):
                self.assertRegex(entry["licence"], r"^[A-Za-z0-9][A-Za-z0-9.+-]*$")
                if entry.get("vendored"):
                    self.assertTrue((REPO / "corpus" / entry["path"]).is_dir())
                    continue
                self.assertRegex(entry["revision"], r"^[0-9a-f]{40}$")
                self.assertIn(entry["revision"], entry["url"])
                self.assertTrue(entry["source"].startswith("https://"))
                self.assertRegex(entry["sha256"], r"^[0-9a-f]{64}$")
                self.assertTrue(entry["paths"])

    def test_at_least_ten_designs_run_to_completion_under_both_references_in_ci(self):
        ci = [d for d in load()["design"] if d["ci"]]
        self.assertGreaterEqual(len(ci), 10)
        for entry in ci:
            for sim in ("icarus", "verilator"):
                self.assertEqual(entry[sim]["status"], "completes", f"{entry['name']} under {sim}")

    def test_the_corpus_spans_levels_and_testbenches(self):
        designs = load()["design"]
        self.assertEqual({d["level"] for d in designs}, {"rtl", "gate"})
        self.assertEqual({d["testbench"] for d in designs}, {"verilog", "cocotb"})
        self.assertTrue(any(d["level"] == "gate" and d.get("sdf") and d["ci"] for d in designs))
        self.assertTrue(any(d["testbench"] == "cocotb" and d["ci"] for d in designs))
        self.assertTrue(any(d["testbench"] == "verilog" and d["ci"] for d in designs))

    def test_every_measured_run_carries_its_conditions(self):
        data = load()
        for field in FIELDS:
            self.assertTrue(data["measurement"][field].strip(), field)
        for entry in data["design"]:
            for sim in ("icarus", "verilator"):
                reference = entry[sim]
                if reference["status"] != "completes":
                    continue
                with self.subTest(f"{entry['name']} under {sim}"):
                    self.assertGreater(reference["build"], 0)
                    for key in ("median", "min", "max"):
                        self.assertGreaterEqual(reference["run"][key], 0)
                    self.assertLessEqual(reference["run"]["min"], reference["run"]["median"])
                    self.assertGreaterEqual(reference["run"]["max"], reference["run"]["median"])

    def test_names_are_unique(self):
        names = [d["name"] for d in load()["design"]]
        self.assertEqual(len(names), len(set(names)))


class ABrokenManifest(CorpusCase):
    def rejects(self, designs, measurement=MEASUREMENT):
        return self.corpus("list", "--manifest", str(manifest(self.tmp / "broken.toml", designs, measurement)))

    def test_missing_fields_are_refused(self):
        for key in ("licence", "revision", "sha256", "source", "url", "paths", "lines", "top", "sources", "ci"):
            with self.subTest(missing=key):
                entry = {k: v for k, v in design().items() if k != key}
                result = self.rejects([entry])
                self.assertEqual(result.returncode, 3, result.stderr)
                self.assertIn(key, result.stderr)

    def test_defines_have_the_shape_their_bench_reads(self):
        cocotb = dict(testbench="cocotb", test_module="t", sources=["rtl/tiny.v"])
        self.assertEqual(self.rejects([design(defines="X")]).returncode, 3)
        self.assertEqual(self.rejects([design(defines=["X"])]).returncode, 0)
        self.assertEqual(self.rejects([design(defines=["X"], **cocotb)]).returncode, 3)
        self.assertEqual(self.rejects([design(defines={"X": "1"}, **cocotb)]).returncode, 0)

    def test_a_cocotb_entry_needs_sources_like_any_other(self):
        entry = design(testbench="cocotb", test_module="t")
        entry.pop("sources")
        self.assertEqual(self.rejects([entry]).returncode, 3)

    def test_short_revisions_and_odd_digests_are_refused(self):
        self.assertEqual(self.rejects([design(revision="abc123")]).returncode, 3)
        self.assertEqual(self.rejects([design(sha256="abc")]).returncode, 3)

    def test_a_ci_design_must_complete_under_both(self):
        entry = design(verilator={"status": "fails", "reason": "x"})
        self.assertEqual(self.rejects([entry]).returncode, 3)

    def test_a_failing_reference_gives_a_reason(self):
        entry = design(ci=False, verilator={"status": "fails"})
        self.assertEqual(self.rejects([entry]).returncode, 3)
        entry = design(ci=False, verilator={"status": "fails", "reason": "unsupported construct"})
        result = self.rejects([entry])
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_gate_level_designs_count_cells_and_rtl_ones_lines(self):
        self.assertEqual(self.rejects([design(level="gate", cells=4)]).returncode, 3)
        self.assertEqual(self.rejects([design(cells=4)]).returncode, 3)
        gate = design(name="gate", level="gate", cells=4, rtl=["rtl/g.v"], paths=["rtl/g.v"], sources=["rtl/g.v"])
        gate.pop("lines")
        self.assertEqual(self.rejects([gate]).returncode, 0)

    def test_the_measurement_block_is_required(self):
        result = self.rejects([design()], measurement="")
        self.assertEqual(result.returncode, 3)
        self.assertIn("measurement", result.stderr)

    def test_a_malformed_file_names_the_line(self):
        path = self.tmp / "manifest.toml"
        path.write_text("schema = \n", encoding="utf-8")
        result = self.corpus("list", "--manifest", str(path))
        self.assertEqual(result.returncode, 3)
        self.assertIn("line 1", result.stderr)

    def test_an_unknown_design_name_is_a_usage_error(self):
        self.assertEqual(self.corpus("fetch", "no-such-design").returncode, 2)


if __name__ == "__main__":
    unittest.main()
