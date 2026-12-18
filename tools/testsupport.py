"""Archive fixtures and module loading for the tools' tests.

The tool scripts sit where the import system cannot reach them, with no `.py`
suffix or under a directory whose name has a dash, so a test that needs one,
or a module the tests share, loads it by path. The loader is the one the tools
themselves use, `load_module` of tools/module_loader.py, on hand here beside
`load_fixture`, which loads tools/corpus_fixture.py that way. A test reaches
this module by putting tools/ on `sys.path` first, since unittest's discovery
puts only the directory it starts from there. Standard library only.
"""

import hashlib
import io
import tarfile
from pathlib import Path

from module_loader import load_module

TOOLS = Path(__file__).resolve().parent


def tar_gz(path, members):
    """Write a tar.gz and return its path and SHA-256 hex digest.

    Map each member name to UTF-8 text, a (mode, text) pair, or None for a directory.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    with tarfile.open(path, "w:gz") as tar:
        for name, member in members.items():
            info = tarfile.TarInfo(name)
            if member is None:
                info.type = tarfile.DIRTYPE
                tar.addfile(info)
                continue
            if isinstance(member, tuple):
                info.mode, member = member
            data = member.encode("utf-8")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    return path, hashlib.sha256(path.read_bytes()).hexdigest()


def load_fixture():
    """tools/corpus_fixture.py, loaded as a module: the corpus fixtures the
    tools' tests share."""
    return load_module("corpus_fixture", TOOLS / "corpus_fixture.py")
