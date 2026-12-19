import os
import re
import subprocess
import unittest

from support import ORACLE, ORACLE_DIR, load_oracle

REPO = ORACLE_DIR.parent.parent
REGISTER = "docs/sources.md"
REGISTER_HEADER = (
    "Source",
    "What it is",
    "Licence",
    "Access",
    "Read on",
    "Revision",
    "Spec",
)
NONE = "—"
INSTALLED = (".loom/", ".agents/", ".claude/", ".codex/")
# A specification records the revision of the source it was read from, not a
# run of the pinned binaries, so it may name any version.
SPEC_DOCS = "docs/specs/"
# A simulator's name and the version a run of it reported, as a document
# names them: `Verilator 5.054`, `Icarus Verilog version 13.0 (stable)`,
# `iverilog v13_0`. A name maps to the section of pins.toml that pins it.
NAMED_VERSION = re.compile(
    r"\b(verilator|icarus verilog|iverilog|vvp)`?\s*`?(?:version\s+)?"
    r"v?(\d+(?:[._]\d+)+)",
    re.IGNORECASE,
)
# Match code spans as a unit, and unwrap the innermost emphasis pairs in
# prose. [^\W_] is a word character other than an underscore delimiter.
INLINE_MARKDOWN = re.compile(
    r"(?<![\\`])(?P<ticks>`+)(?!`).*?(?<!`)(?P=ticks)(?!`)"
    r"|(?<![^\W_])(?<!\\)(?P<mark>\*+|_+)(?!\s)"
    r"(?P<text>(?:[^`*_]|(?<=[^\W_])_(?=[^\W_])"
    r"|(?<![\\`])(?P<inner_ticks>`+)(?!`).*?(?<!`)(?P=inner_ticks)(?!`))"
    r"+?(?<![\s\\]))"
    r"(?P=mark)(?![^\W_])"
)
CODE_FENCE = re.compile(r"^ {0,3}(`{3,}(?!`)(?=[^`]*$)|~{3,})(.*)")
QUOTE_PREFIX = re.compile(r"^ {0,3}> ?")
LIST_PREFIX = re.compile(r"^( {0,3}(?:[-+*]|[0-9]{1,9}[.)]))( +|$)")
PARAGRAPH_BREAK = re.compile(
    r"^ {0,3}(?:#{1,6}(?: |$)|(?:\* *){3,}$|(?:- *){3,}$|(?:_ *){3,}$)"
)
SETEXT_UNDERLINE = re.compile(r"^ {0,3}(?:=+|-+) *$")
PIN_OF = {
    "verilator": "verilator",
    "icarus verilog": "iverilog",
    "iverilog": "iverilog",
    "vvp": "iverilog",
}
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


def recorded_documents(tracked=None):
    """The documents that record oracle runs and so are read for a version
    other than the pin: the register, every README, and every document under
    `docs/` outside `docs/specs/`, each tracked by the repository and outside
    the installed Loom directories, by its path from the repository root.
    `tracked` is what `git ls-files` lists; a test may pass its own."""
    if tracked is None:
        listed = subprocess.run(
            ["git", "ls-files", "-z", "--", REGISTER, "*README.md", "docs/*.md"],
            cwd=str(REPO),
            check=True,
            capture_output=True,
        ).stdout
        tracked = listed.decode("utf-8").split("\0")
    return [
        path
        for path in tracked
        if path
        and not path.startswith(INSTALLED)
        and not path.startswith(SPEC_DOCS)
    ]


def cells(line):
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def is_separator(line):
    found = cells(line)
    return line.lstrip().startswith("|") and all(
        cell and set(cell) <= set("-:") for cell in found
    )


def register_without_revisions(text):
    """The register with the Revision cell removed from every row that
    records a revision read for a specification. That cell names the source a
    specification was written from, which need not be the version pins.toml
    pins for the oracle binaries. None when the register table is not found.
    """
    lines = text.split("\n")
    found = False
    index = 0
    while index + 1 < len(lines):
        if cells(lines[index]) == list(REGISTER_HEADER) and is_separator(
            lines[index + 1]
        ):
            found = True
            end = index + 2
            while end < len(lines) and lines[end].lstrip().startswith("|"):
                row = cells(lines[end])
                if len(row) == len(REGISTER_HEADER) and NONE not in (row[5], row[6]):
                    lines[end] = "|" + "|".join([*row[:5], "", row[6]]) + "|"
                end += 1
            index = end
        else:
            index += 1
    return "\n".join(lines) if found else None


