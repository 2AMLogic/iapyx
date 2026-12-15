#!/usr/bin/env python3
"""List every IEEE VPI identifier that cocotb's VPI shim references.

Reads the VPI shim sources of a cocotb checkout (the files under
src/cocotb/share/lib/gpi/vpi/), strips comments and string literals, and
prints one `kind<TAB>name<TAB>files` line per identifier, sorted.

kinds:
  routine      vpi_* functions the shim calls and the simulator must define
  constant     vpiXxx / cbXxx macros: object types, properties, relationships,
               value formats, time types, flags, callback reasons
  struct       s_vpi_* / p_vpi_* / t_vpi_* and s_cb_data / p_cb_data types
  ctype        the vpiHandle typedef
  typedef      PLI_* scalar typedefs
  startup      the symbols a simulator or GPI_EXTRA looks for in a loaded module
  ext-constant macros defined by cocotb's own vpi_user_ext.h (used or unused)

usage: inventory.py <cocotb-checkout>
"""

import re
import sys

SHIM_FILES = [
    "src/cocotb/share/lib/gpi/vpi/VpiCbHdl.cpp",
    "src/cocotb/share/lib/gpi/vpi/VpiImpl.cpp",
    "src/cocotb/share/lib/gpi/vpi/VpiImpl.hpp",
    "src/cocotb/share/lib/gpi/vpi/VpiIterator.cpp",
    "src/cocotb/share/lib/gpi/vpi/VpiObj.cpp",
    "src/cocotb/share/lib/gpi/vpi/VpiSignal.cpp",
]
EXT_HEADER = "src/cocotb/share/include/vpi_user_ext.h"

PATTERNS = [
    ("routine", re.compile(r"\b(vpi_[a-z0-9_]+)\s*\(")),
    ("constant", re.compile(r"\b((?:vpi|cb)[A-Z][A-Za-z0-9]*)\b")),
    ("struct", re.compile(r"\b([spt]_(?:vpi|cb)_[a-z0-9_]+)\b")),
    ("ctype", re.compile(r"\b(vpiHandle)\b")),
    (
        "typedef",
        re.compile(
            r"\b(PLI_(?:INT32|UINT32|BYTE8|UBYTE8|INT16|UINT16|INT64|UINT64))\b"
        ),
    ),
    ("startup", re.compile(r"\b(vlog_startup_routines(?:_bootstrap)?)\b")),
]

# Names in the shim that look like routines but are cocotb's own functions.
NOT_ROUTINES = {"vpi_main"}


def strip(code):
    code = re.sub(r"/\*[\s\S]*?\*/", " ", code)
    code = re.sub(r"//[^\n]*", " ", code)
    code = re.sub(r'"(?:\\.|[^"\\\n])*"', " ", code)
    code = re.sub(r"'(?:\\.|[^'\\\n])*'", " ", code)
    return code


def main():
    root = sys.argv[1]
    found = {}
    shim_code = ""
    for rel in SHIM_FILES:
        with open(f"{root}/{rel}") as f:
            code = strip(f.read())
        shim_code += code + "\n"
        for kind, pat in PATTERNS:
            for name in pat.findall(code):
                if kind == "routine" and name in NOT_ROUTINES:
                    continue
                found.setdefault((kind, name), set()).add(rel.rsplit("/", 1)[-1])
        # GPI_ENTRY_POINT(cocotbvpi, ...) pastes the token cocotbvpi_entry_point
        for lib in re.findall(r"\bGPI_ENTRY_POINT\(\s*(\w+)", code):
            found[("startup", lib + "_entry_point")] = {rel.rsplit("/", 1)[-1]}
    with open(f"{root}/{EXT_HEADER}") as f:
        ext_header = f.read()
    for name in re.findall(r"^#define\s+(vpi[A-Za-z0-9_]+)", ext_header, re.MULTILINE):
        used = re.search(rf"\b{re.escape(name)}\b", shim_code) is not None
        found[("ext-constant", name)] = {
            EXT_HEADER.rsplit("/", 1)[-1] + ("" if used else " (defined, not used)")
        }
    for (kind, name), files in sorted(found.items()):
        print(f"{kind}\t{name}\t{','.join(sorted(files))}")


if __name__ == "__main__":
    main()
