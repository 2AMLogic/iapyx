"""tools/testsupport.py, the support the tools' tests share: the corpus
fixture is the module the tests share, loaded by the shared loader."""

import sys
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent

sys.path.insert(0, str(TOOLS))

from testsupport import load_fixture  # noqa: E402


class LoadFixtureTest(unittest.TestCase):
    def test_the_corpus_fixture_is_the_module_the_tools_tests_share(self):
        fixture = load_fixture()
        self.assertEqual(fixture.__name__, "corpus_fixture")
        self.assertEqual(Path(fixture.__file__), TOOLS / "corpus_fixture.py")
        for name in ("MEASUREMENT", "archive", "design", "manifest", "fake_simulators"):
            self.assertIn(name, vars(fixture))


if __name__ == "__main__":
    unittest.main()
