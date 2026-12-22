"""tools/coverage_table_layout.py: the long cells of a coverage table move
into a block per row, a statement or a name on each line, and nothing a row
says is lost. The short cells stay in the table, a document in the new layout
is returned as it is, and a table that is not one of the three coverage
tables is refused."""

import sys
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent

sys.path.insert(0, str(TOOLS))

from testsupport import load_module  # noqa: E402

LAYOUT = load_module("coverage_table_layout", TOOLS / "coverage_table_layout.py")

HEADER = "| Section | Clauses | Status | What is not elaborated | Tests |"
RULE = "|---|---|---|---|---|"
ROWS = [
    ("One", "IEEE §1", "done", "", "`tests/a.rs::one`, `tests/a.rs::two`"),
    ("Two, `x` and y", "IEEE §2", "partial", "`x` is read. `y. z` is not.", "`tests/a.rs::three`, tests/a.rs::four"),
]
TOTALS = "## Totals\n\n2 rows: 1 done, 1 partial, 0 not started.\n"
OLD = "# Coverage\n\n## The table\n\n" + "\n".join(
    [HEADER, RULE] + ["| " + " | ".join(row) + " |" for row in ROWS]
) + "\n\n" + TOTALS
NEW = """# Coverage

## The table

| Section | Clauses | Status |
|---|---|---|
| One | IEEE §1 | done |
| Two, `x` and y | IEEE §2 | partial |

### One

**Tests**

- `tests/a.rs::one`
- `tests/a.rs::two`

### Two, `x` and y

**What is not elaborated**

- `x` is read.
- `y. z` is not.

**Tests**

- `tests/a.rs::three`
- `tests/a.rs::four`

""" + TOTALS
TYPING = """## The table

| Standard | Section | Rules | Status | What is not done | Implemented by | Tests |
|---|---|---|---|---|---|---|
| IEEE §7 | One | A rule. Another. | partial | `x` | `read` | `tests/a.rs::one` |
"""
TYPING_IN_BLOCKS = """## The table

| Standard | Section | Status |
|---|---|---|
| IEEE §7 | One | partial |

### IEEE §7 One

**Rules**

- A rule.
- Another.

**What is not done**

- `x`

**Implemented by**

- `read`

**Tests**

- `tests/a.rs::one`
"""


def plain(words):
    """The words of a text without the backticks of code and the commas
    between the names of a cell."""
    return [word.strip("`,") for word in " ".join(words).split()]


class ConvertTest(unittest.TestCase):
    def test_each_long_cell_is_a_block_under_a_heading_that_names_its_row(self):
        self.assertEqual(LAYOUT.convert(OLD), NEW)

    def test_the_heading_of_a_block_runs_to_the_section_column(self):
        self.assertEqual(LAYOUT.convert(TYPING), TYPING_IN_BLOCKS)

    def test_nothing_a_row_says_is_lost(self):
        written = [line[2:] for line in LAYOUT.convert(OLD).splitlines() if line.startswith("- ")]
        said = []
        for _, _, _, left, tests in ROWS:
            said += [left] + tests.split(",")
        self.assertEqual(plain(written), plain(said))

    def test_a_statement_ends_at_a_period_or_a_semicolon_outside_code_and_parentheses(self):
        self.assertEqual(
            LAYOUT.statements("`a. b` c; (d; e) f. `g; h`; i. j"),
            ["`a. b` c;", "(d; e) f.", "`g; h`;", "i.", "j"],
        )

    def test_a_name_is_a_code_span(self):
        self.assertEqual(
            LAYOUT.names("`tests/a.rs::one`, tests/a.rs::two`, `f`"),
            ["`tests/a.rs::one`", "`tests/a.rs::two`", "`f`"],
        )

    def test_a_document_in_the_new_layout_is_returned_as_it_is(self):
        self.assertEqual(LAYOUT.convert(NEW), NEW)

    def test_a_document_without_the_heading_is_returned_as_it_is(self):
        document = "| Section |\n|---|\n| One |\n"
        self.assertEqual(LAYOUT.convert(document), document)

    def test_a_table_moved_below_the_next_heading_is_left_alone(self):
        document = "## The table\n\n## Archive\n\n" + OLD.split("## The table\n\n")[1]
        self.assertEqual(LAYOUT.convert(document), document)

    def test_a_fenced_table_is_not_the_coverage_table(self):
        fence = "```\n## The table\n\n| Section |\n|---|\n| fenced |\n```\n\n"
        converted = LAYOUT.convert(fence + OLD)
        self.assertTrue(converted.startswith(fence))
        self.assertIn(NEW, converted)

    def test_a_table_that_is_not_one_of_the_three_coverage_tables_is_refused(self):
        document = "## The table\n\n| Section | Tests |\n|---|---|\n| One | `tests/a.rs::one` |\n"
        with self.assertRaisesRegex(ValueError, "not one of the three coverage tables"):
            LAYOUT.convert(document)

    def test_a_row_with_another_number_of_cells_is_refused(self):
        document = OLD.replace("| One | IEEE §1 | done |", "| One | IEEE §1 |")
        with self.assertRaisesRegex(ValueError, "row 1 of the table under `## The table` has 4 cells, and its header 5"):
            LAYOUT.convert(document)


if __name__ == "__main__":
    unittest.main()
