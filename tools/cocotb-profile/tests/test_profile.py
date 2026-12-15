"""The profiler's arithmetic and the document against the committed data."""

import json
import os
import re
import sys
import tempfile
import unittest
from itertools import pairwise
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import support  # noqa: E402

tool = support.tool("cocotb_profile")
hook = support.tool("cocotb_profile_hook")
CLASSES = ("kernel_ns", "calls_in_ns", "callbacks_out_ns", "python_ns")


def data(sim):
    return [json.loads((support.DATA / f"{sim}{suffix}.json").read_text(encoding="utf-8"))
            for suffix in ("", "-waves")]


class Split(unittest.TestCase):
    def test_classes_partition_the_span(self):
        record = support.sample(support.profile(
            callbacks=[("cbStartOfSimulation", 1, 20_000, 1)],
            vpi=[("vpi_get_value", 10, 1_000, 1_000, 600), ("vpi_put_value", 5, 500, 500, 500)],
            python=(4, 8_000, 2_000),
        ), wall=23_000)
        split = tool.classify(record["profile"])
        self.assertEqual(split["span_ns"], 20_000)
        self.assertEqual(split["kernel_ns"], 0)
        self.assertEqual(split["calls_in_ns"], 1_500)
        self.assertEqual(split["python_ns"], 6_900)
        self.assertEqual(split["callbacks_out_ns"], 11_600)
        self.assertEqual(split["calls_in"], 15)
        self.assertEqual(split["callbacks_out"], 1)
        self.assertEqual(split["into_python"], 4)
        self.assertEqual(sum(split[c] for c in CLASSES), split["span_ns"])

    def test_kernel_is_what_no_cocotb_code_runs(self):
        record = support.sample(support.profile(callbacks=[("cbAfterDelay", 3, 12_000, 3)]), wall=15_000)
        split = tool.classify(record["profile"])
        self.assertEqual(split["kernel_ns"], 8_000)
        self.assertEqual(split["callbacks_out_ns"], 12_000)
        self.assertEqual(split["startup_ns"], 4_000)
        self.assertEqual(split["teardown_ns"], 2_000)

    def test_no_activity_is_all_zero(self):
        empty = support.profile()
        empty.update(first_activity=0, last_activity=0, first_callback=0)
        split = tool.classify(empty)
        for key in ("span_ns", "startup_ns", "teardown_ns", "kernel_ns", *CLASSES):
            self.assertEqual(split[key], 0, key)

    def test_without_a_clock_the_count_is_none(self):
        split = tool.classify(support.profile(clocks=7))
        self.assertEqual(split["clocks"], 7)
        self.assertIsNone(tool.classify(support.profile())["clocks"])


class Summary(unittest.TestCase):
    def entry(self, *splits):
        samples = []
        for split in splits:
            record = support.sample(support.profile(), wall=split["span_ns"] + 3_000)
            record["split"] = split
            samples.append(record)
        return {"design": "d", "sim": "icarus", "waves": False, "lines": 10, "clock": "clk", "samples": samples}

    def test_medians_and_extremes(self):
        def split(span, clocks):
            return tool.classify(support.profile(last=5_000 + span, clocks=clocks))
        s = tool.summary(self.entry(split(10_000, 1), split(30_000, 2), split(20_000, 3)))
        self.assertEqual(s["span_ns"], 20_000)
        self.assertEqual(s["span_min_ns"], 10_000)
        self.assertEqual(s["span_max_ns"], 30_000)
        self.assertEqual(s["clocks"], 2)

    def test_order_is_by_size(self):
        small = self.entry(tool.classify(support.profile()))
        small["lines"] = 1
        big = self.entry(tool.classify(support.profile()))
        big["lines"], big["design"] = 99, "zzz"
        rows = tool.ordered([{"sim": "icarus", "designs": {"b": big, "a": small}}], waves=False)
        self.assertEqual([entry["design"] for entry, _ in rows], ["d", "zzz"])

    def test_an_empty_bench_has_no_summary(self):
        self.assertIsNone(tool.summary({"samples": []}))


class Hook(unittest.TestCase):
    def test_counted_calls_enter_and_leave_in_order(self):
        calls = []
        counted = hook._counting(lambda *a: calls.append(("f", a)), lambda: calls.append("enter"), lambda: calls.append("leave"))
        self.assertIsNone(counted(1, 2))
        self.assertEqual(calls, ["enter", ("f", (1, 2)), "leave"])

    def test_an_exception_still_leaves(self):
        calls = []
        def boom():
            raise RuntimeError("bench failed")
        counted = hook._counting(boom, lambda: calls.append("enter"), lambda: calls.append("leave"))
        with self.assertRaises(RuntimeError):
            counted()
        self.assertEqual(calls, ["enter", "leave"])

    def test_the_finder_wraps_a_module_once_it_is_imported(self):
        seen = []
        name = "colorsys"
        hook.WRAPPERS[name] = lambda module: seen.append(module.__name__)
        sys.modules.pop(name, None)
        try:
            hook.install()
            import colorsys  # noqa: F401
        finally:
            del hook.WRAPPERS[name]
            sys.meta_path[:] = [f for f in sys.meta_path if not isinstance(f, hook._Finder)]
        self.assertEqual(seen, [name])

    def test_registrars_name_the_callback_position(self):
        for name, index in hook.REGISTRARS.items():
            self.assertIn(index, (0, 1), name)
        self.assertIn("register_timed_callback", hook.REGISTRARS)
        self.assertEqual(hook.REGISTRARS["register_value_change_callback"], 1)


