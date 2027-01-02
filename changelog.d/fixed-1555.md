- A trailing comma in an assignment pattern is a syntax error at the `}`
  after it: `'{1, 2,}`, `'{0: 1, 1: 2,}`, `pair_t'{1, 2,}` and
  `'{2{1, 2},}`, as a value and as the target of an assignment, were read as
  if the comma were not there (IEEE 1800-2017 Annex A.6.7.1).
