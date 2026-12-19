"""The vendored gate-level designs must simulate with their SDF delays.

Icarus scales an annotated value by the time unit of the module it lands on,
not by the SDF file's own TIMESCALE, and rounds to that unit's precision. A
delay written as a fraction of a nanosecond against a 1ns unit is rounded away
without a warning, so the log looks like a zero-delay run.
"""

import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from support import REPO

DESIGNS = REPO / "corpus" / "designs"
GATES = ("gate-counter", "gate-shift", "gate-johnson", "gate-bank")
CLOCK_PERIOD_PS = 5000


def files(name):
    base = name.split("-")[1]
    path = DESIGNS / name
    return path / f"{base}_gate.sdf", [
        path / f"{base}_gate_tb.v",
        path / f"{base}_gate.v",
        DESIGNS / "gates.v",
    ]


class GateDelays(unittest.TestCase):
    def test_every_sdf_delay_is_a_whole_number_of_the_module_time_unit(self):
        for name in GATES:
            sdf, sources = files(name)
            for source in sources:
                self.assertTrue(
                    source.read_text().startswith("`timescale 1ps/1ps"), source
                )
            values = re.findall(r"\(([0-9.]+)\)", sdf.read_text())
            self.assertTrue(values, sdf)
            for value in values:
                self.assertRegex(value, r"^[1-9][0-9]*$", f"{sdf.name}: ({value})")

    @unittest.skipUnless(shutil.which("iverilog") and shutil.which("vvp"), "needs Icarus")
    def test_the_annotated_run_has_a_timestamp_off_the_clock_grid(self):
        for name in GATES:
            sdf, sources = files(name)
            with tempfile.TemporaryDirectory() as tmp:
                out = Path(tmp) / "sim"
                build = subprocess.run(
                    ["iverilog", "-g2012", "-gspecify", "-ginterconnect",
                     "-o", str(out), *map(str, sources)],
                    capture_output=True, text=True,
                )
                self.assertEqual(build.returncode, 0, build.stderr)
                run = subprocess.run(
                    ["vvp", str(out)], cwd=sdf.parent, capture_output=True, text=True
                )
            self.assertEqual(run.returncode, 0, f"{name}: {run.stderr}")
            self.assertNotIn(
                "SDF ERROR", run.stdout, f"{name}: a declared delay was dropped"
            )
            times = {int(m) for m in re.findall(r"^\s*(\d+) ps", run.stdout, re.M)}
            self.assertTrue(
                any(t % CLOCK_PERIOD_PS for t in times),
                f"{name}: every timestamp is a whole clock period, so no delay applied",
            )


if __name__ == "__main__":
    unittest.main()
