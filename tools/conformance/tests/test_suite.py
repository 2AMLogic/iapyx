import re
import unittest
from pathlib import Path

from support import (
    PIN_KEYS,
    REVISION,
    ConformanceTestCase,
    load_conformance,
    test_file,
    write_pin,
    write_suite,
)

OK = 0
PIN = 3
FETCH = 4

VALID = (
    "[sv-tests]\n"
    f'revision = "{REVISION}"\n'
    'url = "https://example.com/sv-tests.tar.gz"\n'
    f'sha256 = "{"a" * 64}"\n'
    'licence = "ISC"\n'
)

FILES = {
    "chapter-5/5.7.1--integers.sv": test_file(
        "integers", "5.7.1", "module top(); endmodule\n", type="simulation elaboration"
    ),
    "chapter-5/5.4--comments.sv": test_file(
        "comments", "5.4", "module empty(); endmodule\n"
    ),
    "chapter-7/7.4--arrays.sv": test_file(
        "arrays",
        "7.4 7.1",
        "module top(); endmodule\n",
        type="simulation",
        defines="WIDTH=8 DEBUG",
    ),
    "chapter-7/7.4--arrays-bad.sv": test_file(
        "arrays-bad",
        "7.4",
        "module top(); endmodule\n",
        type="simulation",
        should_fail_because="C-like assignment is illegal",
    ),
    "chapter-9/9.2--tb.sv": test_file(
        "tb",
        "9.2",
        "//@ok\nmodule tb(); endmodule\nmodule top(); endmodule\n",
        type="simulation",
    ),
    "chapter-9/9.3--named.sv": test_file(
        "named",
        "9.3",
        "module first(); endmodule\n",
        type="simulation",
        top_module="first",
    ),
    "generic/uvm/uvm_1.sv": test_file(
        "uvm-one", "16.4 uvm", "module top(); endmodule\n", type="simulation"
    ),
    "testbenches/bench.sv": test_file(
        "bench", "uvm-req", "module top(); endmodule\n", type="simulation"
    ),
    "chapter-6/6.5--slow.sv": test_file(
        "slow", "6.5", "module top(); endmodule\n", type="simulation", timeout="300"
    ),
}


def without(line_start):
    return "".join(
        line
        for line in VALID.splitlines(keepends=True)
        if not line.startswith(line_start)
    )


class LoadPinTest(unittest.TestCase):
    def setUp(self):
        tool = load_conformance()
        self.load = tool.load_pin
        self.error = tool.ConformanceError

    def test_reads_the_section(self):
        pin = self.load("# comment\n\n" + VALID)
        self.assertEqual(
            pin,
            {
                "revision": REVISION,
                "url": "https://example.com/sv-tests.tar.gz",
                "sha256": "a" * 64,
                "licence": "ISC",
            },
        )

    def test_allows_a_file_url_and_a_trailing_comment(self):
        text = VALID.replace("https://example.com", "file:///tmp").replace(
            'licence = "ISC"', 'licence = "ISC"  # permissive'
        )
        self.assertEqual(self.load(text)["url"], "file:///tmp/sv-tests.tar.gz")

    def test_rejects_a_line_it_cannot_read(self):
        with self.assertRaisesRegex(self.error, "line 2: expected"):
            self.load("[sv-tests]\nrevision = abc\n")

    def test_rejects_a_key_outside_a_section(self):
        with self.assertRaisesRegex(self.error, "line 1: expected"):
            self.load('revision = "abc"\n')

    def test_rejects_an_unknown_suite(self):
        with self.assertRaisesRegex(self.error, r"unknown suite \[ivtest\]"):
            self.load(VALID + '[ivtest]\nrevision = "' + REVISION + '"\n')

    def test_rejects_a_missing_section(self):
        with self.assertRaisesRegex(self.error, "missing \\[sv-tests\\] section"):
            self.load("")

    def test_rejects_an_unknown_key(self):
        with self.assertRaisesRegex(self.error, "unknown key flags in \\[sv-tests\\]"):
            self.load(VALID.replace("\nlicence", '\nflags = "-v"\nlicence'))

    def test_rejects_a_missing_key(self):
        values = {"revision": "rev", "url": "url", "sha256": "sha", "licence": "lic"}
        for key in PIN_KEYS:
            with (
                self.subTest(key=key),
                self.assertRaisesRegex(self.error, f"\\[sv-tests\\] has no {key}"),
            ):
                self.load(without(values[key]))

    def test_rejects_a_revision_that_is_not_a_commit(self):
        for revision in (
            "master",
            "v1.0",
            REVISION.upper(),
            REVISION[:-1],
            REVISION + "0",
        ):
            with (
                self.subTest(revision=revision),
                self.assertRaisesRegex(self.error, "40 lowercase hex digits"),
            ):
                self.load(VALID.replace(REVISION, revision))

    def test_rejects_a_bad_digest(self):
        with self.assertRaisesRegex(self.error, "64 lowercase hex digits"):
            self.load(VALID.replace("a" * 64, "A" * 64))

    def test_rejects_a_plain_http_url(self):
        with self.assertRaisesRegex(self.error, "must start with https:// or file://"):
            self.load(VALID.replace("https://", "http://"))

    def test_rejects_an_empty_licence(self):
        with self.assertRaisesRegex(self.error, "\\[sv-tests\\] has no licence"):
            self.load(VALID.replace('licence = "ISC"', 'licence = ""'))

    def test_rejects_a_duplicate_section(self):
        with self.assertRaisesRegex(self.error, "line 6: duplicate \\[sv-tests\\]"):
            self.load(VALID + "[sv-tests]\n")

    def test_an_unknown_key_is_reported_at_its_line_before_an_unknown_suite_below_it(self):
        broken = VALID.replace("\nlicence", '\nflags = "-v"\nlicence') + "[ivtest]\n"
        with self.assertRaisesRegex(self.error, r"line 5: unknown key flags in \[sv-tests\]"):
            self.load(broken)

    def test_of_two_lines_it_cannot_read_the_first_is_reported(self):
        with self.assertRaisesRegex(self.error, "line 2: expected"):
            self.load("[sv-tests]\nrevision = abc\nurl = 1\n")

    def test_a_line_it_cannot_read_is_reported_before_a_duplicate_section_below_it(self):
        broken = VALID.replace('licence = "ISC"', "licence = ISC") + "[sv-tests]\n"
        with self.assertRaisesRegex(self.error, "line 5: expected"):
            self.load(broken)


