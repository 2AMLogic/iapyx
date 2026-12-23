- A constant function call that supplies an argument whose default value
  is no constant expression is refused: `localparam int Q = f(4, 9);` for
  `function automatic int f(input int a, input int b = v)`, where `v` is a
  variable of the module, and for `b = a + 1`. The call was evaluated, so
  `Q` was 9. A constant function may have default argument values, but any
  of them shall be a constant expression (IEEE 1800-2017 §13.4.3), one the
  call does not use included. Each is refused at the name in the default:
  `` `v` is a variable: a constant expression may only read parameters,
  localparams, specparams, genvars and the members of enums ``, and the
  same of `a`. The call that names its arguments, a later default, the
  default of a function another constant function calls, and a call in the
  operand of `&&` that is not read are refused the same way; in that
  operand an omitted default that names an argument is refused as a
  variable, `0 && f(7)` for `input int b = a`, where it was read with the
  value of the argument. A
  default that names a parameter, `b = K + 1`, is read, and so is one that
  reads the type of an argument and not its value. A call in the body of a
  constant function is held to the rule where the body reaches it, in the
  index of a select and in an operand the body itself skips,
  `return 0 && g(a);`, with the same answer for `f(1)` and `0 && f(1)`. In
  a call that is not read, a variable of the module in the index of a
  select, `return K[v];`, is refused where the body computes the index,
  where it was read. The call of a function declared `void` is refused as
  a branch of a conditional and as the operand of a cast, `1 ? h() : 0`
  and `int'(h())`, where no value is asked for as well (§13.4.1). A
  call in an arm a known condition does not take, one after a `return` or
  a `break` the function has taken, one read for its type alone, and one
  that runs are read as before. Icarus Verilog 13.0 refuses each of these
  calls. Verilator 5.054 refuses those a parameter initializer evaluates
  whose default names a variable of the module and those that use a `void`
  function for a value, and reads the others;
  `docs/elaboration-coverage.md` records where the references part.
