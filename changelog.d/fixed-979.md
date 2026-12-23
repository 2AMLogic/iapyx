- A constant function reads the label before a statement, `x: for (...)`, as
  the name of a block (IEEE 1800-2017 §9.3.5): a `disable x` in the statement
  ends it, for a label before any kind of statement, where it was refused with
  `` `disable` in a constant function must target an enclosing named block``.
- In a constant function, a `begin ... end` without a name that declares
  nothing, and a loop that declares no variable, no longer hide the name of a
  block inside them (§9.3.4). That name read as a value is an error, where a
  parameter of the same name was read instead, and so is a second block, a
  local variable or an argument of the name in one scope. The same function
  called from a process was refused before, as Icarus Verilog and Verilator
  refuse it.