class RealPinTest(unittest.TestCase):
    def test_the_pin_names_a_commit_and_its_archive(self):
        tool = load_conformance()
        text = (tool.HERE / "suite.toml").read_text(encoding="utf-8")
        pin = tool.load_pin(text)
        self.assertEqual(sorted(pin), sorted(PIN_KEYS))
        self.assertRegex(pin["revision"], r"^[0-9a-f]{40}$")
        self.assertTrue(
            pin["url"].startswith("https://github.com/chipsalliance/sv-tests/archive/"),
            pin["url"],
        )
        self.assertIn(pin["revision"], pin["url"])
        self.assertRegex(pin["sha256"], r"^[0-9a-f]{64}$")
        self.assertEqual(pin["licence"], "ISC")

    def test_the_revision_is_written_in_exactly_one_non_record_file(self):
        tool = load_conformance()
        pin = tool.load_pin((tool.HERE / "suite.toml").read_text(encoding="utf-8"))
        for path in tool_files():
            text = path.read_text(encoding="utf-8", errors="replace")
            self.assertNotIn(pin["revision"], text, f"{path} restates the suite pin")
            self.assertNotIn(pin["sha256"], text, f"{path} restates the archive digest")


def tool_files():
    """Every file of tools/conformance a reader maintains, except the records."""
    here = load_conformance().HERE
    skip = {"tests", "__pycache__", "baselines"}
    for path in sorted(here.rglob("*")):
        inside = set(path.relative_to(here).parts)
        if path.is_file() and path.name != "suite.toml" and not skip & inside:
            yield path


