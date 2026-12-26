import json
import re
import shutil
import subprocess
import tomllib
import unittest

from support import (
    REPO,
    REVISION,
    SUITE,
    StatusCase,
    design,
    fake_suite,
    record,
    script,
    table,
    test_file,
    write_config,
)

CLAUSES = "| Clause | Title | Tests | Pass | Fail | Unsupported | Timeout | Pass rate | Δ |"
FIRST = "| Measure | iapyx | Change |"
DESIGNS = "| Design | Testbench | iapyx | Δ | {icarus} | {verilator} |"
STAGES = ("elaboration", "parsing", "simulation")


def pins():
    """The references as a report names them, from the pins file."""
    data = tomllib.loads((REPO / "tools" / "oracle" / "pins.toml").read_text(encoding="utf-8"))
    return (
        f"Icarus Verilog {data['iverilog']['version']}",
        f"Verilator {data['verilator']['version']}",
    )


def rows(markdown, header):
    """The table's rows keyed by their first cell."""
    return {row[0]: row[1:] for row in table(markdown, header)}


def summary(markdown):
    """The summary table of a report, whatever revision it compares with."""
    header = next(line for line in markdown.splitlines() if line.startswith("| Measure |"))
    return rows(markdown, header)


class SuiteTest(StatusCase):
    def setUp(self):
        super().setUp()
        self.icarus, self.verilator = pins()

    def test_the_first_report_runs_each_stage_that_has_a_command(self):
        result = self.write()
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.written()
        table_ = summary(text)
        self.assertEqual(
            table_["Suite: preprocessing stage"],
            ["2 of 3 tests passed (66.7%)", "—"],
        )
        for stage in STAGES:
            self.assertEqual(
                table_[f"Suite: {stage} stage"],
                ["not run: status.toml gives no command (1 test in the selection)", "—"],
            )
        self.assertEqual(
            table(text, CLAUSES),
            [
                ["5.7.1", "Integer literal constants", "1", "1", "0", "0", "0", "100.0%", "—"],
                ["7.4", "Packed and unpacked arrays", "2", "1", "1", "0", "0", "50.0%", "—"],
            ],
        )
        self.assertIn("First report: nothing to compare with.", text)

    def test_the_summary_sets_the_references_beside_iapyx(self):
        self.write()
        table_ = summary(self.written())
        self.assertEqual(table_[f"Corpus: under {self.icarus}"], ["1 of 1", "reference"])
        self.assertEqual(table_["Corpus: designs completing under iapyx"], ["0 of 1", "—"])
        for name, title in (("iverilog", self.icarus), ("verilator", self.verilator)):
            data = json.loads((REPO / "tools" / "conformance" / "baselines" / f"{name}.json").read_text(encoding="utf-8"))
            self.assertEqual(
                table_[f"Suite: simulation stage under {title}"],
                [f"{data['outcomes']['pass']} of {len(data['tests'])}", "reference"],
            )

    def test_the_record_carries_what_was_measured(self):
        self.write()
        data = record(self.written())
        self.assertEqual((data["format"], data["kind"]), (1, "iapyx-status"))
        self.assertEqual(data["suite"]["revision"], REVISION)
        self.assertRegex(data["revision"], r"^[0-9a-f]{40}$")
        self.assertRegex(data["date"], r"^\d{4}-\d{2}-\d{2}$")
        self.assertEqual(data["references"], {"icarus": self.icarus, "verilator": self.verilator})
        preprocessing = data["stages"]["preprocessing"]
        self.assertEqual(preprocessing["command"], f"{self.iapyx} -o {{work}}/pp.v {{file}}")
        self.assertEqual(
            preprocessing["outcomes"],
            {"pass": 2, "fail": 1, "unsupported": 0, "timeout": 0},
        )
        self.assertEqual(
            data["clauses"]["preprocessing"]["7.4"],
            {
                "title": "Packed and unpacked arrays",
                "tests": 2,
                "pass": 1,
                "fail": 1,
                "unsupported": 0,
                "timeout": 0,
            },
        )
        self.assertEqual(data["stages"]["simulation"], {"command": None, "selected": 1})

    def test_a_moved_report_is_written_again_with_the_change(self):
        self.write()
        previous = record(self.written())
        result = self.write(FAKE_IAPYX_REFUSE="*-bad.*")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("moved", result.stdout.splitlines()[-1])
        text = self.written()
        self.assertIn(f"| Measure | iapyx | Change since `{previous['revision'][:7]}` |", text)
        table_ = summary(text)
        self.assertEqual(table_["Suite: preprocessing stage"], ["3 of 3 tests passed (100.0%)", "+1 passed"])
        self.assertEqual([row[-1] for row in table(text, CLAUSES)], ["—", "+1"])

    def test_nothing_moved_leaves_the_report_as_it_is(self):
        self.write()
        before = self.written()
        result = self.write()
        self.assertEqual(result.returncode, 10)
        self.assertIn("unchanged", result.stdout.splitlines()[-1])
        self.assertEqual(result.stderr, "")
        self.assertEqual(self.written(), before)

    def test_a_configured_stage_with_no_selected_tests_is_unchanged_on_the_second_run(self):
        self.pin = fake_suite(
            self.tmp, {"chapter-9/9.1--processes.sv": SUITE["chapter-9/9.1--processes.sv"]}
        )
        result = self.write()
        self.assertEqual(result.returncode, 0, result.stderr)
        before = self.written()
        self.assertEqual(record(before)["stages"]["preprocessing"]["selected"], 0)
        self.assertEqual(record(before)["clauses"]["preprocessing"], {})
        result = self.write()
        self.assertEqual(result.returncode, 10, result.stderr)
        self.assertEqual(self.written(), before)

    def test_a_test_without_a_clause_of_its_own_is_kept_under_the_runners_mark(self):
        self.pin = fake_suite(
            self.tmp,
            {
                "chapter-9/9.2--blocks.sv": SUITE["chapter-9/9.2--blocks.sv"],
                "untagged.sv": test_file("untagged", "misc"),
            },
        )
        write_config(self.config, [{"stage": "parsing", "run": f"{self.iapyx} -o {{work}}/pp.v {{file}}"}])
        result = self.write()
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.written()
        self.assertEqual([row[0] for row in table(text, CLAUSES)], ["9.2", "—"])
        self.assertEqual(list(record(text)["clauses"]["parsing"]), ["9.2", "—"])
        self.assertEqual(record(text)["clauses"]["parsing"]["—"]["tests"], 1)
        self.assertEqual(summary(text)["Suite: parsing stage"], ["2 of 2 tests passed (100.0%)", "—"])
        result = self.write()
        self.assertEqual(result.returncode, 10, result.stderr)

    def test_a_clause_that_moves_moves_the_report_though_the_total_does_not(self):
        self.write()
        result = self.write(FAKE_IAPYX_REFUSE="*int-literals* *-bad.*")
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.written()
        self.assertEqual([row[-1] for row in table(text, CLAUSES)], ["-1", "+1"])
        self.assertEqual(summary(text)["Suite: preprocessing stage"], ["2 of 3 tests passed (66.7%)", "unchanged"])

    def test_a_new_revision_on_its_own_does_not_move_the_report(self):
        self.write()
        before = record(self.written())
        # A second commit of our own, in a throwaway repository, so the test
        # does not depend on the checkout having history (CI clones depth 1).
        other = self.tmp / "other.git"
        git = ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "--git-dir", str(other)]
        subprocess.run([*git, "init", "--quiet", "--bare"], check=True, capture_output=True)
        tree = subprocess.run(
            [*git, "hash-object", "-t", "tree", "-w", "--stdin"],
            input="", check=True, capture_output=True, text=True,
        ).stdout.strip()
        head = subprocess.run(
            [*git, "commit-tree", tree, "-m", "another revision"],
            check=True, capture_output=True, text=True,
        ).stdout.strip()
        result = self.write("--revision", head, GIT_DIR=str(other))
        self.assertEqual(result.returncode, 10, result.stderr)
        self.assertEqual(record(self.written()), before)

    def test_a_measurement_back_at_the_published_report_is_unchanged_against_it(self):
        # The workflow measures against the report on main. Main publishes 2/3,
        # a pending report moves to 3/3, then the measurement returns to 2/3:
        # that run must exit 10, which is what makes the workflow withdraw the
        # pending report.
        published = self.tmp / "published.md"
        first = self.status("--out", published)
        self.assertEqual(first.returncode, 0, first.stderr)
        pending = self.tmp / "pending.md"
        second = self.status("--out", pending, "--previous", published, FAKE_IAPYX_REFUSE="*-bad.*")
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertIn("3 of 3 tests passed", pending.read_text(encoding="utf-8"))
        returned = self.tmp / "returned.md"
        third = self.status("--out", returned, "--previous", published)
        self.assertEqual(third.returncode, 10, third.stderr)
        self.assertFalse(returned.exists())

    def test_a_baseline_only_change_moves_the_report_and_is_what_it_shows(self):
        baselines = self.tmp / "baselines"
        shutil.copytree(REPO / "tools" / "conformance" / "baselines", baselines)
        was = json.loads((baselines / "iverilog.json").read_text(encoding="utf-8"))
        self.assertEqual(self.write(IAPYX_STATUS_BASELINES=str(baselines)).returncode, 0)
        shown = f"{was['outcomes']['pass']} of {len(was['tests'])}"
        self.assertEqual(summary(self.written())[f"Suite: simulation stage under {self.icarus}"][0], shown)
        self.assertEqual(record(self.written())["baselines"]["icarus"], shown)
        was["outcomes"]["pass"] += 1
        (baselines / "iverilog.json").write_text(json.dumps(was), encoding="utf-8")
        result = self.write(IAPYX_STATUS_BASELINES=str(baselines))
        self.assertEqual(result.returncode, 0, result.stderr)
        moved = f"{was['outcomes']['pass']} of {len(was['tests'])}"
        self.assertEqual(summary(self.written())[f"Suite: simulation stage under {self.icarus}"][0], moved)
        self.assertEqual(record(self.written())["baselines"]["icarus"], moved)

    def test_a_format_1_report_without_baselines_is_regenerated(self):
        self.write()
        old = self.written()
        data = record(old)
        del data["baselines"]
        start = old.index("<!-- iapyx-status")
        end = old.index("\n-->", start)
        previous = self.tmp / "old.md"
        previous.write_text(
            old[: start + len("<!-- iapyx-status")] + "\n" + json.dumps(data) + old[end:], encoding="utf-8"
        )
        result = self.status("--out", self.out, "--previous", previous)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("baselines", record(self.written()))

    def test_the_previous_report_can_be_another_file(self):
        self.write()
        first = self.tmp / "first.md"
        first.write_text(self.written(), encoding="utf-8")
        self.out.unlink()
        result = self.status("--out", self.out, "--previous", first, FAKE_IAPYX_REFUSE="*-bad.*")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Change since", summary_header(self.written()))
        self.assertIn("First report", first.read_text(encoding="utf-8"))


