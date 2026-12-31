- The predicate of a conditional operator reads `matches` and terms joined by
  `&&&` (IEEE 1800-2017 §12.6.3), and so does the condition of an `if` in a
  constant function for `&&&` without a `matches`. The variables of a pattern
  are read by the later terms and the first branch.