class FetchTest(ConformanceTestCase):
    def setUp(self):
        super().setUp()
        self.archive = self.archive(FILES)
        write_pin(self.pin, self.archive)

    def installed(self):
        return self.home / f"sv-tests-{REVISION}"

    def test_fetch_unpacks_the_archive_under_home_without_its_top_directory(self):
        result = self.conformance("fetch")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(result.lines, [str(self.installed())])
        tests = self.installed() / "tests"
        self.assertEqual(
            sorted(p.relative_to(tests).as_posix() for p in tests.rglob("*.sv")),
            sorted(FILES),
        )
        self.assertTrue((self.installed() / "LICENSE").is_file())
        self.assertTrue((self.installed() / "conf" / "lrm.conf").is_file())
        self.assertEqual(
            (self.installed() / ".iapyx-suite").read_text(encoding="utf-8").strip(),
            self.archive["sha256"],
        )

    def test_a_second_fetch_installs_nothing_new(self):
        self.assertEqual(self.conformance("fetch").returncode, OK)
        stamp = (self.installed() / ".iapyx-suite").stat().st_mtime_ns
        Path(self.archive["url"][len("file://") :]).unlink()
        self.assertEqual(self.conformance("fetch").returncode, OK)
        self.assertEqual((self.installed() / ".iapyx-suite").stat().st_mtime_ns, stamp)

    def test_path_prints_where_the_suite_is_installed(self):
        result = self.conformance("path")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(result.lines, [str(self.installed())])

    def test_fails_when_the_digest_differs(self):
        pin = write_pin(self.pin, self.archive)
        pin.write_text(pin.read_text().replace(self.archive["sha256"], "0" * 64))
        result = self.conformance("fetch")
        self.assertEqual(result.returncode, FETCH)
        self.assertIn("has sha256", result.stderr)
        self.assertFalse(self.installed().exists())

    def test_a_hash_mismatch_leaves_no_final_file_and_exits_with_fetch(self):
        pin = write_pin(self.pin, self.archive)
        pin.write_text(pin.read_text().replace(self.archive["sha256"], "0" * 64))
        result = self.conformance("fetch")
        self.assertEqual(result.returncode, FETCH)
        self.assertIn(f"suite.toml says {'0' * 64}", result.stderr)
        self.assertEqual(list((self.home / "dist").iterdir()), [])
        self.assertFalse(self.installed().exists())
        write_pin(self.pin, self.archive)
        self.assertEqual(self.conformance("fetch").returncode, OK)

    def test_fails_when_the_archive_cannot_be_fetched(self):
        Path(self.archive["url"][len("file://") :]).unlink()
        result = self.conformance("fetch")
        self.assertEqual(result.returncode, FETCH)
        self.assertIn("cannot download", result.stderr)

    def test_a_stale_install_is_replaced_from_the_archive(self):
        self.conformance("fetch")
        test = self.installed() / "tests" / "chapter-5" / "5.7.1--integers.sv"
        test.write_text("tampered\n", encoding="utf-8")
        (self.installed() / ".iapyx-suite").write_text("0" * 64, encoding="utf-8")
        self.assertEqual(self.conformance("fetch").returncode, OK)
        self.assertEqual(
            test.read_text(encoding="utf-8"), FILES["chapter-5/5.7.1--integers.sv"]
        )

    def test_reports_a_broken_pin_file(self):
        self.pin.write_text("[sv-tests]\nrevision = 1\n", encoding="utf-8")
        result = self.conformance("fetch")
        self.assertEqual(result.returncode, PIN)
        self.assertIn(f"{self.pin}: line 2: expected", result.stderr)

    def test_pin_prints_the_pin_from_the_file_next_to_the_script_by_default(self):
        result = self.conformance("pin", IAPYX_CONFORMANCE_PIN=None)
        self.assertEqual(result.returncode, OK, result.stderr)
        revision = re.search(
            r'revision = "([0-9a-f]{40})"',
            (load_conformance().HERE / "suite.toml").read_text(),
        ).group(1)
        self.assertEqual(result.lines, [f"sv-tests {revision} ISC"])


class MetadataTest(unittest.TestCase):
    def setUp(self):
        self.tool = load_conformance()

    def test_reads_every_metadata_line_and_lowercases_its_key(self):
        meta = self.tool.read_metadata(
            "/*\n:name: a test\n:tags: 5.4\n:RUNNER_Verilator_Flags: -Werror-WIDTH\n"
            "  :indented: ignored\n:not a key\n:name: second\n*/\nmodule top(); endmodule\n"
        )
        self.assertEqual(
            meta,
            {
                "name": "a test",
                "tags": "5.4",
                "runner_verilator_flags": "-Werror-WIDTH",
            },
        )

    def test_keeps_an_empty_value_so_a_key_is_never_lost(self):
        self.assertEqual(
            self.tool.read_metadata(":should_fail_because:\n:tags: 5.4\n"),
            {"should_fail_because": "", "tags": "5.4"},
        )

    def test_guesses_the_top_module_from_metadata_then_top_then_the_first_module(self):
        self.assertEqual(self.tool.guess_top("//@ok\nmodule top(); endmodule"), "top")
        self.assertEqual(
            self.tool.guess_top("module a(); endmodule\nmodule top(); endmodule"), "top"
        )
        self.assertEqual(
            self.tool.guess_top("module a(); endmodule\nmodule b(); endmodule"), "a"
        )
        self.assertEqual(
            self.tool.guess_top(
                "/* module ghost(); */\n// module phantom();\nmodule real(); endmodule"
            ),
            "real",
        )
        self.assertIsNone(self.tool.guess_top("class c; endclass\n"))
        self.assertIsNone(self.tool.guess_top(""))


