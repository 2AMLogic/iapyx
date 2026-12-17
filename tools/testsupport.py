"""Support that the tools' tests share: the corpus fixture, and the loader.

The tool scripts sit where the import system cannot reach them, with no `.py`
suffix or under a directory whose name has a dash, so a test that needs one,
or a module the tests share, loads it by path. The loader is the one the tools
themselves use, `load_module` of tools/module_loader.py, on hand here beside
`load_fixture`, which loads tools/corpus_fixture.py that way. A test reaches
this module by putting tools/ on `sys.path` first, since unittest's discovery
puts only the directory it starts from there. Standard library only.
"""

from pathlib import Path

from module_loader import load_module

TOOLS = Path(__file__).resolve().parent


def load_fixture():
    """tools/corpus_fixture.py, loaded as a module: the corpus fixtures the
    tools' tests share."""
    return load_module("corpus_fixture", TOOLS / "corpus_fixture.py")
