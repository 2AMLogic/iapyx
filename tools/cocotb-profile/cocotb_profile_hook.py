# SPDX-License-Identifier: MIT
"""The Python half of the profiler, loaded into the simulator's own interpreter.

`cocotb_profile.py install` writes a `.pth` file into the virtual environment
that imports this module when the interpreter starts. It then arranges for two
things to be wrapped as soon as their modules are imported: the entry point
the GPI library calls first, `pygpi.entry.load_entry`, which runs the whole
regression inside the simulator's start-of-simulation callback, and the
callback registrars of `cocotb.simulator`, so that every function the GPI
layer is later given to call is wrapped before it is registered. Each call of
such a function is one crossing into Python, and the time inside it, less the
entries nested in it, is Python's.

The totals live in the C library (`profile_shim.c`), which this module calls
through ctypes: the library attributes the VPI calls made while Python is
running a callback to Python rather than to cocotb's C++ layers. Nothing
happens unless `IAPYX_PROFILE_LIB` names that library, so the same environment
runs benches unprofiled when the variable is unset.
"""

import ctypes
import importlib.abc
import importlib.util
import os
import sys

ENTRY = "pygpi.entry"
TARGET = "cocotb.simulator"
# Each registrar of cocotb.simulator and the position of the function it is
# given: the arguments are positional-only.
REGISTRARS = {
    "register_timed_callback": 1,
    "register_value_change_callback": 1,
    "register_readonly_callback": 0,
    "register_rwsynch_callback": 0,
    "register_nextstep_callback": 0,
    "set_sim_event_callback": 0,
}


def _counting(function, enter, leave):
    def counted(*args, **kwargs):
        enter()
        try:
            return function(*args, **kwargs)
        finally:
            leave()

    return counted


def _library():
    path = os.environ.get("IAPYX_PROFILE_LIB")
    if not path:
        return None
    try:
        library = ctypes.CDLL(path)
    except OSError:
        return None
    for name in ("xprof_python_enter", "xprof_python_exit"):
        getattr(library, name).argtypes = []
        getattr(library, name).restype = None
    return library


def _wrap_entry(module):
    library = _library()
    if library is not None:
        module.load_entry = _counting(module.load_entry, library.xprof_python_enter, library.xprof_python_exit)


def _wrap_registrars(module):
    library = _library()
    if library is None:
        return
    enter, leave = library.xprof_python_enter, library.xprof_python_exit
    for name, index in REGISTRARS.items():
        registrar = getattr(module, name)

        def wrapping(*args, _registrar=registrar, _index=index):
            counted = _counting(args[_index], enter, leave)
            return _registrar(*args[:_index], counted, *args[_index + 1 :])

        setattr(module, name, wrapping)


WRAPPERS = {ENTRY: _wrap_entry, TARGET: _wrap_registrars}


class _Finder(importlib.abc.MetaPathFinder):
    """Imports a module of `WRAPPERS` and wraps it before anything uses it."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname not in WRAPPERS:
            return None
        sys.meta_path.remove(self)
        try:
            spec = importlib.util.find_spec(fullname)
        finally:
            sys.meta_path.insert(0, self)
        if spec is None or spec.loader is None:
            return None
        exec_module = spec.loader.exec_module
        wrap = WRAPPERS[fullname]

        def run(module):
            exec_module(module)
            wrap(module)

        spec.loader.exec_module = run
        return spec


def install():
    if not any(isinstance(finder, _Finder) for finder in sys.meta_path):
        sys.meta_path.insert(0, _Finder())


# The .pth file imports this module; the finder is only worth installing in
# a process that is running a profiled bench.
if os.environ.get("IAPYX_PROFILE_LIB"):
    install()
