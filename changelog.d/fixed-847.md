- The type of an argument of a task or a function can read the type of an
  argument declared before it (IEEE 1800-2017 §13.3, §13.4, §20.6.2):
  `function automatic int f(input int a, input logic [$bits(a)-1:0] b = 0)`
  was refused with `` `a` is not a name this scope knows ``, in a constant
  call and where the call runs, in a task and in a non-ANSI declaration.
  `b` is 32 bits wide in each, as Icarus Verilog 13.0 and Verilator 5.054
  read it, and also where the module declares an `a` of its own and the call
  runs, which gave `b` the width of the module's `a` with no diagnostic. A
  port type that reads the value of an argument, `[a-1:0]`, is still
  refused, as both references refuse it, and the diagnostic now says that
  `a` is a variable.
