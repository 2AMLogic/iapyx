"""A design's committed files must be what its gen.py writes.

corpus/designs/<design>/gen.py writes the design's files into its own
directory, and the corpus pins them like any other vendored design: no
archive is fetched for them and no digest covers them. A hand edit of a
committed file, or a change to gen.py whose output was never regenerated,
would go unnoticed, so every generator is run from a copy in a temporary
directory and what it writes is compared byte for byte with the committed
file of the same name.
"""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from support import REPO

DESIGNS = REPO / "corpus" / "designs"
GENERATORS = sorted(DESIGNS.glob("*/gen.py"))


def drift(generator, directory):
    """The files committed beside `generator` that are not what it writes, as
    messages that each name a file: a copy of the generator is run in the
    empty `directory`. AssertionError when the generator itself is broken.

    A copy, not a link: a generator writes beside its own __file__, resolved,
    so a link would write over the committed files.
    """
    copy = directory / generator.name
    shutil.copy(generator, copy)
    run = subprocess.run([sys.executable, copy.name], cwd=directory, capture_output=True, text=True)
    if run.returncode != 0:
        problem = f"{generator} exited with status {run.returncode}"
        raise AssertionError(f"{problem}:\n{run.stderr.strip()}" if run.stderr.strip() else problem)
    written = {
        path.relative_to(directory): path.read_bytes()
        for path in sorted(directory.rglob("*"))
        if path.is_file() and path != copy
    }
    if not written:
        raise AssertionError(f"{generator} wrote nothing")
    problems = []
    for name, data in written.items():
        committed = generator.parent / name
        if not committed.is_file():
            problems.append(f"{committed} is written by gen.py but not committed")
        elif committed.read_bytes() != data:
            problems.append(f"{committed} differs from what gen.py writes")
    return problems


class GeneratedDesigns(unittest.TestCase):
    def test_the_committed_files_are_what_gen_py_writes(self):
        names = [generator.parent.name for generator in GENERATORS]
        self.assertIn("gate-bank", names, "no gen.py found under corpus/designs for gate-bank")
        for generator in GENERATORS:
            with self.subTest(design=generator.parent.name):
                with tempfile.TemporaryDirectory() as tmp:
                    problems = drift(generator, Path(tmp))
                if problems:
                    remedy = f"run {generator.relative_to(REPO)} and commit what it writes"
                    self.fail("\n".join([*problems, remedy]))


FAKE_GENERATOR = """from pathlib import Path
Path(__file__).resolve().parent.joinpath("tiny.v").write_text("x\\n")
"""


class ADriftedGenerator(unittest.TestCase):
    """The check on a generator and committed files built in a temporary directory."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.design = Path(self._tmp.name) / "designs" / "tiny"
        self.design.mkdir(parents=True)
        self.generator = self.design / "gen.py"
        self.generator.write_text(FAKE_GENERATOR, encoding="utf-8")
        self.tiny = self.design / "tiny.v"

    def problems(self):
        with tempfile.TemporaryDirectory() as tmp:
            return drift(self.generator, Path(tmp))

    def test_a_committed_file_that_matches_is_no_problem(self):
        self.tiny.write_text("x\n", encoding="utf-8")
        self.assertEqual(self.problems(), [])

    def test_a_committed_file_that_differs_is_named_and_left_alone(self):
        self.tiny.write_text("y\n", encoding="utf-8")
        self.assertEqual(self.problems(), [f"{self.tiny} differs from what gen.py writes"])
        self.assertEqual(self.tiny.read_text(encoding="utf-8"), "y\n")

    def test_a_written_file_that_is_not_committed_is_named(self):
        self.assertEqual(self.problems(), [f"{self.tiny} is written by gen.py but not committed"])

    def test_a_broken_generator_is_named_with_its_error(self):
        for source, message in (
            ('raise SystemExit("boom")\n', f"{self.generator} exited with status 1:\nboom"),
            ("\n", f"{self.generator} wrote nothing"),
        ):
            with self.subTest(source=source):
                self.generator.write_text(source, encoding="utf-8")
                with self.assertRaises(AssertionError) as caught:
                    self.problems()
                self.assertEqual(str(caught.exception), message)


if __name__ == "__main__":
    unittest.main()
