- A type query of a function a generate block declares, `logic
  [$bits(f())-1:0] w;` in the block or in a task of the block, elaborates:
  the query reads the type the function returns and calls nothing (IEEE
  1800-2017 §20.6.2, §11.2.1), where it was refused with `a constant
  function may not be declared inside a generate block`, the rule §13.4.3
  gives a function a constant expression calls. The same holds for the
  query in the value of a parameter, in an operand a conditional leaves or
  a logical operator skips, and for the operand of a type reference. A
  call of the function for a value is still that error at the call, and a
  function a query names is still checked. When its body or a default
  argument calls another function, that function can read parameters of
  its own generate block (IEEE 1800-2017 §23.9). Icarus Verilog 13.0 and
  Verilator 5.054 both elaborate the query, as recorded in
  `docs/elaboration-coverage.md`.
