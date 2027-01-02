- An assignment pattern is read as the target of an assignment, alone or
  after its type: `'{a, b} = c;`, `a_t'{a, b} <= c;` and
  `assign a_t'{a, b} = c;` (IEEE 1800-2017 §10.9, Annex A.6.7.1 and A.8.5),
  where each was a syntax error and recovery read the braces as a
  concatenation and the type as a task. A constant function writes through
  one, each member taking the element at its position, and the typing layer
  reports what §10.9 refuses at the member, the pattern or the value: a key,
  a replication, an empty list, another count, a member that is no variable
  or has no bit-stream type, one that cannot take its element, has another
  number of bits or would drop some of them, and a value the type before the
  pattern cannot take.
  Elaboration reports a pattern target in a process or a continuous
  assignment as not elaborated yet, at the pattern.
