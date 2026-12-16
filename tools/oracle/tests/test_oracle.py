import hashlib
import io
import json
import os
import tarfile
from pathlib import Path

from support import FAKE_OUTPUT, OracleTestCase, fake_archive, fake_pins

IVERILOG = "iverilog"
VERILATOR = "verilator"
OK = 0
MISMATCH = 1
USAGE = 2
PINS = 3
FETCH = 4
BUILD = 5


class EnsureTest(OracleTestCase):
    def test_builds_both_tools_and_prints_what_it_resolved(self):
        result = self.oracle("ensure")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(
            result.lines,
            [
                f"iverilog   99.0  {self.home}/iverilog-99.0/bin/iverilog",
                f"verilator  99.1  {self.home}/verilator-99.1/bin/verilator",
            ],
        )
        self.assertEqual(self.calls(), ["configure", "build", "configure", "build"])

    def test_prints_the_resolution_as_json(self):
        result = self.oracle("ensure", "--json")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(
            json.loads(result.stdout),
            {
                "iverilog": {
                    "version": "99.0",
                    "path": f"{self.home}/iverilog-99.0/bin/iverilog",
                },
                "verilator": {
                    "version": "99.1",
                    "path": f"{self.home}/verilator-99.1/bin/verilator",
                },
            },
        )

    def test_installs_under_the_requested_prefix_with_destdir_staging(self):
        self.oracle("ensure")
        for tool, version in ((IVERILOG, "99.0"), (VERILATOR, "99.1")):
            prefix = self.home / f"{tool}-{version}"
            self.assertTrue(os.access(prefix / "bin" / tool, os.X_OK), tool)
            self.assertTrue((prefix / ".iapyx-pin").is_file(), tool)
        self.assertEqual(
            os.access(self.home / "iverilog-99.0" / "bin" / "vvp", os.X_OK), True
        )
        self.assertEqual(
            sorted(p.name for p in self.home.iterdir() if p.name.startswith(".")), []
        )

    def test_does_not_rebuild_when_the_stamp_matches(self):
        first = self.oracle("ensure")
        second = self.oracle("ensure")
        self.assertEqual((first.returncode, second.returncode), (OK, OK))
        self.assertEqual(self.build_count(), 2)
        self.assertEqual(first.stdout, second.stdout)

    def test_checks_the_reported_version_even_when_the_stamp_matches(self):
        self.oracle("ensure")
        binary = self.home / "iverilog-99.0" / "bin" / "iverilog"
        binary.write_text(
            '#!/bin/sh\necho "Icarus Verilog version 98.0 (stable) (tampered)"\n',
            encoding="utf-8",
        )
        result = self.oracle("ensure")
        self.assertEqual(result.returncode, MISMATCH)
        self.assertIn(
            f"{binary} reports iverilog version 98.0; pins.toml pins 99.0",
            result.stderr,
        )
        self.assertEqual(self.build_count(), 2)

    def test_fails_when_the_built_tool_reports_another_version(self):
        fake_pins(self.pins, self.archive, iverilog_version="100.0")
        result = self.oracle("ensure", IVERILOG)
        self.assertEqual(result.returncode, MISMATCH)
        self.assertIn(
            "reports iverilog version 99.0; pins.toml pins 100.0", result.stderr
        )
        self.assertFalse((self.home / "iverilog-100.0").exists())
        self.assertEqual(
            sorted(p.name for p in self.home.iterdir() if p.name.startswith(".")), []
        )
        self.assertEqual(list(self.home.rglob(".iapyx-pin")), [])

    def test_keeps_the_previous_install_when_a_rebuild_reports_another_version(self):
        self.assertEqual(self.oracle("ensure", IVERILOG).returncode, OK)
        prefix = self.home / "iverilog-99.0"
        before = {
            p.relative_to(prefix): p.read_bytes()
            for p in prefix.rglob("*")
            if p.is_file()
        }
        other = fake_archive(self.tmp / "other", "other", "98.0", "99.1", FAKE_OUTPUT)
        fake_pins(self.pins, other)
        result = self.oracle("ensure", IVERILOG)
        self.assertEqual(result.returncode, MISMATCH)
        self.assertIn(
            "reports iverilog version 98.0; pins.toml pins 99.0", result.stderr
        )
        after = {
            p.relative_to(prefix): p.read_bytes()
            for p in prefix.rglob("*")
            if p.is_file()
        }
        self.assertEqual(after, before)

    def test_fails_when_the_download_does_not_match_the_digest(self):
        pins = fake_pins(self.pins, self.archive)
        pins.write_text(
            pins.read_text(encoding="utf-8").replace(self.archive["sha256"], "0" * 64),
            encoding="utf-8",
        )
        result = self.oracle("ensure")
        self.assertEqual(result.returncode, FETCH)
        self.assertIn("has sha256", result.stderr)
        self.assertFalse((self.home / "iverilog-100.0").exists())
        self.assertEqual(sorted(p.name for p in (self.home / "dist").iterdir()), [])

    def test_a_hash_mismatch_leaves_no_final_file_and_exits_with_fetch(self):
        pins = fake_pins(self.pins, self.archive)
        pins.write_text(
            pins.read_text(encoding="utf-8").replace(self.archive["sha256"], "0" * 64),
            encoding="utf-8",
        )
        result = self.oracle("ensure", IVERILOG)
        self.assertEqual(result.returncode, FETCH)
        self.assertIn(f"pins.toml says {'0' * 64}", result.stderr)
        self.assertEqual(sorted(p.name for p in (self.home / "dist").iterdir()), [])
        self.assertFalse((self.home / "iverilog-99.0").exists())
        fake_pins(self.pins, self.archive)
        self.assertEqual(self.oracle("ensure", IVERILOG).returncode, OK)

    def test_fails_when_the_download_cannot_be_fetched(self):
        missing = fake_archive(self.tmp / "src", "missing", "99.0", "99.1", FAKE_OUTPUT)
        fake_pins(self.pins, missing)
        Path(missing["url"][len("file://") :]).unlink()
        result = self.oracle("ensure")
        self.assertEqual(result.returncode, FETCH)
        self.assertIn("cannot download", result.stderr)

    def test_fails_when_the_build_breaks(self):
        broken = fake_archive(
            self.tmp / "broken",
            "fake",
            "99.0",
            "99.1",
            FAKE_OUTPUT,
            makefile="all:\n\t@echo boom\n\t@exit 7\n",
        )
        fake_pins(self.pins, broken)
        result = self.oracle("ensure", IVERILOG)
        self.assertEqual(result.returncode, BUILD)
        self.assertIn("`make -j2` failed", result.stderr)
        self.assertIn("boom", result.stderr)
        self.assertFalse((self.home / "iverilog-99.0").exists())
        self.assertEqual(
            sorted(p.name for p in self.home.iterdir() if p.name.startswith(".build")),
            [],
        )

    def test_fails_when_the_source_has_no_configure_script(self):
        archive = self.tmp / "src" / "fake.tar.gz"
        with tarfile.open(archive, "w:gz") as tar:
            data = b"readme\n"
            info = tarfile.TarInfo("bare/README")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        fake_pins(self.pins, {"url": archive.as_uri(), "sha256": digest})
        result = self.oracle("ensure", IVERILOG)
        self.assertEqual(result.returncode, BUILD)
        self.assertIn("has no configure script", result.stderr)

    def test_fails_when_a_build_tool_is_missing(self):
        self.assertEqual(self.oracle("ensure", PATH="/nonexistent").returncode, BUILD)

    def test_rebuilds_when_a_pin_changes(self):
        self.assertEqual(self.oracle("ensure").returncode, OK)
        other = fake_archive(self.tmp / "other", "fake", "99.0", "99.1", FAKE_OUTPUT)
        fake_pins(self.pins, other)
        result = self.oracle("ensure")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(self.build_count(), 4)

    def test_reports_a_broken_pins_file_with_its_line(self):
        self.pins.write_text("[iverilog]\nversion = 12.0\n", encoding="utf-8")
        result = self.oracle("ensure")
        self.assertEqual(result.returncode, PINS)
        self.assertIn(f"{self.pins}: line 2: expected", result.stderr)

    def test_reports_a_missing_pins_file(self):
        result = self.oracle("ensure", IAPYX_ORACLE_PINS=str(self.tmp / "nope.toml"))
        self.assertEqual(result.returncode, PINS)
        self.assertIn("cannot read", result.stderr)

    def test_refuses_an_unknown_tool_name(self):
        result = self.oracle("ensure", "gtkwave")
        self.assertEqual(result.returncode, USAGE)
        self.assertIn("unknown tool 'gtkwave'", result.stderr)

    def test_uses_the_pins_file_next_to_the_script_by_default(self):
        result = self.oracle("cache-key", IAPYX_ORACLE_PINS=None)
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertRegex(
            result.stdout, r"^iapyx-oracle-(linux|macos)-\w+-[0-9a-f]{16}\n$"
        )


