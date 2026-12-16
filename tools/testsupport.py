"""Support that the tools' tests share: loading a script as a module.

The tool scripts sit where the import system cannot reach them, with no `.py`
suffix or under a directory whose name has a dash, so a test that needs one,
or a module the tests share, loads it by path. That is written here, once:
`load_module` runs the source at a path as a module under the name it is
given, and `load_fixture` loads tools/corpus_fixture.py that way. A test
reaches this module by putting tools/ on `sys.path` first, since unittest's
discovery puts only the directory it starts from there. Standard library only.
"""

import importlib.machinery
import importlib.util
from pathlib import Path

TOOLS = Path(__file__).resolve().parent


def load_module(name, path):
    """The Python source at `path`, run as a module called `name`.

    Every call makes a module of its own and registers it nowhere, so two
    tests that load the same script never share one module."""
    loader = importlib.machinery.SourceFileLoader(name, str(path))
    spec = importlib.util.spec_from_loader(name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


def load_fixture():
    """tools/corpus_fixture.py, loaded as a module: the corpus fixtures the
    tools' tests share."""
    return load_module("corpus_fixture", TOOLS / "corpus_fixture.py")
