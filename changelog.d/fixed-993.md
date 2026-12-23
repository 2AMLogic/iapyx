- A member read on an untyped formal argument of a `let`, a property, a
  sequence or a checker is no longer refused: `let f(a) = a.x;`,
  `let f(untyped a) = a.x;`, `property p(b)` reading `b.x` and `checker k(a)`
  reading `a.x` resolve with no diagnostic, where each was reported as a
  member no variable has. The formal has the type of the actual at each use
  (IEEE 1800-2017 §11.12, §16.8, §16.12, §17.2); Verilator 5.054 accepts
  the two `let` forms. A formal that writes a type keeps its members, and
  `T a, b` gives `b` the type `T` in a property and in a sequence. The port
  list of a `let` is read by its own rule (§A.2.11): `let f(untyped a)`
  parses, where it was a syntax error, and a direction, `const ref` included,
  or a `var` before the name of a formal is reported once. The member is not checked against the actual of
  a use, which `docs/name-resolution-coverage.md` lists under what is not
  resolved.
