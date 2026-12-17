"""Loading a tool script as a module, by path.

The tool scripts sit where the import system cannot reach them: with no `.py`
suffix, or under a directory whose name has a dash. A tool that needs another
one, and every test suite, reaches it through `load_module` here, once. A
script run on its own cannot import this module either, so it puts tools/ on
`sys.path` for the import and takes it off again. Standard library only,
Python 3.8 or newer.
"""

import importlib.machinery
import importlib.util


def load_module(name, path):
    """The Python source at `path`, run as a module called `name`.

    Every call makes a module of its own and registers it nowhere, so two
    callers that load the same script never share one module."""
    loader = importlib.machinery.SourceFileLoader(name, str(path))
    spec = importlib.util.spec_from_loader(name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module