def without_emphasis(line):
    # Each pass can expose an inner pair, as in **_Verilator_**.
    while True:
        unwrapped = INLINE_MARKDOWN.sub(
            lambda match: match["text"] or match[0], line
        )
        if unwrapped == line:
            return line
        line = unwrapped


def version_match_lines(text):
    """Unwrap prose emphasis while keeping code and line numbers intact."""
    containers = []
    fence = ""
    paragraph = False
    for line in text.split("\n"):
        content = line.expandtabs(4)
        # A list item continues by indentation. A quote requires its marker
        # on every code line. Leaving either container ends its fence.
        for index, indent in enumerate(containers):
            if indent is None:
                quote = QUOTE_PREFIX.match(content)
                if quote:
                    content = content[quote.end():]
                    continue
            elif content.startswith(" " * indent) or not content.strip():
                content = content[indent:]
                continue
            del containers[index:]
            fence = ""
            paragraph = False
            break

        # Inside a fence, a list or quote marker can be literal code.
        paragraph_break = False
        while not fence:
            if PARAGRAPH_BREAK.match(content) or (
                paragraph and SETEXT_UNDERLINE.match(content)
            ):
                paragraph_break = True
                break
            quote = QUOTE_PREFIX.match(content)
            item = LIST_PREFIX.match(content)
            if quote:
                containers.append(None)
                content = content[quote.end():]
            elif item:
                marker, spaces = item.groups()
                padding = len(spaces) if 1 <= len(spaces) <= 4 else 1
                indent = len(marker) + padding
                containers.append(indent)
                content = content[indent:]
            else:
                break
            paragraph = False

        marker = CODE_FENCE.match(content)
        if fence or marker:
            if not fence:
                fence = marker[1]
            elif marker and marker[1].startswith(fence) and not marker[2].strip():
                fence = ""
            paragraph = False
            yield line
        elif not paragraph and content.startswith("    "):
            yield line
        else:
            # Indentation can continue a paragraph without opening code.
            paragraph = bool(content.strip()) and not paragraph_break
            yield without_emphasis(line)


def version_problems(relative, text, pins):
    """Where a document names a run of a simulator at a version other than
    its pin, one `path:line: ...` string per naming."""
    if relative == REGISTER:
        text = register_without_revisions(text)
        if text is None:
            return [f"{relative}: no table with the header {list(REGISTER_HEADER)}"]
    problems = []
    for number, line in enumerate(version_match_lines(text), 1):
        for name, version in NAMED_VERSION.findall(line):
            tool = PIN_OF[name.lower()]
            if version.replace("_", ".") != pins[tool]["version"]:
                problems.append(
                    f"{relative}:{number}: names a run of {name} {version};"
                    f" pins.toml pins {tool} {pins[tool]['version']}"
                )
    return problems


def recorded_problems(documents, text_of, pins):
    """Where the documents, read through `text_of`, name a run of a
    simulator at a version other than its pin."""
    problems = []
    for relative in documents:
        problems.extend(version_problems(relative, text_of(relative), pins))
    return problems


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

    def test_an_unknown_key_is_checked_after_the_whole_file_so_a_later_line_wins(self):
        broken = (VALID + "[iverilog]\n").replace("\n\n", '\nflags = "--foo"\n\n')
        with self.assertRaisesRegex(self.error, r"line 11: duplicate \[iverilog\]"):
            self.load(broken)

    def test_of_two_lines_it_cannot_read_the_first_is_reported(self):
        broken = VALID.replace('version = "12.0"', "version = 12.0").replace(
            'version = "5.000"', "version = 5.000"
        )
        with self.assertRaisesRegex(self.error, "line 2: expected"):
            self.load(broken)

    def test_a_line_it_cannot_read_is_reported_before_a_duplicate_section_below_it(self):
        broken = VALID.replace('version = "12.0"', "version = 12.0") + "[iverilog]\n"
        with self.assertRaisesRegex(self.error, "line 2: expected"):
            self.load(broken)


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


