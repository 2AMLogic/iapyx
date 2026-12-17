"""tools/pinned.py, the pinned-archive path the fetching tools share: the
reader of the pin file that names the archive, the download, the digest check,
and the unpacking that refuses what could write outside its destination.
Nothing here needs the network: every URL is a file:// one."""

import hashlib
import io
import shutil
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
PINNED = TOOLS / "pinned.py"

sys.path.insert(0, str(TOOLS))

from testsupport import load_module  # noqa: E402


def load_pinned():
    return load_module("pinned", PINNED)


def tar_of(directory, members):
    """A .tar.gz of `members` (member name to text) and its digest."""
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / "archive.tar.gz"
    with tarfile.open(path, "w:gz") as tar:
        for name, text in members.items():
            data = text.encode("utf-8")
            directory = name.endswith("/")
            info = tarfile.TarInfo(name)
            info.type = tarfile.DIRTYPE if directory else tarfile.REGTYPE
            info.size = 0 if directory else len(data)
            tar.addfile(info, io.BytesIO(data))
    return path, hashlib.sha256(path.read_bytes()).hexdigest()


class PinnedCase(unittest.TestCase):
    def setUp(self):
        self.pinned = load_pinned()
        self.error = self.pinned.ArchiveError
        self.tmp = Path(tempfile.mkdtemp(prefix="iapyx-pinned-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.messages = []


def names(directory):
    return sorted(p.name for p in directory.iterdir())


class FetchTest(PinnedCase):
    def setUp(self):
        super().setUp()
        self.source, self.digest = tar_of(self.tmp / "src", {"repo/a.v": "module a;\n"})
        self.url = self.source.as_uri()
        self.dist = self.tmp / "dist"

    def fetch(self, digest=None, **options):
        return self.pinned.fetch(
            self.dist, self.url, digest or self.digest, note=self.messages.append, **options
        )

    def test_downloads_to_a_part_file_and_renames_it_once_the_digest_matches(self):
        target = self.fetch()
        self.assertEqual(target, self.dist / "archive.tar.gz")
        self.assertEqual(self.pinned.sha256_file(target), self.digest)
        self.assertEqual(names(self.dist), ["archive.tar.gz"])
        self.assertEqual(self.messages, [f"downloading {self.url}"])

    def test_a_copy_already_there_with_the_pinned_digest_is_not_downloaded_again(self):
        self.fetch()
        self.messages.clear()
        self.source.unlink()
        self.assertEqual(self.fetch(), self.dist / "archive.tar.gz")
        self.assertEqual(self.messages, [])

    def test_a_copy_already_there_that_no_longer_matches_is_downloaded_again(self):
        self.fetch()
        (self.dist / "archive.tar.gz").write_bytes(b"tampered")
        self.assertEqual(self.fetch(), self.dist / "archive.tar.gz")
        self.assertEqual(self.pinned.sha256_file(self.dist / "archive.tar.gz"), self.digest)
        self.assertEqual(self.messages, [f"downloading {self.url}"] * 2)

    def test_a_hash_mismatch_leaves_no_final_file(self):
        with self.assertRaisesRegex(self.error, f"has sha256 {self.digest}; pins.toml says {'0' * 64}"):
            self.fetch("0" * 64)
        self.assertEqual(names(self.dist), [])

    def test_the_message_names_the_file_the_digest_was_read_from(self):
        with self.assertRaisesRegex(self.error, "manifest.toml says"):
            self.fetch("0" * 64, pin_file="manifest.toml")

    def test_an_unreachable_url_leaves_no_file_behind(self):
        self.source.unlink()
        with self.assertRaisesRegex(self.error, f"cannot download {self.url}: "):
            self.fetch()
        self.assertEqual(names(self.dist), [])

    def test_a_name_decides_the_file_under_dist(self):
        self.assertEqual(self.fetch(name=f"{self.digest}.tar.gz"), self.dist / f"{self.digest}.tar.gz")


class ExtractTest(PinnedCase):
    def setUp(self):
        super().setUp()
        self.into = self.tmp / "into"
        self.into.mkdir()

    def unpack(self, members, paths=None):
        archive, _ = tar_of(self.tmp / "src", members)
        return self.pinned.extract(archive, self.into, paths)

    def test_unpacks_the_whole_archive_and_returns_its_one_top_directory(self):
        root = self.unpack({"repo/": "", "repo/rtl/a.v": "module a;\n", "repo/tb/tb.v": "module tb;\n"})
        self.assertEqual(root, self.into / "repo")
        self.assertTrue((root / "rtl" / "a.v").is_file())
        self.assertTrue((root / "tb" / "tb.v").is_file())

    def test_refuses_an_archive_with_two_top_directories_before_unpacking_anything(self):
        with self.assertRaisesRegex(self.error, "expected exactly one top-level directory"):
            self.unpack({"a/x.v": "", "b/y.v": ""})
        self.assertEqual(names(self.into), [])

    def test_refuses_an_archive_whose_one_top_entry_is_a_file(self):
        with self.assertRaisesRegex(self.error, "expected exactly one top-level directory"):
            self.unpack({"README": "not a directory"})
        self.assertEqual(names(self.into), [])

    def test_refuses_a_member_that_climbs_out_of_the_destination(self):
        for member in ("repo/../escape.v", "repo/rtl/../../escape.v", "/etc/passwd"):
            with self.subTest(member=member):
                with self.assertRaisesRegex(self.error, f"unsafe member {member}"):
                    self.unpack({"repo/a.v": "", member: "module e;\n"})
                self.assertEqual(names(self.into), [])

    def test_unpacks_only_the_listed_paths_under_the_one_root(self):
        members = {"repo/": "", "repo/rtl/a.v": "module a;\n", "repo/tb/tb.v": "module tb;\n", "repo/docs/README.md": "no"}
        root = self.unpack(members, ["rtl/a.v", "tb"])
        self.assertEqual(root, self.into / "repo")
        self.assertEqual(
            sorted(str(p.relative_to(root)) for p in root.rglob("*") if p.is_file()),
            ["rtl/a.v", "tb/tb.v"],
        )

    def test_a_listed_path_missing_from_the_archive_is_reported(self):
        with self.assertRaisesRegex(self.error, "no rtl/absent.v under repo"):
            self.unpack({"repo/rtl/a.v": "module a;\n"}, ["rtl/a.v", "rtl/absent.v"])
        self.assertEqual(names(self.into), [])

    def test_the_listed_paths_do_not_relax_the_safety_checks(self):
        with self.assertRaisesRegex(self.error, "unsafe member repo/../escape.v"):
            self.unpack({"repo/rtl/a.v": "", "repo/../escape.v": ""}, ["rtl/a.v"])
        with self.assertRaisesRegex(self.error, "expected exactly one top-level directory"):
            self.unpack({"repo/rtl/a.v": "", "other/rtl/a.v": ""}, ["rtl/a.v"])
        self.assertEqual(names(self.into), [])


class PinLinesTest(PinnedCase):
    def lines(self, text):
        return list(self.pinned.pin_lines(text))

    def test_yields_nothing_for_an_empty_file_or_one_of_blank_and_comment_lines(self):
        for text in ("", "\n", "   \t\n", "# a comment\n", "    # an indented comment\n"):
            with self.subTest(text=text):
                self.assertEqual(self.lines(text), [])

    def test_numbers_a_line_by_its_place_in_the_file_counting_the_skipped_ones(self):
        text = "# pins\n\n[iverilog]\n  # the version\n\nversion = \"12.0\"\n"
        self.assertEqual([number for number, *_ in self.lines(text)], [3, 6])

    def test_yields_a_section_header_with_the_name_it_carries_and_no_assignment(self):
        self.assertEqual(self.lines("  [iverilog]  \n"), [(1, "[iverilog]", "iverilog", None)])

    def test_yields_an_assignment_with_its_key_and_value_and_no_header(self):
        url = "https://example.com/a.tar.gz"
        self.assertEqual(
            self.lines(f'\turl = "{url}"\n'),
            [(1, f'url = "{url}"', None, ("url", url))],
        )

    def test_spaces_around_the_equal_sign_and_a_trailing_comment_are_allowed(self):
        self.assertEqual(
            self.lines('version="12.0"# stable\nversion  =  "13.0"   # stable\n'),
            [
                (1, 'version="12.0"# stable', None, ("version", "12.0")),
                (2, 'version  =  "13.0"   # stable', None, ("version", "13.0")),
            ],
        )

    def test_a_hash_inside_a_value_is_part_of_the_value(self):
        line = 'url = "https://example.com/a.tar.gz#fragment"'
        value = "https://example.com/a.tar.gz#fragment"
        self.assertEqual(self.lines(line + "\n"), [(1, line, None, ("url", value))])

    def test_a_file_with_windows_line_endings_reads_like_one_with_unix_line_endings(self):
        text = '[iverilog]\r\nversion = "12.0"  # stable\r\n'
        self.assertEqual(
            self.lines(text),
            [
                (1, "[iverilog]", "iverilog", None),
                (2, 'version = "12.0"  # stable', None, ("version", "12.0")),
            ],
        )

    def test_a_line_that_is_neither_is_yielded_with_no_match_for_the_caller_to_refuse(self):
        for text, stripped in (
            ("version = 12.0\n", "version = 12.0"),
            ("version = '12.0'\n", "version = '12.0'"),
            ('version = "a\\"b"\n', 'version = "a\\"b"'),
            ("  [iverilog] # stable\n", "[iverilog] # stable"),
        ):
            with self.subTest(text=text):
                self.assertEqual(self.lines(text), [(1, stripped, None, None)])

    def test_yields_in_file_order_and_stops_at_the_end_of_the_file(self):
        lines = self.pinned.pin_lines('[iverilog]\n  version = "12.0"\n\n')
        self.assertEqual(next(lines), (1, "[iverilog]", "iverilog", None))
        self.assertEqual(next(lines), (2, 'version = "12.0"', None, ("version", "12.0")))
        with self.assertRaises(StopIteration):
            next(lines)


def sources():
    """The project's own Python sources under tools: the modules and the
    scripts with no suffix, the tests and the bytecode caches left out."""
    skip = {"tests", "__pycache__"}
    for path in sorted(TOOLS.rglob("*")):
        if (
            path.is_file()
            and not path.is_symlink()
            and path.suffix in ("", ".py")
            and not skip & set(path.relative_to(TOOLS).parts)
        ):
            yield path


GRAMMAR = (
    r"\[([A-Za-z0-9_-]+)\]",
    r'([A-Za-z0-9_-]+)\s*=\s*"([^"\\]*)"\s*(?:#.*)?',
)


class WrittenOnceTest(unittest.TestCase):
    def test_the_digest_of_a_file_is_computed_in_one_place_under_tools(self):
        found = [
            str(path.relative_to(TOOLS))
            for path in sources()
            if "def sha256_file" in path.read_text(encoding="utf-8", errors="replace")
        ]
        self.assertEqual(found, ["pinned.py"])

    def test_the_line_grammar_of_a_pin_file_is_read_in_one_place_under_tools(self):
        found = [
            str(path.relative_to(TOOLS))
            for path in sources()
            if any(
                rule in path.read_text(encoding="utf-8", errors="replace") for rule in GRAMMAR
            )
        ]
        self.assertEqual(found, ["pinned.py"])


if __name__ == "__main__":
    unittest.main()
