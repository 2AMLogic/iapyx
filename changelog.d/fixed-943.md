- An operator with a string literal as its left operand is elaborated, and
  so is a unary operator over a string literal: `y = "a" + v;`,
  `b = "abc" == v;`, `b = "abc" < v;`, `b = "a" && v;`, `y = "a" + v + w;`
  and `y = -"a";`, with `+`, `~`, `!` and `&` as with `-`. Each was reported
  as `a binary operator` or `a unary operator` that `is not elaborated yet`,
  where the same operator with the literal on its right, `y = v + "a";`, was
  read. The literal is the constant of its characters (IEEE 1800-2017 §5.9,
  §11.10) and each statement prints as it is written. Icarus Verilog 13.0
  and Verilator 5.054 read every form, and print the same for it as for the
  operator over the number of the literal's characters.
