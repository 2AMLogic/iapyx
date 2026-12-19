"""`fetch` and `verify`: a design arrives at its pin or not at all."""

import json
import unittest

from support import CorpusCase, REPO, archive, design, manifest

TINY = {"rtl/tiny.v": "module tiny;\nendmodule\n", "tb/tb.v": "module tb;\nendmodule\n"}


def tree(root):
    return sorted(str(p.relative_to(root)) for p in root.rglob("*") if p.is_file())


class Fetch(CorpusCase):
    def test_extracts_exactly_the_listed_paths_from_the_archive(self):
        files = dict(TINY, **{"docs/README.md": "not wanted"})
        path = self.fetched(files=files)
        result = self.corpus("fetch", "--manifest", str(path))
        self.assertEqual(result.returncode, 0, result.stderr)
        got = tree(self.design_home())
        self.assertEqual([g for g in got if g != ".iapyx-corpus"], ["rtl/tiny.v", "tb/tb.v"])

    def test_a_second_fetch_changes_nothing(self):
        path = self.fetched()
        self.assertEqual(self.corpus("fetch", "--manifest", str(path)).returncode, 0)
        before = {p: p.stat().st_mtime_ns for p in self.design_home().rglob("*")}
        self.assertEqual(self.corpus("fetch", "--manifest", str(path)).returncode, 0)
        self.assertEqual(before, {p: p.stat().st_mtime_ns for p in self.design_home().rglob("*")})

    def test_a_wrong_digest_downloads_nothing_into_the_corpus(self):
        path = self.fetched(design(sha256="f" * 64))
        result = self.corpus("fetch", "--manifest", str(path))
        self.assertEqual(result.returncode, 4)
        self.assertIn("manifest.toml says", result.stderr)
        self.assertFalse(self.design_home().exists())
        self.assertEqual(list((self.home / "dist").iterdir()), [])

    def test_a_hash_mismatch_leaves_no_final_file_and_exits_with_fetch(self):
        path = self.fetched(design(sha256="f" * 64))
        result = self.corpus("fetch", "--manifest", str(path))
        self.assertEqual(result.returncode, 4)
        self.assertIn("manifest.toml says " + "f" * 64, result.stderr)
        self.assertEqual(list((self.home / "dist").iterdir()), [])
        self.assertFalse(self.design_home().exists())
        fixed = self.fetched()
        self.assertEqual(self.corpus("fetch", "--manifest", str(fixed)).returncode, 0)

    def test_a_member_escaping_the_archive_is_refused(self):
        path, digest = archive(self.tmp / "dist", {"../escape.v": "module e;\n"})
        entry = design(url=path.as_uri(), sha256=digest, paths=["../escape.v"])
        result = self.corpus("fetch", "--manifest", str(manifest(self.tmp / "m.toml", [entry])))
        self.assertEqual(result.returncode, 4)
        self.assertFalse((self.tmp / "escape.v").exists())

    def test_a_listed_path_missing_from_the_archive_is_reported(self):
        path = self.fetched(design(paths=["rtl/tiny.v", "rtl/absent.v"]))
        result = self.corpus("fetch", "--manifest", str(path))
        self.assertEqual(result.returncode, 4)
        self.assertIn("rtl/absent.v", result.stderr)
        self.assertFalse(self.design_home().exists())

    def test_an_unreachable_url_is_a_fetch_error(self):
        entry = design(url="file:///nowhere/design.tar.gz", sha256="a" * 64)
        result = self.corpus("fetch", "--manifest", str(manifest(self.tmp / "m.toml", [entry])))
        self.assertEqual(result.returncode, 4)

    def test_verify_passes_after_a_fetch_and_fails_when_a_file_goes(self):
        path = self.fetched()
        self.corpus("fetch", "--manifest", str(path))
        self.assertEqual(self.corpus("verify", "--manifest", str(path)).returncode, 0)
        (self.design_home() / "rtl" / "tiny.v").unlink()
        result = self.corpus("verify", "--manifest", str(path))
        self.assertEqual(result.returncode, 4)
        self.assertIn("missing rtl/tiny.v", result.stderr)

    def test_verify_reports_a_modified_source(self):
        path = self.fetched(files=TINY)
        self.corpus("fetch", "--manifest", str(path))
        self.assertEqual(self.corpus("verify", "--manifest", str(path)).returncode, 0)
        (self.design_home() / "rtl" / "tiny.v").write_text("module tiny;\nwire w;\nendmodule\n", encoding="utf-8")
        result = self.corpus("verify", "--manifest", str(path))
        self.assertEqual(result.returncode, 4)
        self.assertIn("files have 3", result.stderr)

    def test_a_vendored_design_needs_no_download_and_is_left_alone(self):
        before = tree(REPO / "corpus" / "designs")
        result = self.corpus("fetch", "gate-counter")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(before, tree(REPO / "corpus" / "designs"))
        self.assertFalse((self.home / "designs").exists())
        self.assertEqual(self.corpus("verify", "gate-counter").returncode, 0)

    def test_fetch_writes_nothing_into_the_repository(self):
        before = {p: p.stat().st_mtime_ns for p in (REPO / "corpus").rglob("*")}
        path = self.fetched()
        self.corpus("fetch", "--manifest", str(path))
        self.assertEqual(before, {p: p.stat().st_mtime_ns for p in (REPO / "corpus").rglob("*")})

    def test_the_json_report_names_where_each_design_landed(self):
        path = self.fetched()
        result = self.corpus("fetch", "--manifest", str(path), "--json")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["tiny"], str(self.design_home()))


if __name__ == "__main__":
    unittest.main()