class WrapperTest(OracleTestCase):
    def test_iverilog_wrapper_reports_the_pinned_version(self):
        result = self.via_symlink(IVERILOG, "-V")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(
            result.lines,
            [
                "Icarus Verilog version 99.0 (stable) (fake)",
                "Copyright (c) 2000-2099 Nobody",
            ],
        )

    def test_verilator_wrapper_reports_the_pinned_version(self):
        result = self.via_symlink(VERILATOR, "--version")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(result.lines, ["Verilator 99.1 2099-01-01 rev vUNKNOWN"])

    def test_wrapper_passes_arguments_through_and_keeps_the_exit_status(self):
        result = self.via_symlink(
            IVERILOG, "-broken", "-g2012", "-o", "out.vvp", "a.v", "b.v"
        )
        self.assertEqual(result.returncode, 3)
        self.assertEqual(
            result.stdout, "fake iverilog -broken -g2012 -o out.vvp a.v b.v\n"
        )
        result = self.via_symlink(IVERILOG, "-g2012", "-o", "out.vvp", "a.v")
        self.assertEqual(
            (result.returncode, result.stdout, result.stderr),
            (OK, "fake iverilog -g2012 -o out.vvp a.v\n", ""),
        )

    def test_vvp_wrapper_runs_the_icarus_runtime(self):
        result = self.via_symlink("vvp", "counter.vvp")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(result.stdout.splitlines()[:2], FAKE_OUTPUT)

    def test_wrapper_refuses_to_run_a_binary_that_disagrees_with_the_pin(self):
        self.via_symlink(IVERILOG, "-V")
        binary = self.home / "iverilog-99.0" / "bin" / "iverilog"
        binary.write_text(
            '#!/bin/sh\necho "Icarus Verilog version 98.0 (stable)"\n', encoding="utf-8"
        )
        result = self.via_symlink(IVERILOG, "-V")
        self.assertEqual(result.returncode, MISMATCH)
        self.assertEqual(result.stdout, "")
        self.assertIn("reports iverilog version 98.0", result.stderr)

    def test_wrapper_keeps_stdout_clean_while_it_builds(self):
        result = self.via_symlink(VERILATOR, "--version")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(result.stdout, "Verilator 99.1 2099-01-01 rev vUNKNOWN\n")
        self.assertIn("building verilator 99.1", result.stderr)


