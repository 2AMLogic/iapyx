- The parser diagnoses mixed keyed and positional assignment pattern entries
  (IEEE 1800-2017 Annex A.6.7.1) and misplaced dynamic array allocations
  (§7.5.1), including in branches that never execute. An allocation may
  initialize a variable or appear directly after `=` in a blocking assignment.
