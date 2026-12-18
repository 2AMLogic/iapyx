"""The cocotb build call that the corpus runner and the profiler share.

tools/corpus/cocotb_run.py and tools/cocotb-profile/cocotb_profile.py each
build the cocotb benches of the design corpus with `cocotb_tools.runner`,
from a recipe that names the sources, the include paths, the defines, the
parameters, the simulator's own build arguments and the top module. A
profiled bench is meant to be the bench the corpus runs, so both take the
translation of a recipe into one call of the runner's `build` from here, and
a change to what a recipe field means is made once. The caller names the
build directory, the rebuild policy and the wave setting, and may add
sources and build arguments: the corpus comparison adds the Icarus dump root
it writes and the argument that makes it an extra top. Verilator is given
`--timing` when the recipe's build arguments lack it. Both also take the
totals of a run's results.xml from here (`counts`), and a change to how
cocotb's results are read is made once. Standard library only, Python 3.8 or
newer; the call itself runs under the Python that has cocotb.
"""

import xml.etree.ElementTree as ElementTree
from pathlib import Path

BUILD_LOG = "build.log"
TIMING = "--timing"


def prepare(runner, recipe, build_dir, always, waves, sources=(), build_args=()):
    """Translate `recipe` into a call of `runner.build` and return it, not yet made.

    A caller that times the build prepares first and times the returned call
    alone: the sources and build arguments are prepared here, and the
    includes and the other keywords when the call is made. `always` is the runner's rebuild policy and `waves` its wave
    setting. `sources` and `build_args` follow the recipe's own. The log of
    the build is `BUILD_LOG` in `build_dir`.
    """
    args = list(recipe["build_args"])
    if recipe["sim"] == "verilator" and TIMING not in args:
        args.append(TIMING)
    all_sources = [Path(s) for s in (*recipe["sources"], *sources)]
    all_args = [*args, *build_args]

    def make():
        # The includes and the other keywords are read here, inside the
        # caller's timer and handler, as the inline call read them.
        return runner.build(
            sources=all_sources,
            includes=[Path(i) for i in recipe["includes"]],
            defines=recipe["defines"],
            parameters=recipe["parameters"],
            build_args=all_args,
            hdl_toplevel=recipe["top"],
            build_dir=build_dir,
            always=always,
            waves=waves,
            log_file=build_dir / BUILD_LOG,
        )

    return make


def build(runner, recipe, build_dir, always, waves, sources=(), build_args=()):
    """Build the design of `recipe` with `runner` in `build_dir`; see `prepare`."""
    prepare(runner, recipe, build_dir, always, waves, sources, build_args)()


def counts(results):
    """The `tests`, `failures` and `errors` of the `testsuite` in `results`.

    `results` is the `results.xml` a run leaves behind. Its root is the
    `testsuite` itself or holds one. A file that is missing, unreadable or
    malformed, or that holds no `testsuite`, gives `{}`.
    """
    try:
        root = ElementTree.parse(results).getroot()
    except (OSError, ElementTree.ParseError):
        return {}
    suite = root if root.tag == "testsuite" else root.find("testsuite")
    if suite is None:
        return {}
    return {key: int(suite.get(key, "0")) for key in ("tests", "failures", "errors")}