class DiscoverTest(ConformanceTestCase):
    def setUp(self):
        super().setUp()
        self.tool = load_conformance()
        self.suite = write_suite(self.tmp / "suite", FILES)

    def test_reads_every_test_with_its_metadata(self):
        tests = self.tool.discover(self.suite)
        by_path = {t["path"]: t for t in tests}
        self.assertEqual(sorted(by_path), sorted(FILES))
        self.assertEqual([t["path"] for t in tests], sorted(FILES))
        integers = by_path["chapter-5/5.7.1--integers.sv"]
        self.assertEqual(integers["name"], "integers")
        self.assertEqual(integers["clause"], "5.7.1")
        self.assertEqual(integers["chapter"], 5)
        self.assertEqual(integers["tags"], ["5.7.1"])
        self.assertEqual(integers["type"], ["simulation", "elaboration"])
        self.assertEqual(integers["expected"], "pass")
        self.assertEqual(integers["top"], "top")
        self.assertEqual(integers["timeout"], 30)
        self.assertEqual(
            integers["file"], self.suite / "tests" / "chapter-5" / "5.7.1--integers.sv"
        )
        self.assertEqual(integers["files"], [integers["file"]])
        self.assertEqual(integers["incdirs"], [integers["file"].parent])

    def test_the_clause_is_the_first_numeric_tag_and_the_chapter_its_root(self):
        by_path = {t["path"]: t for t in self.tool.discover(self.suite)}
        arrays = by_path["chapter-7/7.4--arrays.sv"]
        self.assertEqual(
            (arrays["clause"], arrays["chapter"], arrays["tags"]),
            ("7.4", 7, ["7.4", "7.1"]),
        )
        comments = by_path["chapter-5/5.4--comments.sv"]
        self.assertEqual(
            (comments["type"], comments["expected"], comments["top"]),
            (["parsing", "elaboration"], "pass", "empty"),
        )
        bench = by_path["testbenches/bench.sv"]
        self.assertEqual(
            (bench["clause"], bench["chapter"], bench["tags"]),
            (None, None, ["uvm-req"]),
        )
        slow = by_path["chapter-6/6.5--slow.sv"]
        self.assertEqual(slow["timeout"], 300)

    def test_an_untagged_test_keeps_its_chapter_directory(self):
        write_suite(
            self.suite,
            {"chapter-22/untagged.sv": "/*\n:name: untagged\n:tags: sanity\n*/\n"},
        )
        (untagged,) = [
            t for t in self.tool.discover(self.suite) if t["name"] == "untagged"
        ]
        self.assertEqual(
            (untagged["chapter"], untagged["clause"], untagged["tags"]),
            (22, None, ["sanity"]),
        )

    def test_a_test_expected_to_fail_records_why(self):
        (bad,) = [
            t for t in self.tool.discover(self.suite) if t["name"] == "arrays-bad"
        ]
        self.assertEqual(bad["expected"], "fail")
        self.assertEqual(bad["should_fail_because"], "C-like assignment is illegal")

    def test_defines_top_module_and_tool_flags_come_from_the_metadata(self):
        by_path = {t["path"]: t for t in self.tool.discover(self.suite)}
        self.assertEqual(
            by_path["chapter-7/7.4--arrays.sv"]["defines"], ["WIDTH=8", "DEBUG"]
        )
        self.assertEqual(by_path["chapter-9/9.3--named.sv"]["top"], "first")
        self.assertEqual(by_path["chapter-9/9.2--tb.sv"]["top"], "top")
        write_suite(
            self.suite,
            {
                "chapter-6/6.1--flags.sv": test_file(
                    "flags",
                    "6.1",
                    type="simulation",
                    runner_verilator_flags="-Werror-WIDTH  --assert",
                )
            },
        )
        (flags,) = [t for t in self.tool.discover(self.suite) if t["name"] == "flags"]
        self.assertEqual(
            flags["tool_flags"], {"verilator": ["-Werror-WIDTH", "--assert"]}
        )

    def test_a_test_needs_the_libraries_its_tags_name(self):
        by_path = {t["path"]: t for t in self.tool.discover(self.suite)}
        self.assertEqual(by_path["generic/uvm/uvm_1.sv"]["libraries"], ["uvm"])
        self.assertEqual(by_path["generic/uvm/uvm_1.sv"]["missing"], ["uvm"])
        self.assertEqual(by_path["chapter-5/5.7.1--integers.sv"]["libraries"], [])
        self.assertEqual(by_path["testbenches/bench.sv"]["libraries"], [])

    def test_a_library_that_is_present_adds_its_files_and_include_directories(self):
        write_suite(self.suite, FILES, third_party=("tests/uvm/src/uvm_pkg.sv",))
        (uvm,) = [t for t in self.tool.discover(self.suite) if t["name"] == "uvm-one"]
        self.assertEqual(uvm["missing"], [])
        self.assertEqual(
            uvm["files"][0],
            self.suite / "third_party" / "tests" / "uvm" / "src" / "uvm_pkg.sv",
        )
        self.assertEqual(
            uvm["incdirs"][0], self.suite / "third_party" / "tests" / "uvm" / "src"
        )

    def test_clause_titles_come_from_the_suite(self):
        titles = self.tool.load_titles(self.suite)
        self.assertEqual(titles["5.7.1"], "Integer literal constants")
        self.assertEqual(titles["uvm"], "Tests imported from UVM")
        self.assertEqual(self.tool.load_titles(self.tmp / "nowhere"), {})


