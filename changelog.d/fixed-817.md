- A constant function call that leaves out an argument whose default value
  names an earlier argument, `localparam int Q = f(4);` for `function
  automatic int f(input int a, input int b = a + 1)`, is refused at the
  name in the default: `` `a` is a variable: a constant expression may only
  read parameters, localparams, specparams, genvars and the members of
  enums ``. The call was evaluated with what it bound to the argument, so
  `Q` was 5. A default value of a constant function shall be a constant
  expression (IEEE 1800-2017 §13.4.3), and an argument is a variable of the
  function, none of the operands §11.2.1 gives one, whatever constant the
  call bound to it. The call that names its argument, `f(.a(4))`, a later
  default that reads an argument the call supplies, and the default of a
  function another constant function calls are refused the same way. A
  default that names a parameter, `b = K + 1`, is read as before, and so
  is one that reads the type of an argument and not its value, `b =
  $bits(a)`. The same function called where the call runs, `int x = f(4);`
  in a task, and a call read for its type alone, `$bits(f(4))` there, are
  read as before. Icarus Verilog 13.0 and Verilator 5.054 both refuse the
  parameter; Verilator reads the default of a function another constant
  function calls, which `docs/elaboration-coverage.md` records.
