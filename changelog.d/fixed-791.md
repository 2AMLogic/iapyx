- A default argument that shares a name with an earlier argument and a
  module declaration now uses the earlier argument (IEEE 1800-2017
  §13.5.3, §23.9). With `localparam P = 6;` and
  `from_default(input int P = 2, input int b = P)`, a run-time call
  `from_default(7)` binds `b` to the supplied 7. A constant call reports
  the variable read at `P` in the default (§13.4.3). A default of
  `$bits(P)` reads the formal's type and is valid in either context.
  The type of a port follows the same rule in a constant call, which read
  the module's declaration there.
  Each call in a skipped operand checks its defaults with its own arguments,
  whether the operand or a function body makes the call. Typing a function
  body accepts a query such as `$size(q, x)` whose dimension is an argument.
