#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Where cocotb benches spend their time, under the pinned references.

Runs the cocotb benches of the design corpus unchanged, with the profiler of
`profile_shim.c` installed between cocotb and the simulator, and records for
every run where the wall time went (the simulator kernel, the VPI calls cocotb
makes, the callbacks the simulator makes into cocotb's C++ layers, the Python
interpreter), how many crossings each direction took for every simulated
clock, and what waveform dumping adds. The results and their method are in
`docs/cocotb-profile.md`; `tests/test_profile.py` checks that document against
`data/`.

    cocotb_profile.py install <venv> <cocotb-source>       once per venv; it patches the venv
    cocotb_profile.py run --ci --sim icarus --python <venv>/bin/python --out DIR
    cocotb_profile.py report <result.json>...              the tables of the document

`run` reads the designs from corpus/manifest.toml through tools/corpus/corpus
and runs each the way tools/corpus/cocotb_run.py does: built and tested by
cocotb_tools.runner with the entry's recipe, never edited. Two subcommands
run under the venv's Python, one simulator process each: `build` compiles the
design once and `test` runs one sample with the profiler's variables set.
"""

import argparse
import importlib.machinery
import importlib.util
import json
import os
import shutil
import statistics
import subprocess
import sys
import time
import xml.etree.ElementTree as ElementTree
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CORPUS = ROOT / "tools" / "corpus" / "corpus"
MANIFEST = ROOT / "corpus" / "manifest.toml"
PATCH_UNDEF = ROOT / "tools" / "vpi-trace" / "patch_undef.py"
LIBRARY = "libvpi_profile.so"
SHIMS = ("icarus", "verilator")
CLASSES = ("kernel_ns", "calls_in_ns", "callbacks_out_ns", "python_ns")
SPLITS = (*CLASSES, "python_all_ns", "python_first_ns", "span_ns", "startup_ns", "teardown_ns", "calls_in", "callbacks_out", "into_python")
EXIT_RUN = 1
EXIT_USAGE = 2


def note(message):
    print(f"tools/cocotb-profile: {message}", file=sys.stderr)


def read_json(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def write_json(path, value):
    Path(path).write_text(json.dumps(value, indent=1, sort_keys=True) + "\n", encoding="utf-8")


def median(values):
    values = list(values)
    return statistics.median(values) if values else None


def cocotb_lib(python):
    """Where cocotb's libraries are, under the Python that runs the bench."""
    expression = "import cocotb, os; print(os.path.join(os.path.dirname(cocotb.__file__), 'libs', %r))"
    return Path(subprocess.run(
        [str(python), "-c", expression % LIBRARY],
        check=True, capture_output=True, text=True,
    ).stdout.strip())


