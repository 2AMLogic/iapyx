- Constant expressions now accept casts of unpacked arrays and structs to
  matching or equivalent types (IEEE 1800-2017 §6.22.2, §6.24.1). The casts
  `a_t'(b)` and `type(a)'(b)` apply the destination's bounds as an assignment
  does. A `const'` cast preserves the operand's value, including every element
  of a selected queue. The §6.24 row of `docs/typing-coverage.md` now lists
  the remaining gaps in bit-stream casts and casts between kinds of array.
