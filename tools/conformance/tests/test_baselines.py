import json
import re
import subprocess
import unittest

from support import REPO, load_conformance

OUTCOMES = ("pass", "fail", "unsupported", "timeout")
SELECTION = {
    "types": ["simulation"],
    "tags": [],
    "chapters": [],
    "match": None,
    "shard": None,
}
VENDORED = (".loom/", ".claude/", ".codex/", ".agents/")
# First-party SystemVerilog: the workbench presets (see README, Licence boundary).
FIRST_PARTY_SV = ("site/presets/",)


def baselines():
    return sorted((load_conformance().HERE / "baselines").glob("*.json"))


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


class BaselineTest(unittest.TestCase):
    def test_both_references_have_a_baseline(self):
        self.assertEqual([p.stem for p in baselines()], ["iverilog", "verilator"])

    def test_each_baseline_measures_the_pinned_suite_with_a_named_simulator(self):
        conformance = load_conformance()
        pin = conformance.load_pin(
            (conformance.HERE / "suite.toml").read_text(encoding="utf-8")
        )
        for path in baselines():
            doc = load(path)
            with self.subTest(baseline=path.name):
                self.assertEqual(doc["format"], conformance.FORMAT)
                self.assertEqual(doc["kind"], "iapyx-conformance-summary")
                self.assertEqual(
                    doc["suite"],
                    {
                        "name": "sv-tests",
                        "revision": pin["revision"],
                        "sha256": pin["sha256"],
                        "licence": pin["licence"],
                    },
                )
                self.assertEqual(doc["simulator"]["name"], path.stem)
                self.assertTrue(
                    doc["simulator"]["version"], "the reference version is recorded"
                )
                self.assertEqual(doc["selection"], SELECTION)
                self.assertEqual(
                    doc["command"][:3],
                    ["tools/conformance/conformance", "run", "--simulator"],
                )
                self.assertEqual(doc["command"][3], path.stem)

    def test_both_baselines_cover_the_same_tests(self):
        first, second = ([t["path"] for t in load(p)["tests"]] for p in baselines())
        self.assertEqual(first, second)
        self.assertGreater(len(first), 200)

    def test_each_baseline_adds_up(self):
        for path in baselines():
            doc = load(path)
            with self.subTest(baseline=path.name):
                tests = doc["tests"]
                self.assertEqual(len(tests), doc["counts"]["selected"])
                self.assertEqual(
                    [t["path"] for t in tests], sorted(t["path"] for t in tests)
                )
                outcomes = {o: sum(t["outcome"] == o for t in tests) for o in OUTCOMES}
                self.assertEqual(outcomes, doc["outcomes"])
                self.assertEqual(sum(outcomes.values()), len(tests))
                for group in doc["chapters"] + doc["clauses"]:
                    self.assertEqual(sum(group[o] for o in OUTCOMES), group["tests"])
                    self.assertEqual(
                        group["pass_rate"],
                        round(100 * group["pass"] / group["tests"], 1),
                    )
                for o in OUTCOMES:
                    self.assertEqual(sum(c[o] for c in doc["chapters"]), outcomes[o])
                    self.assertEqual(sum(c[o] for c in doc["clauses"]), outcomes[o])
                for test in tests:
                    self.assertIn(test["outcome"], OUTCOMES)
                    self.assertRegex(test["clause"], r"^\d+(\.\d+)*$")


