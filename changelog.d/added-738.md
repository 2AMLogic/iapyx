- A blocking and a nonblocking assignment and a variable initializer, at
  the module level, in a named block and in the header of a `for`, take a
  value assignment-compatible with the type of the target (IEEE 1800
  §6.22, §7.6), where a mismatch was read without a diagnostic. A scalar
  into an unpacked array, an unpacked array into a scalar and arrays of
  different lengths are errors at the value, in a statement and in an
  initializer. A slice of an unpacked array of fixed size has the type of
  the elements it takes. The value is typed by the typing layer's
  evaluator in the scope of the assignment, which also reports a type
  error inside the value that lowering does not, such as a select of a
  `real` or an unpacked array as an operand of a concatenation; a call
  the evaluator cannot read has the type its function returns. An
  unpacked array concatenation (§10.10), braces assigned to an unpacked
  array, is reported as not elaborated yet instead of being lowered as a
  concatenation of bits. With the pinned references, both refuse each
  mismatch above and read an element of an array into a scalar as
  elaboration does. Icarus Verilog 13.0 refuses a slice of an unpacked
  array and an assignment of a whole one, Verilator reads a slice of two
  elements into a scalar and an unpacked array as an operand of a
  concatenation, and Icarus Verilog 13.0 stops with an internal error on
  an unpacked array concatenation where Verilator reads it;
  `docs/elaboration-coverage.md` records each.