def corpus_module():
    """tools/corpus/corpus as a module: the manifest, the fetch and the oracle paths."""
    loader = importlib.machinery.SourceFileLoader("iapyx_corpus", str(CORPUS))
    spec = importlib.util.spec_from_loader("iapyx_corpus", loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


# ------------------------------------------------------------------ samples


def classify(profile):
    """Split one run's simulation span into the four classes, in nanoseconds.

    The span runs from the first callback the simulator makes into cocotb to
    cocotb's last activity: cocotb starts its interpreter's work there, and
    the whole bench runs inside that callback. Every VPI routine is timed
    where cocotb calls it, every callback where the simulator calls cocotb,
    and every function the GPI layer calls in Python. Calls in are nested in
    callbacks, and Python in both, so each class takes the nested time off:
    the kernel is what is left when no cocotb code and no Python runs.
    """
    vpi, callbacks, python = profile["vpi"], profile["callbacks"], profile["python"]
    vpi_calls = sum(r["calls"] for r in vpi.values())
    vpi_in_callback = sum(r["in_callback_ns"] for r in vpi.values())
    vpi_in_python = sum(r["in_python_ns"] for r in vpi.values())
    callback_ns = sum(c["ns"] for c in callbacks.values())
    callback_calls = sum(c["calls"] for c in callbacks.values())
    started = bool(profile["first_callback"])
    return {
        "span_ns": profile["last_activity"] - profile["first_callback"] if started else 0,
        "startup_ns": profile["first_callback"] - profile["lib_load"] if started else 0,
        "teardown_ns": profile["lib_exit"] - profile["last_activity"] if started else 0,
        "kernel_ns": profile["last_activity"] - profile["first_callback"] - callback_ns if started else 0,
        "calls_in_ns": vpi_in_callback,
        "callbacks_out_ns": callback_ns - vpi_in_callback - (python["ns"] - vpi_in_python),
        "python_ns": python["ns"] - vpi_in_python,
        "python_all_ns": python["ns"],
        "python_first_ns": python["first_entry_ns"],
        "calls_in": vpi_calls,
        "callbacks_out": callback_calls,
        "into_python": python["entries"],
        "clocks": profile["sim"]["rising_edges"] or None,
    }


def counts(results):
    try:
        root = ElementTree.parse(results).getroot()
    except (OSError, ElementTree.ParseError):
        return {}
    suite = root if root.tag == "testsuite" else root.find("testsuite")
    if suite is None:
        return {}
    return {key: int(suite.get(key, "0")) for key in ("tests", "failures", "errors")}


def summary(entry):
    """The medians of one bench's samples: every class, count and rate the tables show."""
    samples = entry["samples"]
    if not samples:
        return None
    splits = [s["split"] for s in samples]
    out = {key: median(s[key] for s in splits) for key in SPLITS}
    out["wall_ns"] = median(s["wall_ns"] for s in samples)
    out["wall_min_ns"] = min(s["wall_ns"] for s in samples)
    out["wall_max_ns"] = max(s["wall_ns"] for s in samples)
    out["span_min_ns"] = min(s["span_ns"] for s in splits)
    out["span_max_ns"] = max(s["span_ns"] for s in splits)
    out["clocks"] = int(median(s["clocks"] or 0 for s in splits)) if any(s["clocks"] for s in splits) else None
    out["vpi"] = {
        routine: {
            "calls": sum(s["profile"]["vpi"][routine]["calls"] for s in samples) / len(samples),
            "ns": sum(s["profile"]["vpi"][routine]["ns"] for s in samples) / len(samples),
        }
        for routine in samples[0]["profile"]["vpi"]
    }
    profile = samples[0]["profile"]
    out["timers"] = profile["timers"]
    out["names"] = profile["names"]
    out["callbacks"] = {
        reason: {
            "calls": sum(s["profile"]["callbacks"][reason]["calls"] for s in samples) / len(samples),
            "ns": sum(s["profile"]["callbacks"][reason]["ns"] for s in samples) / len(samples),
            "into_python": sum(s["profile"]["callbacks"][reason]["into_python"] for s in samples) / len(samples),
        }
        for reason in samples[0]["profile"]["callbacks"]
    }
    return out


# ------------------------------------------------------ under the venv's Python


def load_recipe(path):
    recipe = read_json(path)
    sys.path[:0] = recipe["python_search"]
    import cocotb_tools.runner

    cocotb_tools.runner.MAX_PARALLEL_BUILD_JOBS = recipe["jobs"]
    return recipe, cocotb_tools.runner.get_runner(recipe["sim"])


def build_design(runner, recipe, always):
    build = Path.cwd()
    build_args = list(recipe["build_args"])
    if recipe["sim"] == "verilator" and "--timing" not in build_args:
        build_args.append("--timing")
    runner.build(
        sources=[Path(s) for s in recipe["sources"]],
        includes=[Path(i) for i in recipe["includes"]],
        defines=recipe["defines"],
        parameters=recipe["parameters"],
        build_args=build_args,
        hdl_toplevel=recipe["top"],
        build_dir=build,
        always=always,
        waves=recipe["waves"],
        log_file=build / "build.log",
    )


def cmd_build(args):
    recipe, runner = load_recipe(args.recipe)
    build_design(runner, recipe, always=True)
    return 0


def cmd_test(args):
    recipe, runner = load_recipe(args.recipe)
    build = Path.cwd()
    build_design(runner, recipe, always=False)
    sample = Path(args.sample).resolve()
    profile_path = sample.with_suffix(".profile.json")
    profile_path.unlink(missing_ok=True)
    extra_env = dict(recipe["extra_env"])
    if recipe["testcase"]:
        extra_env["COCOTB_TESTCASE"] = recipe["testcase"]
    extra_env["IAPYX_PROFILE_OUT"] = str(profile_path)
    extra_env["IAPYX_PROFILE_LIB"] = recipe["library"]
    extra_env["IAPYX_PROFILE_CLOCK"] = recipe["clock"]
    results = build / "results.xml"
    code = 0
    started = time.monotonic_ns()
    try:
        runner.test(
            test_module=recipe["test_module"],
            hdl_toplevel=recipe["top"],
            test_dir=build,
            build_dir=build,
            results_xml=results,
            extra_env=extra_env,
            log_file=build / "simulator.log",
            waves=recipe["waves"],
        )
    except Exception as err:
        code = getattr(err, "returncode", None) or 1
    ended = time.monotonic_ns()
    record = {
        "wall_ns": ended - started,
        "process_start_ns": started,
        "process_end_ns": ended,
        "code": code,
        **counts(results),
        "profile": read_json(profile_path) if profile_path.is_file() else None,
    }
    record["split"] = classify(record["profile"]) if record["profile"] else None
    write_json(sample, record)
    return 0


# ----------------------------------------------------------------- install


def replace(source, target):
    """Move `source` onto `target` by rename.

    A rename replaces the directory entry. Writing through `target` would
    write through every hardlink to it, and a venv's files are hardlinks into
    its installer's cache.
    """
    if target.exists():
        shutil.copymode(target, source)
    os.replace(source, target)


def cmd_install(args):
    venv, source = Path(args.venv).resolve(), Path(args.source).resolve()
    python = venv / "bin" / "python"
    if not (venv / "pyvenv.cfg").is_file() or not python.is_file():
        raise SystemExit(f"not a venv: {venv}")
    patchelf = venv / "bin" / "patchelf"
    if not patchelf.is_file():
        raise SystemExit(f"missing: {patchelf}; install patchelf into the venv")
    have = subprocess.run(
        [str(python), "-c", "import cocotb; print(cocotb.__version__)"],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    want = (source / "VERSION").read_text(encoding="utf-8").strip()
    if want != have:
        raise SystemExit(f"cocotb {have} is installed, {want} is in {source}")
    site = Path(subprocess.run(
        [str(python), "-c", "import sysconfig; print(sysconfig.get_paths()['purelib'])"],
        check=True, capture_output=True, text=True,
    ).stdout.strip())
    libs = cocotb_lib(python).parent
    work = venv / "cocotb-profile"
    work.mkdir(exist_ok=True)
    headers = source / "src" / "cocotb" / "_vendor" / "vpi"
    subprocess.run(
        ["cc", "-O2", "-shared", "-fPIC", "-o", str(work / LIBRARY),
         str(HERE / "profile_shim.c"), f"-I{headers}", "-ldl"],
        check=True,
    )
    replace(work / LIBRARY, libs / LIBRARY)
    for sim in SHIMS:
        shim = libs / f"libcocotbvpi_{sim}.so"
        original = libs / f"libcocotbvpi_{sim}.so.orig"
        if not original.is_file():
            shutil.copy2(shim, original)
        copy = work / shim.name
        shutil.copy2(original, copy)
        subprocess.run(
            [str(patchelf), "--add-needed", LIBRARY, "--set-rpath", "$ORIGIN", str(copy)],
            check=True,
        )
        subprocess.run([str(python), str(PATCH_UNDEF), str(copy), "x"], check=True)
        replace(copy, shim)
    (site / "cocotb-profile.pth").write_text(f"{HERE}\nimport cocotb_profile_hook\n", encoding="utf-8")
    print(f"installed the profiler into {venv} (cocotb {have}); the original shims are kept as .orig")
    return 0


# --------------------------------------------------------------------- run


def recipe(design, path, sim, jobs, waves, clock, library):
    return {
        "sim": sim,
        "sources": [str(path / s) for s in design["sources"]],
        "includes": [str(path / i) for i in design.get("includes", [])],
        "defines": design.get("defines", {}),
        "parameters": design.get("parameters", {}),
        "build_args": list(design.get("build_args", {}).get(sim, [])),
        "top": design["top"],
        "test_module": design["test_module"],
        "testcase": design.get("testcase", ""),
        "python_search": [str(path / p) for p in design.get("python_path", [])],
        "jobs": jobs,
        "extra_env": design.get("extra_env", {}),
        "waves": waves,
        "clock": clock,
        "library": str(library),
    }


def result_name(sim, waves):
    return f"{sim}{'-waves' if waves else ''}.json"


def cmd_run(args):
    corpus = corpus_module()
    manifest = Path(args.manifest or os.environ.get("IAPYX_CORPUS_MANIFEST") or MANIFEST)
    selected = corpus.select(corpus.load_manifest(manifest.read_text(encoding="utf-8")), args.designs)
    designs = [d for d in selected if d["testbench"] == "cocotb" and (d["ci"] or not args.ci)]
    skipped = [d["name"] for d in selected if d not in designs]
    if skipped:
        note(f"skipped: {', '.join(skipped)}")
    if not designs:
        return EXIT_USAGE
    python = Path(args.python or os.environ.get("IAPYX_CORPUS_PYTHON") or "python3").absolute()
    library = cocotb_lib(python)
    if not library.is_file():
        raise SystemExit(f"the profiler is not installed for {python}; run: cocotb_profile.py install")
    home = corpus.corpus_home()
    env = corpus.simulator_environment(corpus.oracle_paths())
    jobs = corpus.build_jobs()
    out = Path(args.out).resolve()
    variant = "waves" if args.waves else "plain"
    result_path = out / result_name(args.sim, args.waves)
    results = read_json(result_path) if result_path.is_file() else {"schema": 1, "sim": args.sim, "designs": {}}
    failed = []
    for design in designs:
        path = corpus.fetch_design(home, design)
        build = out / design["name"] / args.sim / variant
        build.mkdir(parents=True, exist_ok=True)
        recipe_path = build / "recipe.json"
        write_json(recipe_path, recipe(design, path, args.sim, jobs, args.waves, args.clock, library))
        common = [str(python), str(Path(__file__).resolve())]
        code = subprocess.run(common + ["build", str(recipe_path)], cwd=build, env=env).returncode
        samples = []
        for _ in range(args.repeat if code == 0 else 0):
            sample = build / f"sample-{len(samples)}.json"
            code = subprocess.run(common + ["test", str(recipe_path), str(sample)], cwd=build, env=env).returncode
            record = read_json(sample) if sample.is_file() else {}
            if code or not record.get("split") or record["code"] or record.get("failures") or record.get("errors"):
                code = code or EXIT_RUN
                break
            samples.append(record)
        entry = {
            "design": design["name"],
            "sim": args.sim,
            "waves": args.waves,
            "lines": design.get("lines"),
            "clock": args.clock,
            "samples": samples,
        }
        results["designs"][f"{design['name']}:{args.sim}:{variant}"] = entry
        if len(samples) < args.repeat:
            failed.append(f"{design['name']} ({args.sim}): build.log and simulator.log in {build}")
            note(failed[-1])
        else:
            s = summary(entry)
            note(
                f"{design['name']} [{args.sim}]: {len(samples)} samples, wall {s['wall_ns'] / 1e9:.3f} s, "
                f"span {s['span_ns'] / 1e9:.3f} s, kernel {100 * s['kernel_ns'] / s['span_ns']:.0f}%, "
                f"python {100 * s['python_ns'] / s['span_ns']:.0f}%, clocks {s['clocks']}"
            )
    write_json(result_path, results)
    print(result_path)
    return EXIT_RUN if failed else 0


# ------------------------------------------------------------------ report


def seconds(ns):
    """Seconds to three places; a negative value is a difference that went the other way."""
    sign = "−" if ns < -500_000 else ""
    return f"{sign}{abs(ns) / 1e9:.3f}"


def signed(part, whole):
    if not whole:
        return "-"
    percent = int(round(100 * part / whole))
    return f"−{-percent}%" if percent < 0 else f"{percent}%"


def count(clocks):
    return "-" if not clocks else f"{clocks}"


def share(part, whole):
    return f"{100 * part / whole:.0f}%" if whole else "-"


def per_clock(count, clocks):
    return f"{count / clocks:.1f}" if clocks else "-"


def micros(ns, count):
    return f"{ns / count / 1e3:.2f}" if count else "-"


def ordered(results, waves):
    rows = []
    for result in results:
        entries = [e for e in result["designs"].values() if e["waves"] == waves and e["samples"]]
        for entry in sorted(entries, key=lambda e: (e["lines"] or 0, e["design"])):
            rows.append((entry, summary(entry)))
    return rows


def table_split(results):
    out = [
        "| Bench | Lines | Clocks | Wall (s) | Wall min–max (s) | Start-up (s) | Span (s) | Kernel | Calls in | Callbacks out | Python | First entry |",
        "|---|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for entry, s in ordered(results, waves=False):
        out.append(
            f"| {entry['design']} | {entry['lines']} | {count(s['clocks'])} | {seconds(s['wall_ns'])} | "
            f"{seconds(s['wall_min_ns'])}–{seconds(s['wall_max_ns'])} | "
            f"{seconds(s['startup_ns'])} | {seconds(s['span_ns'])} | {share(s['kernel_ns'], s['span_ns'])} | "
            f"{share(s['calls_in_ns'], s['span_ns'])} | {share(s['callbacks_out_ns'], s['span_ns'])} | "
            f"{share(s['python_ns'] - s['python_first_ns'], s['span_ns'])} | {share(s['python_first_ns'], s['span_ns'])} |"
        )
    return out


def table_crossings(results):
    out = [
        "| Bench | Clocks | Calls in | Per clock | Callbacks out | Per clock | Into Python | Per clock | µs per call in | µs per entry |",
        "|---|---|---|---|---|---|---|---|---|---|",
    ]
    for entry, s in ordered(results, waves=False):
        out.append(
            f"| {entry['design']} | {count(s['clocks'])} | {s['calls_in']:.0f} | {per_clock(s['calls_in'], s['clocks'])} | "
            f"{s['callbacks_out']:.0f} | {per_clock(s['callbacks_out'], s['clocks'])} | "
            f"{s['into_python']:.0f} | {per_clock(s['into_python'], s['clocks'])} | "
            f"{micros(s['calls_in_ns'], s['calls_in'])} | {micros(s['python_all_ns'] - s['python_first_ns'], s['into_python'] - 1)} |"
        )
    return out


def table_routines(results):
    calls, ns = {}, {}
    for _, s in ordered(results, waves=False):
        for routine, value in s["vpi"].items():
            calls[routine] = calls.get(routine, 0) + value["calls"]
            ns[routine] = ns.get(routine, 0) + value["ns"]
    total_calls, total_ns = sum(calls.values()), sum(ns.values())
    out = [
        "| Routine | Calls | Share of calls | µs per call | Share of calls-in time |",
        "|---|---|---|---|---|",
    ]
    for routine in sorted(calls, key=lambda r: -ns[r]):
        out.append(
            f"| `{routine}` | {calls[routine]:.0f} | {share(calls[routine], total_calls)} | "
            f"{micros(ns[routine], calls[routine])} | {share(ns[routine], total_ns)} |"
        )
    return out


def table_waves(results):
    plain = {entry["design"]: s for entry, s in ordered(results, waves=False)}
    out = [
        "| Bench | Kernel, no dump (s) | Kernel, dump on (s) | Dumping (s) | Share of span, dump on |",
        "|---|---|---|---|---|",
    ]
    for entry, s in ordered(results, waves=True):
        base = plain.get(entry["design"])
        if base:
            extra = s["kernel_ns"] - base["kernel_ns"]
            out.append(
                f"| {entry['design']} | {seconds(base['kernel_ns'])} | {seconds(s['kernel_ns'])} | "
                f"{seconds(extra)} | {signed(extra, s['span_ns'])} |"
            )
    return out


def table_reasons(results):
    out = [
        "| Simulator | Reason | Callbacks out | Into Python | µs per callback |",
        "|---|---|---|---|---|",
    ]
    sims = []
    for result in results:
        if result["sim"] in sims:
            continue
        sims.append(result["sim"])
        calls, ns, python = {}, {}, {}
        for other in results:
            for _, s in ordered([other], waves=False):
                if other["sim"] != result["sim"]:
                    continue
                for reason, value in s["callbacks"].items():
                    calls[reason] = calls.get(reason, 0) + value["calls"]
                    ns[reason] = ns.get(reason, 0) + value["ns"]
                    python[reason] = python.get(reason, 0) + value["into_python"]
        if not calls:
            continue
        out.append(f"| **{result['sim']}** | | | |")
        for reason in sorted(calls, key=lambda r: -calls[r]):
            if calls[reason]:
                out.append(
                    f"| | `{reason}` | {calls[reason]:.0f} | {python[reason]:.0f} | {micros(ns[reason], calls[reason])} |"
                )
    return out


def table_answers(results):
    out = [
        "| Bench | Timers | At one time, at most | Names asked | Distinct names |",
        "|---|---|---|---|---|",
    ]
    for entry, s in ordered(results, waves=False):
        if s["clocks"]:
            out.append(
                f"| {entry['design']} | {s['timers']['registered']:.0f} | {s['timers']['most_at_one_time']} | "
                f"{s['names']['asked']} | {s['names']['distinct']} |"
            )
        else:
            out.append(f"| {entry['design']} | - | - | {s['names']['asked']} | {s['names']['distinct']} |")
    return out


def report(results):
    out = []
    for title, table in (
        ("split", table_split),
        ("crossings", table_crossings),
        ("routines", table_routines),
        ("reasons", table_reasons),
        ("waves", table_waves),
        ("answers", table_answers),
    ):
        out.append(f"<!-- profile:{title} -->")
        out.extend(table(results))
        out.append("")
    return "\n".join(out)


def cmd_report(args):
    print(report([read_json(p) for p in args.results]))
    return 0


# --------------------------------------------------------------------- main


def parse_args(argv):
    parser = argparse.ArgumentParser(
        prog="tools/cocotb-profile/cocotb_profile.py", description=__doc__.split("\n\n")[0]
    )
    commands = parser.add_subparsers(dest="command", required=True)

    install = commands.add_parser("install", help="build the profiler and patch a venv")
    install.add_argument("venv")
    install.add_argument("source", help="a cocotb source checkout at the installed version")
    install.set_defaults(func=cmd_install)

    run = commands.add_parser("run", help="profile corpus benches")
    run.add_argument("designs", nargs="*")
    run.add_argument("--sim", choices=SHIMS, default="icarus")
    run.add_argument("--ci", action="store_true", help="only the benches CI runs under both references")
    run.add_argument("--repeat", type=int, default=3)
    run.add_argument("--python", help="the venv's Python (or IAPYX_CORPUS_PYTHON)")
    run.add_argument("--clock", default="clk,clk_i,clock", help="clock signal names to look for, in order")
    run.add_argument("--waves", action="store_true", help="run with waveform dumping on")
    run.add_argument("--out", required=True, help="where builds, samples and <sim>.json go")
    run.add_argument("--manifest", help="another manifest (or IAPYX_CORPUS_MANIFEST)")
    run.set_defaults(func=cmd_run)

    build = commands.add_parser("build", help=argparse.SUPPRESS)
    build.add_argument("recipe")
    build.set_defaults(func=cmd_build)

    test = commands.add_parser("test", help=argparse.SUPPRESS)
    test.add_argument("recipe")
    test.add_argument("sample")
    test.set_defaults(func=cmd_test)

    view = commands.add_parser("report", help="print the tables of the document")
    view.add_argument("results", nargs="+")
    view.set_defaults(func=cmd_report)
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_args(sys.argv[1:] if argv is None else argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