class TreeTest(unittest.TestCase):
    def tracked():
        out = subprocess.run(
            ["git", "ls-files", "-z"], cwd=str(REPO), check=True, capture_output=True
        ).stdout
        return [
            p
            for p in out.decode("utf-8").split("\0")
            if p and not p.startswith(VENDORED)
        ]

    def test_no_file_of_a_test_suite_is_in_the_tree(self):
        paths = TreeTest.tracked()
        self.assertTrue(paths, "git ls-files listed nothing")
        for path in paths:
            with self.subTest(path=path):
                if not path.startswith(FIRST_PARTY_SV):
                    self.assertNotIn(path.rsplit(".", 1)[-1], ("sv", "svh"), path)
                self.assertIsNone(re.search(r"(^|/)chapter-\d+/", path), path)

    def test_the_tool_holds_no_test_file_even_untracked(self):
        for path in load_conformance().HERE.rglob("*"):
            if path.is_file() and "__pycache__" not in path.parts:
                self.assertNotIn(
                    path.suffix, (".sv", ".svh", ".v", ".vh", ".vvp"), path
                )


class DocumentationTest(unittest.TestCase):
    def test_the_readme_documents_every_command_outcome_and_file(self):
        text = (load_conformance().HERE / "README.md").read_text(encoding="utf-8")
        for word in (
            "pin",
            "fetch",
            "path",
            "list",
            "run",
            "summarize",
            *OUTCOMES,
            "suite.toml",
            "baselines/",
            "--build",
            "--run",
            "--shard",
        ):
            with self.subTest(word=word):
                self.assertIn(word, text)

    def test_the_readme_links_resolve(self):
        base = load_conformance().HERE
        text = (base / "README.md").read_text(encoding="utf-8")
        for target in re.findall(r"\]\(([^)#]+)(?:#[^)]*)?\)", text):
            if "://" in target:
                continue
            with self.subTest(target=target):
                self.assertTrue((base / target).exists(), target)


class WorkflowTest(unittest.TestCase):
    @staticmethod
    def workflow():
        return (REPO / ".github" / "workflows" / "oracles.yml").read_text(
            encoding="utf-8"
        )

    @staticmethod
    def steps(text, job):
        lines = text.splitlines(keepends=True)
        header = next(i for i, line in enumerate(lines) if line.strip() == f"{job}:")
        items = [i for i, line in enumerate(lines) if line.lstrip().startswith("- ")]
        first = next(i for i in items if i > header)
        indent = len(lines[first]) - len(lines[first].lstrip())
        steps = []
        for line in lines[first:]:
            if line.strip() and len(line) - len(line.lstrip()) < indent:
                break
            if line.startswith(" " * indent + "- "):
                steps.append("")
            steps[-1] += line
        return steps

    def test_ci_tests_the_runner_and_runs_a_slice_through_both_references(self):
        text = WorkflowTest.workflow()
        self.assertIn("python3 -m unittest discover -s tools/conformance/tests", text)
        self.assertIn("tools/conformance/conformance fetch", text)
        self.assertIn("tools/conformance/conformance run --simulator iverilog", text)
        self.assertIn("tools/conformance/conformance run --simulator verilator", text)

    def test_ci_runs_the_syntax_conformance_test_against_the_pinned_suite(self):
        steps = WorkflowTest.steps(WorkflowTest.workflow(), "pinned-oracles")
        syntax = [
            step
            for step in steps
            if "cargo test -p iapyx-syntax --test conformance" in step
        ]
        self.assertTrue(syntax, "the job runs the syntax parser's conformance test")
        for step in syntax:
            self.assertIn('IAPYX_REQUIRE_ORACLES: "1"', step)

    def test_ci_runs_the_elaboration_conformance_test_against_the_pinned_suite(self):
        steps = WorkflowTest.steps(WorkflowTest.workflow(), "pinned-oracles")
        elaboration = [
            step
            for step in steps
            if "cargo test -p iapyx --test elaboration_conformance" in step
        ]
        self.assertTrue(elaboration, "the job runs elaboration's conformance test")
        for step in elaboration:
            self.assertIn(
                "Run elaboration's conformance test against the pinned suite", step
            )
            self.assertIn('IAPYX_REQUIRE_ORACLES: "1"', step)
            self.assertIn(
                "tools/conformance/conformance fetch",
                "\n".join(steps[: steps.index(step)]),
                "the suite is fetched before it",
            )


if __name__ == "__main__":
    unittest.main()
