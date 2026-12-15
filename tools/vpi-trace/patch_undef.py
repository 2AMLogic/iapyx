#!/usr/bin/env python3
"""Rename the undefined vpi_* imports of a copied shared object to xpi_*.

Edits bytes in .dynstr in place (same length), so the copy binds its VPI calls
to the tracer's xpi_* exports instead of the simulator's vpi_* exports. Refuses
if any other symbol shares a target's string (a suffix of it).

usage: patch_undef.py <copied .so> [prefix]
"""

import struct
import sys

path = sys.argv[1]
prefix = sys.argv[2] if len(sys.argv) > 2 else "x"
with open(path, "rb") as f:
    data = bytearray(f.read())

e_shoff = struct.unpack_from("<Q", data, 0x28)[0]
e_shentsize, e_shnum, e_shstrndx = struct.unpack_from("<HHH", data, 0x3A)


def section(i):
    name, _typ, _flags, _addr, offset, size = struct.unpack_from(
        "<IIQQQQ", data, e_shoff + i * e_shentsize
    )
    return name, offset, size


def cstr(off):
    return data[off : data.index(0, off)].decode()


shstr = section(e_shstrndx)[1]
dynsym = dynstr = None
for i in range(e_shnum):
    name, offset, size = section(i)
    n = cstr(shstr + name)
    if n == ".dynsym":
        dynsym = (offset, size)
    elif n == ".dynstr":
        dynstr = (offset, size)
assert dynsym and dynstr, "no dynamic symbol table"

syms = []
for i in range(dynsym[1] // 24):
    st_name, _info, _other, st_shndx = struct.unpack_from(
        "<IBBH", data, dynsym[0] + i * 24
    )
    syms.append((st_name, st_shndx))
names = {off: cstr(dynstr[0] + off) for off, _ in syms}

targets = [off for off, shndx in syms if shndx == 0 and names[off].startswith("vpi_")]
for off in targets:
    for other, _ in syms:
        assert not off < other <= off + len(names[off]), (
            f"{names[other]!r} shares the string of {names[off]!r}"
        )
for off in targets:
    data[dynstr[0] + off] = ord(prefix)
with open(path, "wb") as f:
    f.write(data)
renamed = " ".join(sorted(names[o] for o in targets))
print(f"renamed {len(targets)} undefined vpi_* imports to {prefix}pi_*: {renamed}")
