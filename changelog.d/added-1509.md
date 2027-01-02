- An assignment pattern that takes a fixed-size unpacked array apart is
  elaborated as the target of a blocking, nonblocking or continuous
  assignment: `'{a, b} = c;`, `a_t'{a, b} <= c;` and
  `assign a_t'{a, b} = c;` (IEEE 1800-2017 §10.9, Annex A.8.5). The value is
  read once, before any target is written. What §10.9 refuses is reported as
  it is in a constant function, and so are a continuous pattern that mixes
  nets with variables and a process that writes a net through one. A packed
  or structure value, a concatenation as a member, `force` and an output
  port connection are still reported as not elaborated yet.
