"""tools/testsupport.py, the loader the tools' tests share: a script comes back
as a module under the name it is given, the corpus fixture is one load of it,
and no test loads a script any other way."""

import shutil
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent

sys.path.insert(0, str(TOOLS))

from testsupport import load_fixture, load_module  # noqa: E402


class LoadModuleTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="iapyx-testsupport-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.script = self.tmp / "script"
        self.script.write_text(
            "VALUE = 1\n\n\ndef double(x):\n    return 2 * x\n", encoding="utf-8"
        )

    def test_the_source_runs_as_a_module_under_the_name_it_is_given(self):
        module = load_module("loaded_script", self.script)
        self.assertEqual(module.__name__, "loaded_script")
        self.assertEqual(module.__file__, str(self.script))
        self.assertEqual((module.VALUE, module.double(21)), (1, 42))

    def test_every_load_is_a_module_of_its_own_registered_nowhere(self):
        first = load_module("loaded_script", self.script)
        second = load_module("loaded_script", self.script)
        self.assertIsNot(first, second)
        self.assertNotIn("loaded_script", sys.modules)


class LoadFixtureTest(unittest.TestCase):
    def test_the_corpus_fixture_is_the_module_the_tools_tests_share(self):
        fixture = load_fixture()
        self.assertEqual(fixture.__name__, "corpus_fixture")
        self.assertEqual(Path(fixture.__file__), TOOLS / "corpus_fixture.py")
        for name in ("MEASUREMENT", "archive", "design", "manifest", "fake_simulators"):
            self.assertIn(name, vars(fixture))


class WrittenOnceTest(unittest.TestCase):
    def test_a_script_is_loaded_by_path_in_one_place_among_the_tests(self):
        found = [
            str(path.relative_to(TOOLS))
            for path in sorted(TOOLS.rglob("*.py"))
            if path != Path(__file__).resolve()
            and (path.parent == TOOLS or path.parent.name == "tests")
            and "exec_module" in path.read_text(encoding="utf-8")
        ]
        self.assertEqual(found, ["testsupport.py"])


if __name__ == "__main__":
    unittest.main()
