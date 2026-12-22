"""The layout of a coverage table: its long cells in a block per row.

`docs/elaboration-coverage.md`, `docs/typing-coverage.md` and
`docs/name-resolution-coverage.md` each keep one table under `## The table`
with a row per section. The table holds the short cells the code is held to,
the section, its clauses and the status. The long cells, the rules, what is
left, the readers and the tests, are a block per row under the table: a
heading that names the row, and under a bold label per long column one
statement or one name a line, each a list item. A statement ends at a period
or a semicolon that outside code and outside parentheses is followed by a
space. The coverage tests in `iapyx/tests/` read a block where they read a
cell.

The layout was made once. The script stays for a branch that edited a row of
a document in the old layout and now conflicts with the new one: it converts
the branch's copy and the merge base's copy, and the three versions then
merge at the level of a line. With a path it reads that file and with none
standard input, and it writes the converted document to standard output:

    python3 tools/coverage_table_layout.py docs/name-resolution-coverage.md

A document whose table already holds only its short cells is returned as it
is. Standard library only.
"""

import argparse
import re
import sys

HEADING = "## The table"
STATEMENT_COLUMNS = ("Rules", "What is not elaborated", "What is not done", "What is not resolved")
NAME_COLUMNS = ("Tests", "Implemented by", "Read by")
LONG_COLUMNS = STATEMENT_COLUMNS + NAME_COLUMNS
TABLES = {
    ("Section", "Clauses", "Status", "What is not elaborated", "Tests"),
    ("Standard", "Section", "Rules", "Status", "What is not done", "Implemented by", "Tests"),
    ("Section", "Rules", "Status", "What is not resolved", "Read by", "Tests"),
}
SEPARATOR = re.compile(r"\|(\s*:?-+:?\s*\|)+")
NEXT_HEADING = re.compile(r"#{1,2}(\s|$)")


def unfenced(lines):
    """The lines outside every fenced block, as `(index, line)` pairs."""
    found = []
    fence = None
    for index, line in enumerate(lines):
        trimmed = line.lstrip()
        marker = ""
        for character in trimmed:
            if character not in "`~":
                break
            marker += character
        if len(marker) >= 3 and len(set(marker)) == 1:
            if fence == marker:
                fence = None
            elif fence is None:
                fence = marker
            continue
        if fence is None:
            found.append((index, line))
    return found


def cells(line):
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def statements(cell):
    """The statements of a cell: one ends at a period or a semicolon that,
    outside code and outside parentheses, is followed by a space."""
    found = []
    start = 0
    code = False
    depth = 0
    for at, character in enumerate(cell):
        if character == "`":
            code = not code
        elif code:
            continue
        elif character == "(":
            depth += 1
        elif character == ")":
            depth = max(depth - 1, 0)
        elif depth == 0 and character in ".;" and cell[at + 1 : at + 2] == " ":
            if cell[start : at + 1].strip():
                found.append(cell[start : at + 1].strip())
            start = at + 2
    if cell[start:].strip():
        found.append(cell[start:].strip())
    return found


def names(cell):
    """The names a cell lists at its commas, each a code span."""
    found = []
    for name in cell.split(","):
        name = name.strip().strip("`").strip()
        if name:
            found.append(f"`{name}`")
    return found


def convert(text):
    """The document with the long cells of its coverage table in a block per row."""
    lines = text.split("\n")
    outside = dict(unfenced(lines))
    starts = [index for index, line in outside.items() if line.strip() == HEADING]
    if not starts:
        return text
    start = starts[0]
    end = start + 1
    while end < len(lines) and not (end in outside and NEXT_HEADING.match(lines[end])):
        end += 1
    at = start + 1
    while at + 1 < end and not (
        at in outside and lines[at].lstrip().startswith("|") and SEPARATOR.fullmatch(lines[at + 1].strip())
    ):
        at += 1
    if at + 1 >= end:
        return text
    header = cells(lines[at])
    if not any(column in LONG_COLUMNS for column in header):
        return text
    if tuple(header) not in TABLES:
        raise ValueError(f"the table under `{HEADING}` is not one of the three coverage tables: {header}")
    rows = []
    last = at + 2
    while last < end and lines[last].lstrip().startswith("|"):
        row = cells(lines[last])
        if len(row) != len(header):
            raise ValueError(
                f"row {len(rows) + 1} of the table under `{HEADING}` has {len(row)} cells,"
                f" and its header {len(header)}"
            )
        rows.append(row)
        last += 1
    short = [index for index, column in enumerate(header) if column not in LONG_COLUMNS]
    key = header.index("Section") + 1
    table = ["| " + " | ".join(header[index] for index in short) + " |", "|" + "---|" * len(short)]
    table += ["| " + " | ".join(row[index] for index in short) + " |" for row in rows]
    blocks = []
    for row in rows:
        block = [f"### {' '.join(row[:key])}"]
        for index, column in enumerate(header):
            if column not in LONG_COLUMNS or not row[index]:
                continue
            listed = statements(row[index]) if column in STATEMENT_COLUMNS else names(row[index])
            block += ["", f"**{column}**", ""] + [f"- {item}" for item in listed]
        blocks.append("\n".join(block))
    return "\n".join(lines[:at] + ["\n".join(table) + "\n\n" + "\n\n".join(blocks)] + lines[last:])


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Move the long cells of a coverage table into a block per row."
    )
    parser.add_argument("path", nargs="?", help="the document; standard input when left out")
    arguments = parser.parse_args(argv)
    if arguments.path:
        with open(arguments.path, encoding="utf-8") as source:
            text = source.read()
    else:
        text = sys.stdin.read()
    sys.stdout.write(convert(text))
    return 0


if __name__ == "__main__":
    sys.exit(main())
