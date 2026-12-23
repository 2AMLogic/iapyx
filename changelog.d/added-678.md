- An unpacked array parameter can use a type key in an assignment pattern.
  For example, `localparam int A[1:0] = '{int: 7};` gives both elements 7.
  The evaluator that reads patterns for locals in constant functions now
  also reads parameter defaults and instance overrides (IEEE 1800-2017 §10.9).
- Parameter assignment pattern entries can use `$shortrealtobits` and
  `$bitstoshortreal` to convert between a `shortreal` and its 32 bits.
