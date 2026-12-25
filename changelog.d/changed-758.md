- The coverage tables of `docs/elaboration-coverage.md`,
  `docs/typing-coverage.md` and `docs/name-resolution-coverage.md` keep one
  row per section in the table under `## The table`: the section, its
  clauses and its status. What a row says beyond that, its rules, what is
  not read yet, the functions that read it and its tests, is in a block per
  row under the table, a statement or a name a line. Every statement and
  every test name stays, and the coverage tests read a block where they read
  a cell. Two changes to one section no longer rewrite the one line of its
  row, and where both append at one place they meet on those lines alone.