class PathAndCleanTest(OracleTestCase):
    def test_path_prints_the_binary_location(self):
        result = self.oracle("path", "vvp")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(result.stdout, f"{self.home}/iverilog-99.0/bin/vvp\n")
        self.assertTrue(os.access(result.stdout.strip(), os.X_OK))

    def test_path_accepts_only_known_binaries(self):
        result = self.oracle("path", "gtkwave")
        self.assertEqual(result.returncode, USAGE)

    def test_clean_removes_the_prefixes_so_the_next_ensure_rebuilds(self):
        self.oracle("ensure")
        removed = self.oracle("clean")
        self.assertEqual(removed.returncode, OK, removed.stderr)
        self.assertFalse((self.home / "iverilog-99.0").exists())
        self.assertFalse((self.home / "verilator-99.1").exists())
        self.assertEqual(self.oracle("ensure").returncode, OK)
        self.assertEqual(self.build_count(), 4)

    def test_clean_can_target_one_tool(self):
        self.oracle("ensure")
        self.assertEqual(self.oracle("clean", IVERILOG).returncode, OK)
        self.assertFalse((self.home / "iverilog-99.0").exists())
        self.assertTrue((self.home / "verilator-99.1" / "bin" / "verilator").exists())


class CacheKeyTest(OracleTestCase):
    def test_key_is_stable_for_the_same_pins(self):
        first = self.oracle("cache-key")
        second = self.oracle("cache-key")
        self.assertEqual((first.returncode, second.returncode), (OK, OK))
        self.assertEqual(first.stdout, second.stdout)
        self.assertRegex(
            first.stdout, r"^iapyx-oracle-[a-z0-9]+-[a-z0-9_]+-[0-9a-f]{16}\n$"
        )

    def test_key_changes_when_a_pin_changes(self):
        before = self.oracle("cache-key").stdout
        pins = fake_pins(self.pins, self.archive)
        pins.write_text(
            pins.read_text(encoding="utf-8").replace('99.0"', '99.2"'), encoding="utf-8"
        )
        after = self.oracle("cache-key").stdout
        self.assertNotEqual(before, after)
        self.assertEqual(before.rsplit("-", 1)[0], after.rsplit("-", 1)[0])


class RunTest(OracleTestCase):
    def test_run_passes_everything_after_the_tool_name(self):
        result = self.oracle("run", VERILATOR, "--version")
        self.assertEqual(result.returncode, OK, result.stderr)
        self.assertEqual(result.stdout, "Verilator 99.1 2099-01-01 rev vUNKNOWN\n")

    def test_run_keeps_arguments_that_look_like_options(self):
        result = self.oracle("run", IVERILOG, "-broken", "-g2012", "-o", "x.vvp")
        self.assertEqual(result.returncode, 3)
        self.assertEqual(result.stdout, "fake iverilog -broken -g2012 -o x.vvp\n")
