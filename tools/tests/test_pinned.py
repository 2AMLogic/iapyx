"""tools/pinned.py, the pinned-archive path the fetching tools share: the
download, the digest check, and the unpacking that refuses what could write
outside its destination. Nothing here needs the network: every URL is a
file:// one."""

import hashlib
import importlib.machinery
import importlib.util
import io
import shutil
import tarfile
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
PINNED = TOOLS / "pinned.py"


def load_pinned():
    loader = importlib.machinery.SourceFileLoader("pinned", str(PINNED))
    spec = importlib.util.spec_from_loader("pinned", loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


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


class WrittenOnceTest(unittest.TestCase):
    def test_the_digest_of_a_file_is_computed_in_one_place_under_tools(self):
        skip = {"tests", "__pycache__"}
        found = [
            str(path.relative_to(TOOLS))
            for path in sorted(TOOLS.rglob("*"))
            if path.is_file()
            and not path.is_symlink()
            and path.suffix in ("", ".py")
            and not skip & set(path.relative_to(TOOLS).parts)
            and "def sha256_file" in path.read_text(encoding="utf-8", errors="replace")
        ]
        self.assertEqual(found, ["pinned.py"])


if __name__ == "__main__":
    unittest.main()
