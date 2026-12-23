- A default value of a constant function that names a genvar of the module
  or an argument declared after it is refused in words that name the rule.
  For `genvar gi;` beside `function automatic int f(input int a, input int
  b = gi); return b; endfunction`, the calls `f(4)`, `0 && f(4)` and
  `f(4, 9)` said `` `gi` is not a name this scope knows ``; each now says
  `` `gi` names a genvar outside its generate loop and cannot be used as a
  value ``, as a process that reads the genvar does, and a genvar read in
  the body of a constant function is refused the same way. For
  `f(input int a = b, input int b = 2)`, the calls `f()`, `f(.b(3))`,
  `f(1)` and `f(1, 2)` said the same of `b`; each now says `` `b` is used
  before its declaration: the default of argument `a` reads an argument
  declared after it (IEEE 1800-2017 §6.5) ``. Every call is still refused,
  at the same name. A name nothing declares is still a name the scope does
  not know, an argument declared after the default whose name the module
  declares is still read there, and a genvar read outside a constant
  function keeps its words. Icarus Verilog 13.0 refuses each of these
  calls. Verilator 5.054 refuses the genvar and the call that uses the
  default naming a later argument, and reads the call that supplies it;
  `docs/elaboration-coverage.md` records where the references part.
