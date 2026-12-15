import os
import re
import unittest

from support import ORACLE, ORACLE_DIR, load_oracle

REPO = ORACLE_DIR.parent.parent
VALID = (
    "[iverilog]\n"
    'version = "12.0"\n'
    'url = "https://example.com/iverilog.tar.gz"\n'
    'sha256 = "' + "a" * 64 + '"\n'
    "\n"
    "[verilator]\n"
    'version = "5.000"\n'
    'url = "https://example.com/verilator.tar.gz"\n'
    'sha256 = "' + "b" * 64 + '"\n'
)


def without(line_start):
    return "".join(
        line
        for line in VALID.splitlines(keepends=True)
        if not line.startswith(line_start)
    )


def only_iverilog():
    return VALID[: VALID.index("[verilator]")]


def pinned_text(path):
    return path.read_text(encoding="utf-8", errors="replace")


def scan_files():
    skip_dirs = {"tests", "__pycache__"}
    for path in sorted(ORACLE_DIR.rglob("*")):
        if (
            path.is_file()
            and path.name != "pins.toml"
            and not skip_dirs & set(path.relative_to(ORACLE_DIR).parts)
        ):
            yield path
    for path in sorted((REPO / ".github" / "workflows").glob("*.yml")):
        yield path
    for name in ("README.md", "CONTRIBUTING.md"):
        if (REPO / name).exists():
            yield REPO / name


class LoadPinsTest(unittest.TestCase):
    def setUp(self):
        oracle = load_oracle()
        self.load = oracle.load_pins
        self.error = oracle.OracleError

    def test_reads_every_section(self):
        pins = self.load(VALID)
        self.assertEqual(sorted(pins), ["iverilog", "verilator"])
        self.assertEqual(pins["iverilog"]["version"], "12.0")
        self.assertEqual(pins["verilator"]["sha256"], "b" * 64)

    def test_ignores_blank_lines_and_comments(self):
        commented = "# header\n\n" + VALID.replace(
            "[verilator]\n", "  # about verilator\n[verilator]\n"
        )
        self.assertEqual(self.load(commented), self.load(VALID))

    def test_allows_a_trailing_comment(self):
        trailing = VALID.replace('version = "12.0"', 'version = "12.0"  # stable')
        self.assertEqual(self.load(trailing), self.load(VALID))

    def test_keeps_a_hash_inside_the_value(self):
        hashed = VALID.replace('iverilog.tar.gz"', 'iverilog.tar.gz#fragment"')
        self.assertEqual(
            self.load(hashed)["iverilog"]["url"],
            "https://example.com/iverilog.tar.gz#fragment",
        )

    def test_accepts_a_file_url(self):
        local = VALID.replace(
            "https://example.com/iverilog.tar.gz", "file:///tmp/iverilog.tar.gz"
        )
        self.assertEqual(
            self.load(local)["iverilog"]["url"], "file:///tmp/iverilog.tar.gz"
        )

    def test_rejects_a_line_it_cannot_read(self):
        with self.assertRaisesRegex(self.error, "line 2: expected"):
            self.load("[iverilog]\nversion = 12.0\n")

    def test_rejects_a_key_outside_a_section(self):
        with self.assertRaisesRegex(self.error, "line 1: expected"):
            self.load('version = "12.0"\n')

    def test_rejects_an_unknown_tool(self):
        with self.assertRaisesRegex(self.error, r"unknown tool \[gtkwave\]"):
            self.load(VALID + '[gtkwave]\nversion = "1.0"\n')

    def test_rejects_an_unknown_key(self):
        with self.assertRaisesRegex(self.error, "unknown key flags in \\[iverilog\\]"):
            self.load(VALID.replace("\n\n", '\nflags = "--foo"\n\n'))

    def test_rejects_a_missing_section(self):
        with self.assertRaisesRegex(self.error, "missing \\[verilator\\] section"):
            self.load(only_iverilog())

    def test_rejects_a_missing_key(self):
        with self.assertRaisesRegex(self.error, "\\[verilator\\] has no sha256"):
            self.load(without('sha256 = "bbbb'))

    def test_rejects_a_short_digest(self):
        short = VALID.replace("a" * 64, "a" * 63)
        with self.assertRaisesRegex(self.error, "64 lowercase hex digits"):
            self.load(short)

    def test_rejects_an_uppercase_digest(self):
        upper = VALID.replace("a" * 64, "A" * 64)
        with self.assertRaisesRegex(self.error, "64 lowercase hex digits"):
            self.load(upper)

    def test_rejects_a_plain_http_url(self):
        insecure = VALID.replace("https://", "http://")
        with self.assertRaisesRegex(self.error, "must start with https:// or file://"):
            self.load(insecure)

    def test_rejects_a_duplicate_section(self):
        with self.assertRaisesRegex(self.error, r"line 10: duplicate \[iverilog\]"):
            self.load(VALID + "[iverilog]\n")

    def test_rejects_a_duplicate_key(self):
        with self.assertRaisesRegex(self.error, "line 3: duplicate version"):
            self.load(
                VALID.replace(
                    'url = "https://example.com/iverilog.tar.gz"', 'version = "11.0"'
                )
            )


class RealPinsTest(unittest.TestCase):
    def test_pins_file_is_valid_and_covers_both_references(self):
        pins = load_oracle().load_pins(
            (ORACLE_DIR / "pins.toml").read_text(encoding="utf-8")
        )
        self.assertEqual(sorted(pins), ["iverilog", "verilator"])
        for tool, block in pins.items():
            self.assertTrue(block["url"].startswith("https://github.com/"), tool)
            self.assertRegex(block["sha256"], r"^[0-9a-f]{64}$", tool)
            self.assertTrue(block["version"], tool)

    def test_pinned_versions_are_written_in_exactly_one_file(self):
        pins = load_oracle().load_pins(
            (ORACLE_DIR / "pins.toml").read_text(encoding="utf-8")
        )
        for path in scan_files():
            text = pinned_text(path)
            for tool, block in pins.items():
                token = r"(?<![\w.])" + re.escape(block["version"]) + r"(?![\w.])"
                self.assertNotRegex(
                    text,
                    token,
                    f"{path} restates the {tool} pin; it belongs in pins.toml",
                )

    def test_wrappers_are_symlinks_to_the_one_script(self):
        for name in ("iverilog", "vvp", "verilator"):
            link = ORACLE_DIR / name
            self.assertTrue(link.is_symlink(), name)
            self.assertEqual(os.readlink(link), "oracle", name)
        self.assertTrue(os.access(ORACLE, os.X_OK))