class Install(unittest.TestCase):
    def test_replacing_a_file_does_not_write_through_its_hardlinks(self):
        with tempfile.TemporaryDirectory() as tmp:
            target, twin, source = (Path(tmp) / n for n in ("venv-file", "cache-file", "new-file"))
            target.write_text("installed by the wheel")
            os.link(target, twin)
            source.write_text("patched")
            tool.replace(source, target)
            self.assertEqual(target.read_text(), "patched")
            self.assertEqual(twin.read_text(), "installed by the wheel")


class Data(unittest.TestCase):
    def test_every_sample_completed_and_sums_to_its_span(self):
        for sim in ("icarus", "verilator"):
            benches = 0
            for result in data(sim):
                self.assertEqual(result["sim"], sim)
                for key, entry in result["designs"].items():
                    self.assertEqual(len(entry["samples"]), 3, key)
                    for sample in entry["samples"]:
                        self.assertEqual((sample["code"], sample["failures"], sample["errors"]), (0, 0, 0), key)
                        self.assertGreater(sample["tests"], 0, key)
                        self.assertEqual(sample["profile"]["callbacks_unwrapped"], 0, key)
                        self.assertEqual(sample["profile"]["finish_seen"], 1, key)
                        split = sample["split"]
                        self.assertEqual(sum(split[c] for c in CLASSES), split["span_ns"], key)
                        self.assertGreaterEqual(min(split[c] for c in CLASSES), -1_000_000, key)
            benches = len(data(sim)[0]["designs"])
            self.assertGreaterEqual(benches, 5)

    def test_the_benches_are_of_different_sizes(self):
        lines = {entry["lines"] for entry in data("icarus")[0]["designs"].values()}
        self.assertGreaterEqual(len(lines), 5)


class Document(unittest.TestCase):
    def blocks(self, text):
        """The `<!-- profile:title -->` blocks in order: (title, what stands under it up to the next heading)."""
        blocks, title, lines = [], None, []
        for line in text.splitlines():
            if line.startswith("<!-- profile:") and line.endswith("-->"):
                if title is not None:
                    blocks.append((title, "\n".join(lines).strip()))
                title, lines = line[len("<!-- profile:"):-len("-->")].strip(), []
            elif title is not None:
                if line.startswith("<!-- ") or line.startswith("#"):
                    blocks.append((title, "\n".join(lines).strip()))
                    title = None
                else:
                    lines.append(line)
        if title is not None:
            blocks.append((title, "\n".join(lines).strip()))
        return blocks

    def cells(self, row):
        """The cells of a table row; the pipes around the first and the last cell are optional."""
        return [cell.strip() for cell in row.strip().removeprefix("|").removesuffix("|").split("|")]

    def is_delimiter(self, row):
        """A GFM delimiter row: every cell is hyphens, with a colon allowed at either end."""
        return all(re.fullmatch(r":?-+:?", cell) for cell in self.cells(row))

    def tables(self, text):
        """Every table in `text` as (header cells, delimiter cells), in order."""
        return [(self.cells(header), self.cells(delimiter))
                for header, delimiter in pairwise(text.splitlines()) if self.is_delimiter(delimiter)]

    def assert_well_formed(self, text, where):
        """Every table in `text` has a delimiter row with as many cells as its header."""
        for header, delimiter in self.tables(text):
            self.assertEqual(
                len(delimiter), len(header),
                f"{where}: the table of {' | '.join(header)} has a {len(delimiter)}-cell delimiter row "
                f"under a {len(header)}-cell header",
            )

    def test_the_tables_are_the_data(self):
        doc = self.blocks(support.DOC.read_text(encoding="utf-8"))
        for sim in ("icarus", "verilator"):
            for title, table in self.blocks(tool.report(data(sim))):
                self.assertIn((title, table), doc, f"{sim}: {title} table differs from the data")

    def test_every_table_is_present_once_per_simulator(self):
        titles = [title for title, _ in self.blocks(support.DOC.read_text(encoding="utf-8"))]
        for title in ("split", "crossings", "routines", "reasons", "waves", "answers"):
            self.assertEqual(titles.count(title), 2, title)

    def test_the_tool_emits_well_formed_tables(self):
        for sim in ("icarus", "verilator"):
            for title, table in self.blocks(tool.report(data(sim))):
                self.assertEqual(len(self.tables(table)), 1, f"{sim}: {title} is not one table")
                self.assert_well_formed(table, f"{sim}: {title}")

    def test_the_document_tables_are_well_formed(self):
        self.assert_well_formed(support.DOC.read_text(encoding="utf-8"), "docs/cocotb-profile.md")


if __name__ == "__main__":
    unittest.main()