class RecordedVersionTest(unittest.TestCase):
    PINS = {"iverilog": {"version": "13.0"}, "verilator": {"version": "5.054"}}
    HEADER = (
        f"| {' | '.join(REGISTER_HEADER)} |\n|{'---|' * len(REGISTER_HEADER)}\n"
    )
    ROW = (
        "| [Verilator](https://github.com/verilator/verilator)"
        " | Read for the scheduling specification | MIT | spec route only"
        " | 2026-12-15 | `v5.050`, commit `848d926` |"
        " [scheduling.md](specs/scheduling.md) |\n"
    )

    def test_a_run_named_at_the_pinned_versions_passes(self):
        for text in (
            "Run with Verilator 5.054 and Icarus Verilog 13.0 (stable).\n",
            "`Icarus Verilog version 13.0 (stable) (v13_0)` and"
            " `Verilator 5.054 2026-11-01`.\n",
            "iverilog v13_0 and verilator V5.054\n",
            "| Simulators run | Icarus Verilog 13.0 (stable), Verilator 5.054 |\n",
        ):
            with self.subTest(text=text):
                self.assertEqual(version_problems("README.md", text, self.PINS), [])

    def test_a_run_named_at_another_version_fails_naming_the_file_and_line(self):
        self.assertEqual(
            version_problems(
                "README.md", "Run on Monday.\nwith Verilator 5.050.\n", self.PINS
            ),
            [
                "README.md:2: names a run of Verilator 5.050;"
                " pins.toml pins verilator 5.054"
            ],
        )
        self.assertEqual(
            version_problems(
                "iapyx/README.md", "Icarus Verilog version 12.0\n", self.PINS
            ),
            [
                "iapyx/README.md:1: names a run of Icarus Verilog 12.0;"
                " pins.toml pins iverilog 13.0"
            ],
        )
        for text in (
            "Verilator **5.050**\n",
            "Verilator *5.050*\n",
            "Verilator _5.050_\n",
            "Verilator __5.050__\n",
            "**Verilator** 5.050\n",
            "_Verilator_ 5.050\n",
            "**_Verilator_** _**5.050**_\n",
            "`Verilator` **5.050**\n",
            "**`Verilator`** 5.050\n",
            "`Verilator 5.050`\n",
        ):
            with self.subTest(text=text):
                self.assertEqual(
                    version_problems(
                        "README.md", "Run on Monday.\n" + text, self.PINS
                    ),
                    [
                        "README.md:2: names a run of Verilator 5.050;"
                        " pins.toml pins verilator 5.054"
                    ],
                )
        self.assertEqual(
            version_problems(
                "README.md",
                "```text\nVerilator 5.050\n```\nIcarus **Verilog** 12.0\n",
                self.PINS,
            ),
            [
                "README.md:2: names a run of Verilator 5.050;"
                " pins.toml pins verilator 5.054",
                "README.md:4: names a run of Icarus Verilog 12.0;"
                " pins.toml pins iverilog 13.0",
            ],
        )
        for text in ("iverilog v12_0\n", "iverilog **v12_0**\n"):
            with self.subTest(text=text):
                self.assertEqual(
                    version_problems("README.md", text, self.PINS),
                    [
                        "README.md:1: names a run of iverilog 12_0;"
                        " pins.toml pins iverilog 13.0"
                    ],
                )
        report = "Tested with Verilator **5.050**.\n"
        for text, number in (
            ("- ```sh\n  make test\n  ```\n\n" + report, 5),
            ("- ```sh\n  make test\n\n" + report, 4),
            ("> ```sh\n> make test\n\n" + report, 4),
            ("Tested with\n    Verilator **5.050**.\n", 2),
            ("    Verilator 5.050\n", 1),
            ("> ```text\n> Verilator 5.050\n> ```\n", 2),
        ):
            with self.subTest(text=text):
                self.assertEqual(
                    version_problems("README.md", text, self.PINS),
                    [
                        f"README.md:{number}: names a run of Verilator 5.050;"
                        " pins.toml pins verilator 5.054"
                    ],
                )

    def test_a_version_that_is_not_a_run_passes(self):
        for text in (
            "cocotb 2.1.0 from PyPI\n",
            "~/.cache/iapyx/oracle/iverilog-12.0/bin/iverilog\n",
            "iverilog -g2012 -o p.vvp p.v && vvp -n p.vvp\n",
            "https://github.com/verilator/verilator/archive/refs/tags/v5.056.tar.gz\n",
            "IEEE 1364-2005 and cocotb 2.1 Python API\n",
            "Find cached archives with `ls verilator*5.050*.tar.gz`.\n",
            "verilator*5.050*.tar.gz\n",
            "_verilator 5.050\n",
            "Run _verilator 5.050 with _cached archives_.\n",
            "Run `_verilator 5.050` or `_verilator_ 5.050`.\n",
            "**Run `ls *verilator* 5.050`.**\n",
            "```sh\nls *verilator* 5.050\n```\n",
            "    ls *verilator* 5.050\n",
            "Search the cache\n-\n    ls *verilator* 5.050\n",
            "> ```sh\n> ls *verilator* 5.050\n> ```\n",
            "1. > ~~~sh\n   > ls *verilator* 5.050\n   > ~~~\n",
            "- Search the cache:\n\n      ls *verilator* 5.050\n",
        ):
            with self.subTest(text=text):
                self.assertEqual(version_problems("README.md", text, self.PINS), [])

    def test_the_register_may_record_a_revision_read_at_another_version(self):
        register = self.HEADER + self.ROW
        self.assertEqual(version_problems(REGISTER, register, self.PINS), [])
        elsewhere = self.ROW.replace(
            "the scheduling specification",
            "the scheduling specification, probed on Verilator 5.050",
        )
        self.assertEqual(
            version_problems(REGISTER, self.HEADER + elsewhere, self.PINS),
            [
                f"{REGISTER}:3: names a run of Verilator 5.050;"
                " pins.toml pins verilator 5.054"
            ],
        )
        in_revision = self.ROW.replace("`v5.050`", "Verilator `v5.050`")
        self.assertEqual(
            version_problems(REGISTER, self.HEADER + in_revision, self.PINS), []
        )
        # A Revision with no specification is not a record of a revision read.
        no_spec = in_revision.replace("[scheduling.md](specs/scheduling.md)", NONE)
        self.assertEqual(
            version_problems(REGISTER, self.HEADER + no_spec, self.PINS),
            [
                f"{REGISTER}:3: names a run of Verilator 5.050;"
                " pins.toml pins verilator 5.054"
            ],
        )
        self.assertEqual(
            version_problems(REGISTER, "# Sources\n", self.PINS),
            [f"{REGISTER}: no table with the header {list(REGISTER_HEADER)}"],
        )

    def test_a_document_under_docs_is_read_and_a_specification_is_not(self):
        self.assertEqual(
            recorded_documents(
                [
                    "README.md",
                    "iapyx-value/README.md",
                    "docs/sources.md",
                    "docs/vpi.md",
                    "docs/specs/README.md",
                    "docs/specs/scheduling.md",
                    ".loom/README.md",
                    "",
                ]
            ),
            ["README.md", "iapyx-value/README.md", "docs/sources.md", "docs/vpi.md"],
        )
        texts = {
            "docs/vpi.md": "Verilator 5.050 returns the iterator.\n",
            "docs/specs/scheduling.md": "Verilator 5.050 does not accept it.\n",
        }
        self.assertEqual(
            recorded_problems(
                recorded_documents(list(texts)), texts.__getitem__, self.PINS
            ),
            [
                "docs/vpi.md:1: names a run of Verilator 5.050;"
                " pins.toml pins verilator 5.054"
            ],
        )

    def test_the_register_every_readme_and_every_doc_name_the_pinned_versions(self):
        pins = load_oracle().load_pins(
            (ORACLE_DIR / "pins.toml").read_text(encoding="utf-8")
        )
        documents = recorded_documents()
        self.assertIn(REGISTER, documents)
        self.assertIn("README.md", documents)
        self.assertIn("docs/vpi.md", documents)
        self.assertNotIn(".loom/README.md", documents)
        self.assertNotIn("docs/specs/scheduling.md", documents)
        self.assertEqual(
            recorded_problems(
                documents, lambda relative: pinned_text(REPO / relative), pins
            ),
            [],
        )
