- A parameter port with neither a type nor a default value, `#(parameter U)`,
  is declared in the scope by its name, with no value and no type until an
  instance overrides it (IEEE 1800-2017 §A.1.3.1, §6.20.1), where it was
  reported as not supported yet at its name. Each read of it, of its value as
  of its type, is an error at the name: an instance gives it both. With an
  override, the elaborator gives it the type and the value of the override,
  as Icarus Verilog 13.0 and Verilator 5.054 do; each refuses the instance
  that gives it none, as the elaborator does.