def summary_header(markdown):
    return next(line for line in markdown.splitlines() if line.startswith("| Measure |"))


class TargetPlaceholderTest(StatusCase):
    def test_the_target_placeholder_is_cargos_target_directory(self):
        write_config(
            self.config,
            [{"stage": "preprocessing", "run": "{target}/debug/fake-iapyx -o {work}/pp.v {file}"}],
        )
        script(self.tmp / "cargo" / "debug", "fake-iapyx", self.iapyx.read_text(encoding="utf-8"))
        result = self.write(CARGO_TARGET_DIR=str(self.tmp / "cargo"))
        self.assertEqual(result.returncode, 0, result.stderr)
        command = record(self.written())["stages"]["preprocessing"]["command"]
        self.assertEqual(command, "{target}/debug/fake-iapyx -o {work}/pp.v {file}")

    def test_without_cargo_target_dir_the_placeholder_is_target(self):
        write_config(self.config, [{"stage": "preprocessing", "run": "{target}/debug/nowhere {file}"}])
        result = self.write(CARGO_TARGET_DIR=None)
        self.assertEqual(result.returncode, 5)
        self.assertIn("target/debug/nowhere", result.stderr)


class UnsupportedExitTest(StatusCase):
    """The optional `unsupported_exit` of a `[[conformance]]` entry: the exit
    status the suite runner reads as unsupported whatever the step printed.
    The parsing stage of the fixture suite holds one test the suite expects
    to be accepted, run here through a command that exits and prints nothing."""

    EXIT = "sh -c 'exit {status}' sh {{file}}"
    GIVEN = "Each test is given `{command}`; an outcome means what "
    MEANING = "[`tools/conformance`](../tools/conformance/README.md) says it means."

    def parsing(self, status, **entry):
        """Run the report with the parsing stage exiting with `status`."""
        write_config(self.config, [{"stage": "parsing", "run": self.EXIT.format(status=status), **entry}])
        result = self.write()
        self.assertEqual(result.returncode, 0, result.stderr)
        return self.written()

    def refused(self, text):
        self.config.write_text(text, encoding="utf-8")
        result = self.write()
        self.assertEqual(result.returncode, 3, result.stderr)
        return result.stderr

    def counts(self, text):
        """Tests, pass, fail, unsupported and timeout of the parsing stage's
        one clause, as the report's table shows them."""
        [row] = table(text, CLAUSES)
        self.assertEqual(row[0], "9.2")
        return row[2:7]

    def test_the_default_configuration_reads_the_front_ends_status_as_unsupported(self):
        data = tomllib.loads((REPO / "tools" / "status" / "status.toml").read_text(encoding="utf-8"))
        stages = {entry["stage"]: entry for entry in data["conformance"]}
        for stage in ("parsing", "elaboration"):
            with self.subTest(stage=stage):
                self.assertEqual(
                    stages[stage]["run"],
                    f"{{target}}/debug/iapyx --stop-after {stage} -I{{include}} -D{{defines}} {{sources}}",
                )
                self.assertEqual(stages[stage]["unsupported_exit"], 3)
        self.assertNotIn("unsupported_exit", stages["preprocessing"])

    def test_a_step_that_exits_with_the_configured_status_is_unsupported(self):
        text = self.parsing(3, unsupported_exit=3)
        self.assertEqual(self.counts(text), ["1", "0", "0", "1", "0"])
        self.assertEqual(
            record(text)["stages"]["parsing"],
            {
                "command": self.EXIT.format(status=3),
                "unsupported_exit": 3,
                "outcomes": {"pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
                "selected": 1,
            },
        )
        self.assertIn(
            self.GIVEN.format(command=self.EXIT.format(status=3))
            + self.MEANING
            + " A step that exits with status 3 counts as unsupported. 0 of 1 test passed (0.0%).",
            text,
        )

    def test_another_exit_status_is_a_failure_with_the_setting(self):
        text = self.parsing(1, unsupported_exit=3)
        self.assertEqual(self.counts(text), ["1", "0", "1", "0", "0"])

    def test_the_configured_status_is_a_failure_without_the_setting(self):
        text = self.parsing(3)
        self.assertEqual(self.counts(text), ["1", "0", "1", "0", "0"])
        self.assertNotIn("unsupported_exit", record(text)["stages"]["parsing"])
        self.assertIn(
            self.GIVEN.format(command=self.EXIT.format(status=3))
            + self.MEANING
            + " 0 of 1 test passed (0.0%).",
            text,
        )
        self.assertNotIn("counts as unsupported", text)

    def test_a_value_that_is_not_an_exit_status_is_refused(self):
        for value in ("0", "256", "-1", '"3"', "3.0", "true"):
            with self.subTest(value=value):
                stderr = self.refused(
                    'schema = 1\n\n[[conformance]]\nstage = "parsing"\nrun = "true"\n'
                    f"unsupported_exit = {value}\n"
                )
                self.assertIn("[[conformance]] 'parsing' in status.toml: unsupported_exit", stderr)


class ConfigTest(StatusCase):
    def refused(self, text):
        self.config.write_text(text, encoding="utf-8")
        result = self.write()
        self.assertEqual(result.returncode, 3, result.stderr)
        return result.stderr

    def test_a_stage_the_suite_does_not_have_is_refused(self):
        self.assertIn("'layout'", self.refused('schema = 1\n\n[[conformance]]\nstage = "layout"\nrun = "true"\n'))

    def test_a_stage_listed_twice_is_refused(self):
        stderr = self.refused(
            'schema = 1\n\n[[conformance]]\nstage = "parsing"\nrun = "true"\n\n[[conformance]]\nstage = "parsing"\nrun = "false"\n'
        )
        self.assertIn("twice", stderr)

    def test_a_target_without_a_command_is_refused(self):
        self.assertIn("run", self.refused('schema = 1\n\n[[conformance]]\nstage = "parsing"\n'))

    def test_an_unknown_placeholder_is_refused(self):
        stderr = self.refused('schema = 1\n\n[[conformance]]\nstage = "parsing"\nrun = "iapyx {everything}"\n')
        self.assertIn("{everything}", stderr)

    def test_an_unknown_key_is_refused(self):
        stderr = self.refused('schema = 1\n\n[[conformance]]\nstage = "parsing"\nrun = "true"\nflag = "x"\n')
        self.assertIn("flag", stderr)

    def test_a_verilog_bench_with_one_command_is_refused(self):
        self.refused('schema = 1\n\n[corpus.verilog]\nbuild = "iapyx {sources}"\n')

    def test_an_unknown_bench_is_refused(self):
        self.refused('schema = 1\n\n[corpus.cocotb]\nrun = "iapyx"\n')

    def test_a_malformed_table_is_refused(self):
        self.refused("schema = [\n")

    def test_another_config_can_be_named(self):
        other = write_config(self.tmp / "other.toml", [])
        result = self.status("--out", self.out, "--config", other)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(record(self.written())["stages"]["preprocessing"], {"command": None, "selected": 3})

    def test_a_report_without_a_record_is_refused(self):
        self.out.write_text("# Status\n\nhand-written\n", encoding="utf-8")
        result = self.write()
        self.assertEqual(result.returncode, 3)
        self.assertIn("record", result.stderr)

    def test_a_record_of_another_format_is_refused(self):
        self.write()
        self.out.write_text(self.written().replace('"format": 1', '"format": 2'), encoding="utf-8")
        result = self.write()
        self.assertEqual(result.returncode, 3)
        self.assertIn("format 2", result.stderr)

    def test_a_command_that_cannot_be_run_is_an_environment_error(self):
        write_config(self.config, [{"stage": "preprocessing", "run": "/nowhere/iapyx {file}"}])
        result = self.write()
        self.assertEqual(result.returncode, 5)
        self.assertIn("/nowhere/iapyx", result.stderr)


class CorpusTest(StatusCase):
    def setUp(self):
        super().setUp()
        self.icarus, self.verilator = pins()

    def header(self):
        return DESIGNS.format(icarus=self.icarus, verilator=self.verilator)

    def entries(self, *names):
        """A manifest of the named designs: `tiny` completes under both
        references, `tiny-fail` fails under Verilator, `tiny-cocotb` is a
        cocotb bench and `tiny-nofinish` is built to end without `$finish`."""
        special = {
            "tiny-fail": {"ci": False, "verilator": {"status": "fails", "reason": "a warning"}},
            "tiny-cocotb": {"testbench": "cocotb", "test_module": "test_module", "sources": ["rtl/tiny.v"]},
        }
        return self.designs(*(design(name, **special.get(name, {})) for name in names))

    def test_without_a_command_no_design_is_run_and_none_is_fetched(self):
        self.entries("tiny", "tiny-fail", "tiny-cocotb")
        result = self.write()
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.written()
        self.assertEqual(
            table(text, self.header()),
            [
                ["tiny", "Verilog", "not run: no command for a Verilog testbench", "—", "completes", "completes"],
                ["tiny-fail", "Verilog", "not run: no command for a Verilog testbench", "—", "completes", "fails"],
                ["tiny-cocotb", "cocotb", "not run: no command for a cocotb bench", "—", "completes", "completes"],
            ],
        )
        table_ = summary(text)
        self.assertEqual(table_["Corpus: designs completing under iapyx"], ["0 of 3", "—"])
        self.assertEqual(table_[f"Corpus: under {self.icarus}"], ["3 of 3", "reference"])
        self.assertFalse((self.tmp / "corpus-home" / "designs").exists())

    def test_with_a_command_each_verilog_design_is_built_and_run(self):
        write_config(self.config, [], corpus=self.simulator)
        self.entries("tiny", "tiny-fail", "tiny-nofinish", "tiny-cocotb")
        result = self.write()
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.written()
        found = rows(text, self.header())
        self.assertEqual(found["tiny"], ["Verilog", "completes", "—", "completes", "completes"])
        self.assertEqual(found["tiny-fail"], ["Verilog", "fails: build exit 3", "—", "completes", "fails"])
        self.assertEqual(found["tiny-nofinish"], ["Verilog", "fails: ended without `$finish`", "—", "completes", "completes"])
        self.assertEqual(found["tiny-cocotb"], ["cocotb", "not run: no command for a cocotb bench", "—", "completes", "completes"])
        self.assertEqual(summary(text)["Corpus: designs completing under iapyx"], ["1 of 4", "—"])
        self.assertTrue((self.tmp / "corpus-home" / "designs" / "tiny").is_dir())
        designs = record(text)["designs"]
        self.assertEqual(
            designs["tiny-fail"],
            {"testbench": "verilog", "iapyx": "fails", "reason": "build exit 3", "icarus": "completes", "verilator": "fails"},
        )
        self.assertEqual(
            designs["tiny"],
            {"testbench": "verilog", "iapyx": "completes", "icarus": "completes", "verilator": "completes"},
        )

    def test_a_design_that_starts_to_complete_is_the_change(self):
        self.entries("tiny")
        self.write()
        first = self.tmp / "first.md"
        first.write_text(self.written(), encoding="utf-8")
        write_config(self.config, [], corpus=self.simulator)
        self.out.unlink()
        result = self.status("--out", self.out, "--previous", first)
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.written()
        self.assertEqual(rows(text, self.header())["tiny"][1:3], ["completes", "not run → completes"])
        self.assertEqual(summary(text)["Corpus: designs completing under iapyx"], ["1 of 1", "+1 complete"])

    def test_a_corpus_command_can_ask_for_the_top_module_and_the_name(self):
        config = self.config
        config.write_text(
            'schema = 1\n\n[corpus.verilog]\n'
            f'build = "{self.simulator} -o {{work}}/a.out -s {{top}} -N {{name}} {{sources}}"\n'
            'run = "{work}/a.out"\n',
            encoding="utf-8",
        )
        self.entries("tiny")
        result = self.write()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_corpus_placeholder_with_no_value_is_refused_when_the_config_is_read(self):
        for name in ("file", "tool_flags"):
            with self.subTest(name=name):
                self.config.write_text(
                    'schema = 1\n\n[corpus.verilog]\n'
                    f'build = "{self.simulator} -o {{work}}/a.out {{{name}}}"\n'
                    'run = "{work}/a.out"\n',
                    encoding="utf-8",
                )
                self.entries("tiny")
                result = self.write()
                self.assertEqual(result.returncode, 3)
                self.assertIn(f"{{{name}}} has no value here", result.stderr)

    def test_a_verilog_command_that_cannot_be_run_is_an_environment_error(self):
        write_config(self.config, [], corpus=self.tmp / "bin" / "nowhere")
        self.entries("tiny")
        result = self.write()
        self.assertEqual(result.returncode, 5)
        self.assertIn("nowhere", result.stderr)


class DocumentationTest(unittest.TestCase):
    def test_the_readme_documents_the_commands_and_the_publish_step(self):
        text = (REPO / "tools" / "status" / "README.md").read_text(encoding="utf-8")
        for word in ("status.toml", "docs/status.md", "{target}", "STATUS_TOKEN", "loom:review-requested", "unchanged"):
            with self.subTest(word=word):
                self.assertIn(word, text)

    def test_the_readme_links_resolve(self):
        base = REPO / "tools" / "status"
        for target in re.findall(r"\]\(([^)#]+)(?:#[^)]*)?\)", (base / "README.md").read_text(encoding="utf-8")):
            if "://" in target:
                continue
            with self.subTest(target=target):
                self.assertTrue((base / target).exists(), target)

    def test_the_report_links_resolve(self):
        base = REPO / "docs"
        for target in re.findall(r"\]\(([^)#]+)(?:#[^)]*)?\)", (base / "status.md").read_text(encoding="utf-8")):
            if "://" in target:
                continue
            with self.subTest(target=target):
                self.assertTrue((base / target).exists(), target)

    def test_the_committed_report_is_the_pinned_measurement(self):
        data = record((REPO / "docs" / "status.md").read_text(encoding="utf-8"))
        suite = tomllib.loads((REPO / "tools" / "conformance" / "suite.toml").read_text(encoding="utf-8"))
        self.assertEqual(data["suite"]["revision"], suite["sv-tests"]["revision"])
        self.assertEqual(data["references"], dict(zip(("icarus", "verilator"), pins(), strict=True)))

    def test_ci_tests_the_tool_and_main_regenerates_the_report(self):
        oracles = (REPO / ".github" / "workflows" / "oracles.yml").read_text(encoding="utf-8")
        self.assertIn("python3 -m unittest discover -s tools/status/tests", oracles)
        status = (REPO / ".github" / "workflows" / "status.yml").read_text(encoding="utf-8")
        self.assertIn("cargo build --workspace", status)
        self.assertIn("tools/status/status", status)


if __name__ == "__main__":
    unittest.main()
