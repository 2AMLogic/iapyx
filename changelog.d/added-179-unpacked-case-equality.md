- `===` and `!==` compare two values of one unpacked type, a fixed-size
  array, an unpacked struct, a dynamic array, a queue or an associative
  array, in a constant expression and in a constant function (IEEE
  1800-2017 §11.2.2, §11.4.5), where they were reported as needing integral
  or real operands. An `x` or a `z` bit matches the same bit alone, so the
  result is known; Verilator 5.054 reads `x` as 0.
