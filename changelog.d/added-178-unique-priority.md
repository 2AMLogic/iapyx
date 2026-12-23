- The `unique`, `unique0` and `priority` written before an `if` or a
  `case` statement are elaborated as the statement's qualifier (IEEE
  1800-2017 §12.4.2, §12.5.3), where they were reported as not elaborated
  yet; the statement is lowered as it is without one.
