- A `.*` port connection over an input that declares a default, `input
  logic b = 1'b0`, is refused no more where the instantiating scope has no
  object of its name: the port takes its default, and elaboration and name
  resolution report nothing (IEEE 1800-2017 §23.3.2.4), as Icarus Verilog
  13.0 reads it, where Verilator 5.054 refuses the missing name. A port
  with no default is still reported under `.*`, and so is an implicit
  `.name` connection whose name is missing, the default written or not.