class SelectTest(ConformanceTestCase):
    def setUp(self):
        super().setUp()
        self.tool = load_conformance()
        self.suite = write_suite(self.tmp / "suite", FILES)
        self.tests = self.tool.discover(self.suite)
        self.paths = [t["path"] for t in self.tests]

    def selected(self, **selection):
        picked, counts = self.tool.select(self.tests, self.tool.selection(**selection))
        return [t["path"] for t in picked], counts

    def test_by_default_only_the_tests_the_suite_marks_for_simulation_run(self):
        picked, counts = self.selected()
        self.assertEqual(
            picked,
            [
                "chapter-5/5.7.1--integers.sv",
                "chapter-6/6.5--slow.sv",
                "chapter-7/7.4--arrays-bad.sv",
                "chapter-7/7.4--arrays.sv",
                "chapter-9/9.2--tb.sv",
                "chapter-9/9.3--named.sv",
                "testbenches/bench.sv",
            ],
        )
        self.assertEqual(counts, {"type": 1, "library": 1, "filter": 0})

    def test_every_type_runs_every_test(self):
        picked, counts = self.selected(types="all")
        self.assertEqual(picked, [p for p in self.paths if "uvm_1" not in p])
        self.assertEqual(counts, {"type": 0, "library": 1, "filter": 0})

    def test_a_list_of_types_selects_tests_that_name_any_of_them(self):
        picked, _ = self.selected(types="parsing")
        self.assertEqual(picked, ["chapter-5/5.4--comments.sv"])
        picked, _ = self.selected(types="elaboration")
        self.assertIn("chapter-5/5.4--comments.sv", picked)
        self.assertIn("chapter-5/5.7.1--integers.sv", picked)

    def test_an_unknown_type_is_a_usage_error(self):
        with self.assertRaisesRegex(self.tool.ConformanceError, "unknown stage"):
            self.tool.selection(types="simulation,synthesis")

    def test_tags_chapters_and_a_name_pattern_narrow_the_selection(self):
        self.assertEqual(self.selected(tags=["uvm"])[0], [])
        self.assertEqual(
            self.selected(tags=["uvm", "uvm-req"])[0], ["testbenches/bench.sv"]
        )
        self.assertEqual(
            self.selected(chapters=[7])[0],
            ["chapter-7/7.4--arrays-bad.sv", "chapter-7/7.4--arrays.sv"],
        )
        self.assertEqual(
            self.selected(match="arrays")[0],
            ["chapter-7/7.4--arrays-bad.sv", "chapter-7/7.4--arrays.sv"],
        )
        self.assertEqual(
            self.selected(match="^arrays$")[0], ["chapter-7/7.4--arrays.sv"]
        )
        _, counts = self.selected(chapters=[7])
        self.assertEqual(counts, {"type": 1, "library": 1, "filter": 5})

    def test_shards_partition_the_selection_in_path_order(self):
        everything = self.selected()[0]
        first, _ = self.selected(shard=(1, 3))
        second, _ = self.selected(shard=(2, 3))
        third, _ = self.selected(shard=(3, 3))
        self.assertEqual(
            (first, second, third),
            (everything[0::3], everything[1::3], everything[2::3]),
        )
        self.assertEqual((len(first), len(second), len(third)), (3, 2, 2))

    def test_a_bad_shard_is_a_usage_error(self):
        for shard in ((0, 2), (3, 2), (1, 0)):
            with (
                self.subTest(shard=shard),
                self.assertRaisesRegex(self.tool.ConformanceError, "shard"),
            ):
                self.tool.selection(shard=shard)


if __name__ == "__main__":
    unittest.main()
