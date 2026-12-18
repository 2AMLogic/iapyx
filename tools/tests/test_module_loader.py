"""tools/module_loader.py, the by-path loader the tools share: a script comes
back as a module under the name it is given, every tool that loads another by
path takes the loader from here and leaves the import path as it found it, and
no project Python source under tools/ makes a module from a spec on its own."""

import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent

sys.path.insert(0, str(TOOLS))

import testsupport  # noqa: E402
from module_loader import load_module  # noqa: E402

SCRIPTS = {
    "oracle": TOOLS / "oracle" / "oracle",
    "corpus": TOOLS / "corpus" / "corpus",
    "conformance": TOOLS / "conformance" / "conformance",
    "bench": TOOLS / "bench" / "bench",
    "cocotb_profile": TOOLS / "cocotb-profile" / "cocotb_profile.py",
    "cocotb_run": TOOLS / "corpus" / "cocotb_run.py",
}
NEEDS_TOMLLIB = "tools/corpus/corpus and tools/bench/bench import tomllib (Python 3.11)"


def python_sources(root):
    """Find modules and extensionless scripts outside virtual environments."""
    for directory, subdirs, files in os.walk(root):
        if "pyvenv.cfg" in files:
            subdirs.clear()
            continue
        if "__pycache__" in subdirs:
            subdirs.remove("__pycache__")
        for name in files:
            path = Path(directory) / name
            if path.suffix in ("", ".py") and not path.is_symlink() and path.is_file():
                yield path


class LoadModuleTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="iapyx-module-loader-test-"))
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


class CallersTest(unittest.TestCase):
    @unittest.skipIf(sys.version_info < (3, 11), NEEDS_TOMLLIB)
    def test_every_tool_that_loads_by_path_takes_the_loader_from_here(self):
        for name, script in SCRIPTS.items():
            with self.subTest(script=str(script.relative_to(TOOLS))):
                self.assertIs(load_module(name, script).load_module, load_module)

    @unittest.skipIf(sys.version_info < (3, 11), NEEDS_TOMLLIB)
    def test_a_tool_borrows_the_import_path_and_gives_it_back(self):
        before = list(sys.path)
        for name, script in SCRIPTS.items():
            load_module(name, script)
        self.assertEqual(sys.path, before)

    def test_the_tests_take_the_loader_from_here(self):
        self.assertIs(testsupport.load_module, load_module)


class WrittenOnceTest(unittest.TestCase):
    def test_scan_includes_commands_and_skips_nested_virtual_environments(self):
        with tempfile.TemporaryDirectory() as tmp:
            tool = Path(tmp) / "corpus"
            env = tool / "local-python"
            (env / "lib").mkdir(parents=True)
            (env / "pyvenv.cfg").touch()
            (env / "lib" / "vendored.py").touch()
            command = tool / "corpus"
            command.touch()
            self.assertEqual(list(python_sources(Path(tmp))), [command])

    def test_a_module_is_loaded_by_path_in_one_place_under_tools(self):
        found = [
            str(path.relative_to(TOOLS))
            for path in python_sources(TOOLS)
            if path != Path(__file__).resolve()
            and "module_from_spec" in path.read_text(encoding="utf-8", errors="replace")
        ]
        self.assertEqual(found, ["module_loader.py"])


if __name__ == "__main__":
    unittest.main()
