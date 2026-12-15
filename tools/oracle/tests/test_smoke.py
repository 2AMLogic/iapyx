import shlex
import unittest
from pathlib import Path

from support import (
    FAKE_OUTPUT,
    OracleTestCase,
    fake_archive,
    fake_pins,
    load_oracle,
    write_design,
)

OK = 0
MISMATCH = 1
USAGE = 2
BUILD = 5


class NormalizeOutputTest(unittest.TestCase):
    def setUp(self):
        self.normalize = load_oracle().normalize_output

    def test_keeps_the_design_output_and_trims_trailing_whitespace(self):
        self.assertEqual(self.normalize("a=1  \nb=2\n"), ["a=1", "b=2"])

    def test_drops_the_icarus_finish_note(self):
        text = "a=1\n/abs/counter_tb.v:30: $finish called at 70000 (1ps)\n"
        self.assertEqual(self.normalize(text), ["a=1"])

    def test_drops_the_verilator_finish_note_and_simulation_report(self):
        text = (
            "a=1\n"
            "- /abs/counter_tb.v:30: Verilog $finish\n"
            "- S i m u l a t i o n   R e p o r t: Verilator 9.9 2099-01-01\n"
            "- Verilator: $finish at 70ns; walltime 0.000 s; speed 1.658 ms/s\n"
            "- Verilator: cpu 0.000 s on 1 threads; allocated 4 MB\n"
        )
        self.assertEqual(self.normalize(text), ["a=1"])

    def test_keeps_design_lines_that_merely_look_like_notes(self):
        self.assertEqual(
            self.normalize("- cycle=7\nfinish=1\n"), ["- cycle=7", "finish=1"]
        )

    def test_drops_trailing_blank_lines_but_keeps_inner_ones(self):
        self.assertEqual(self.normalize("a=1\n\nb=2\n\n\n"), ["a=1", "", "b=2"])

    def test_empty_output_normalizes_to_no_lines(self):
        self.assertEqual(self.normalize(""), [])


class SmokeTest(OracleTestCase):
    def setUp(self):
        super().setUp()
        self.design = write_design(self.tmp / "design", FAKE_OUTPUT)

    def test_passes_when_both_references_match_the_expected_output(self):
        result = self.oracle("smoke", "--dir", self.design)
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertIn(
            "iverilog 99.0: output matches expected.txt (2 lines)", result.stderr
        )
        self.assertIn(
            "verilator 99.1: output matches expected.txt (2 lines)", result.stderr
        )
        self.assertEqual(result.stdout, "")

    def test_compiles_with_each_reference_and_runs_the_model_from_the_same_scratch_dir(
        self,
    ):
        self.assertEqual(self.oracle("smoke", "--dir", self.design).returncode, OK)
        calls = [
            shlex.split(line)
            for line in (self.home / "argv").read_text(encoding="utf-8").splitlines()
        ]
        self.assertEqual([call[0] for call in calls], ["iverilog", "vvp", "verilator"])
        compile_args, vvp_args, verilator_args = calls
        design = [str(self.design / "counter.v"), str(self.design / "counter_tb.v")]
        self.assertIn("-g2012", compile_args)
        program = Path(compile_args[compile_args.index("-o") + 1])
        self.assertEqual(compile_args[-2:], design)
        self.assertEqual(vvp_args, ["vvp", str(program)])
        self.assertEqual(verilator_args[1:3], ["--binary", "--timing"])
        self.assertEqual(
            Path(verilator_args[verilator_args.index("--Mdir") + 1]),
            program.parent / "obj_dir",
        )
        self.assertEqual(
            verilator_args[verilator_args.index("--top-module") + 1], "counter_tb"
        )
        self.assertEqual(verilator_args[-2:], design)

    def test_fails_with_a_diff_when_the_output_differs(self):
        write_design(self.design, FAKE_OUTPUT + ["cycle=2 reset=0 en=0 count=1"])
        result = self.oracle("smoke", "--dir", self.design)
        self.assertEqual(result.returncode, MISMATCH)
        self.assertIn("--- expected.txt", result.stderr)
        self.assertIn("+++ iverilog", result.stderr)
        self.assertIn("+++ verilator", result.stderr)
        self.assertIn("-cycle=2 reset=0 en=0 count=1", result.stderr)
        self.assertIn("differs from expected.txt", result.stderr)

    def test_fails_when_only_one_reference_disagrees(self):
        other = fake_archive(
            self.tmp / "other",
            "fake",
            "99.0",
            "99.1",
            FAKE_OUTPUT,
            verilator_output=FAKE_OUTPUT + ["extra"],
        )
        fake_pins(self.pins, other)
        result = self.oracle("smoke", "--dir", self.design)
        self.assertEqual(result.returncode, MISMATCH)
        self.assertIn(
            "iverilog 99.0: output matches expected.txt (2 lines)", result.stderr
        )
        self.assertIn("+++ verilator", result.stderr)
        self.assertIn("+extra", result.stderr)
        self.assertNotIn("+++ iverilog", result.stderr)

    def test_fails_when_a_reference_cannot_compile_the_design(self):
        self.assertEqual(self.oracle("ensure").returncode, OK)
        broken = {
            "iverilog": (
                'echo "Icarus Verilog version 99.0 (stable) (fake)"; exit 0',
                "iverilog-99.0",
            ),
            "verilator": (
                'echo "Verilator 99.1 2099-01-01 rev vUNKNOWN"; exit 0',
                "verilator-99.1",
            ),
        }
        for tool, (banner, prefix) in broken.items():
            binary = self.home / prefix / "bin" / tool
            binary.write_text(
                f'#!/bin/sh\ncase "$1" in -V|--version) {banner};; esac\necho "%Error: nope"\nexit 1\n',
                encoding="utf-8",
            )
        result = self.oracle("smoke", "--dir", self.design)
        self.assertEqual(result.returncode, BUILD)
        self.assertIn("iverilog: `", result.stderr)
        self.assertIn("%Error: nope", result.stderr)

    def test_requires_exactly_one_testbench(self):
        (self.design / "other_tb.v").write_text(
            "module other_tb; endmodule\n", encoding="utf-8"
        )
        result = self.oracle("smoke", "--dir", self.design)
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("exactly one *_tb.v", result.stderr)

    def test_cleans_its_scratch_directory_unless_asked_to_keep_it(self):
        kept = self.oracle(
            "smoke", "--dir", self.design, "--keep", TMPDIR=str(self.tmp)
        )
        self.assertEqual(kept.returncode, OK, kept.stderr)
        leftovers = list(self.tmp.glob("iapyx-oracle-smoke-*"))
        self.assertEqual(len(leftovers), 1)
        self.assertTrue((leftovers[0] / "obj_dir" / "Vcounter_tb").exists())
        removed = self.oracle("smoke", "--dir", self.design, TMPDIR=str(self.tmp))
        self.assertEqual(removed.returncode, OK, removed.stderr)
        self.assertEqual(list(self.tmp.glob("iapyx-oracle-smoke-*")), leftovers)

    def test_requires_expected_output_next_to_the_design(self):
        (self.design / "expected.txt").unlink()
        result = self.oracle("smoke", "--dir", self.design)
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("expected.txt is missing", result.stderr)
        self.assertEqual(self.build_count(), 0)

    def test_rejects_a_bad_design_directory_before_building_anything(self):
        result = self.oracle("smoke", "--dir", self.tmp / "nowhere")
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("exactly one *_tb.v", result.stderr)
        self.assertFalse(self.home.exists())
