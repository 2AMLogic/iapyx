"""Pinned archives for the tools: read the pin, download, verify, unpack.

tools/oracle/oracle and tools/conformance/conformance each read a pin file,
and tools/oracle/oracle, tools/corpus/corpus and tools/conformance/conformance
each fetch an archive at a pinned SHA-256 and trust nothing in it until the
digest matches. Both are written here, once. `pin_lines` yields the lines of
pins.toml and suite.toml that carry a section header or a `key = "value"`,
and each tool keeps its own rules for what they mean. `fetch` streams the URL
to `<name>.part`, hashes it, compares the digest with the pin and renames the
file only on a match; `extract` refuses an archive whose members could write
outside the destination before it unpacks anything. Each tool loads this
module by path and wraps `ArchiveError` in the error class and exit code of
its own. Standard library only, Python 3.8 or newer.
"""

import hashlib
import os
import re
import shutil
import tarfile
import urllib.error
import urllib.request
from pathlib import Path

TIMEOUT = 60
SECTION = re.compile(r"\[([A-Za-z0-9_-]+)\]")
ASSIGNMENT = re.compile(r'([A-Za-z0-9_-]+)\s*=\s*"([^"\\]*)"\s*(?:#.*)?')


class ArchiveError(Exception):
    """An archive could not be downloaded, is not the pinned one, or is
    unsafe to unpack. The message is the one the tool prints."""


def pin_lines(text):
    """Yield each line of a pin file that says something: its number from 1,
    its text stripped of surrounding whitespace, the name a `[section]` header
    carries or None, and the `key, value` of a `key = "value"` line or None.

    Blank lines and `#` comments are skipped. A value holds no quote or
    backslash and may be followed by a comment. A line that is neither a
    header nor an assignment is yielded with both None: the tool reading the
    file names the error and its exit code.
    """
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        header = SECTION.fullmatch(line)
        if header:
            yield lineno, line, header.group(1), None
            continue
        entry = ASSIGNMENT.fullmatch(line)
        yield lineno, line, None, entry.groups() if entry else None


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def fetch(dist, url, sha256, *, note, name=None, pin_file="pins.toml"):
    """The archive at `url`, in `dist`: the file already there when it hashes
    to `sha256`, else a download streamed to `<name>.part`, hashed, and
    renamed only when the digest matches. `note` hears when a download
    starts; `pin_file` is what the message says the digest was read from.
    """
    dist.mkdir(parents=True, exist_ok=True)
    target = dist / (name or url.rstrip("/").rsplit("/", 1)[-1])
    if target.is_file() and sha256_file(target) == sha256:
        return target
    note(f"downloading {url}")
    partial = target.with_name(target.name + ".part")
    try:
        response = urllib.request.urlopen(url, timeout=TIMEOUT)
        with response, open(partial, "wb") as out:
            shutil.copyfileobj(response, out)
    except (urllib.error.URLError, OSError) as err:
        raise ArchiveError(f"cannot download {url}: {err}") from err
    digest = sha256_file(partial)
    if digest != sha256:
        partial.unlink()
        raise ArchiveError(f"{url} has sha256 {digest}; {pin_file} says {sha256}")
    os.replace(partial, target)
    return target


def extract(archive, into, paths=None):
    """Unpack `archive` under `into` and return its one top-level directory.

    With `paths`, only the files under them, relative to that directory, are
    unpacked, and each must be in the archive. Nothing is unpacked unless the
    archive has exactly one top-level directory and no member whose name is
    absolute or climbs out of it with `..`.
    """
    prefixes = [Path(p) for p in paths or ()]
    with tarfile.open(archive) as tar:
        members = tar.getmembers()
        names = [Path(member.name) for member in members]
        for member, name in zip(members, names):
            if name.is_absolute() or ".." in name.parts:
                raise ArchiveError(f"{archive}: unsafe member {member.name}")
        tops = {name.parts[0] for name in names if name.parts}
        dirs = {
            name.parts[0]
            for member, name in zip(members, names)
            if member.isdir() or len(name.parts) > 1
        }
        if len(tops) != 1 or tops != dirs:
            raise ArchiveError(f"{archive}: expected exactly one top-level directory")
        root = next(iter(tops))
        wanted = []
        relatives = []
        for member, name in zip(members, names):
            relative = Path(*name.parts[1:])
            if prefixes and (not name.parts[1:] or member.isdir()):
                continue
            if not prefixes or any(
                relative == prefix or prefix in relative.parents for prefix in prefixes
            ):
                wanted.append(member)
                relatives.append(relative)
        for prefix in prefixes:
            if not any(r == prefix or prefix in r.parents for r in relatives):
                raise ArchiveError(f"{archive}: no {prefix} under {root}")
        if hasattr(tarfile, "data_filter"):
            tar.extractall(into, members=wanted, filter="data")
        else:
            tar.extractall(into, members=wanted)
    return into / root
