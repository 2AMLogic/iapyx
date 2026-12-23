- A comma that ends the list of arguments of a call in a constant
  expression is an argument the call leaves out, as a statement reads it
  (IEEE 1800 A.6.10), where the typing layer counted none and accepted
  `f(5, 6, 7,)` for a function of three arguments, in a parameter
  initializer, in an arm that is not run and inside a constant function
  alike. After the last argument the function takes, the comma is an error
  at the call. Before it, the argument left out takes the default of its
  port, as `f(5, 6,)` does in a statement, and is an error when the port
  has none. After a named argument, the comma is an error at the comma.
  Icarus Verilog and Verilator refuse and accept the same calls; on the
  shorter named form, `f(.a(5), .b(6),)`, where they disagree, elaboration
  refuses it as a statement does, and the disagreement is recorded in
  `docs/elaboration-coverage.md`.
