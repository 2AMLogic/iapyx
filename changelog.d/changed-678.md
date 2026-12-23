- A rejected parameter assignment pattern now reports the typing evaluator's
  diagnostic at the offending entry or pattern. A duplicate index, for
  example, names the index and the declared array type. For a numeric array
  parameter the 2^20-bit limit applies to each word. A string array pattern
  counts all elements toward the same 2^20-bit limit.
- When a parameter pattern supplies a whole unpacked row, its element type
  must be equivalent to the destination element type. A row of bytes
  can no longer initialize a row of ints, or vice versa.
- A fully covered string array parameter type-checks its unused `default`.
  An X or Z bit is diagnosed when the default supplies an element.
