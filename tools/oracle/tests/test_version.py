from support import OracleTestCase, load_oracle

IVERILOG_BANNERS = [
    "Icarus Verilog version 13.0 (stable) (v13_0)\n\nCopyright (c) 2000-2026 Someone\n",
    "Icarus Verilog version 12.0 (stable) (v12_0-28-gabcdef12)\n",
    "Icarus Verilog version 13.0-devel (devel) (v13_0-12-g123456789)\n",
]
VERILATOR_BANNERS = [
    "Verilator 5.054 2026-11-01 rev vUNKNOWN-built20261215\n",
    "Verilator 5.036 2025-03-01 rev v5.036\n",
]


class ReportedVersionTest(OracleTestCase):
    def setUp(self):
        super().setUp()
        oracle = load_oracle()
        self.reported = oracle.reported_version
        self.error = oracle.OracleError

    def fake_binary(self, text, code=0):
        path = self.tmp / "fake-tool"
        path.write_text(
            f"#!/bin/sh\ncat <<'EOF'\n{text}EOF\nexit {code}\n", encoding="utf-8"
        )
        path.chmod(0o755)
        return path

    def test_reads_the_version_from_real_iverilog_banners(self):
        for banner, version in zip(IVERILOG_BANNERS, ["13.0", "12.0", "13.0-devel"]):
            with self.subTest(banner=banner):
                self.assertEqual(
                    self.reported("iverilog", self.fake_binary(banner)), version
                )

    def test_reads_the_version_from_real_verilator_banners(self):
        for banner, version in zip(VERILATOR_BANNERS, ["5.054", "5.036"]):
            with self.subTest(banner=banner):
                self.assertEqual(
                    self.reported("verilator", self.fake_binary(banner)), version
                )

    def test_passes_the_version_flag_the_tool_expects(self):
        seen = self.tmp / "seen"
        path = self.tmp / "fake-tool"
        path.write_text(
            '#!/bin/sh\necho "$@" > '
            + str(seen)
            + '\necho "Verilator 1.2 2030-01-01 rev x"\n',
            encoding="utf-8",
        )
        path.chmod(0o755)
        self.reported("verilator", path)
        self.assertEqual(seen.read_text(encoding="utf-8"), "--version\n")

    def test_fails_when_the_banner_is_missing(self):
        binary = self.fake_binary("some other program 1.0\n")
        with self.assertRaisesRegex(self.error, "did not report a iverilog version"):
            self.reported("iverilog", binary)

    def test_fails_when_the_tool_exits_nonzero(self):
        binary = self.fake_binary("Icarus Verilog version 13.0 (stable)\n", code=1)
        with self.assertRaisesRegex(self.error, "exit 1"):
            self.reported("iverilog", binary)

    def test_fails_when_the_binary_cannot_run(self):
        with self.assertRaisesRegex(self.error, "cannot run"):
            self.reported("iverilog", self.tmp / "missing")
