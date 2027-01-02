- A `default_nettype` directive written inside a design element is reported
  at the directive, with the element that holds it, and leaves the default
  net type as it was: it was read from where it stood. IEEE 1800-2017 §22.8
  keeps the directive outside of a module, an interface, a program, a
  package, a checker, a primitive and a configuration (§3.2), and IEEE
  1364-2005 §19.2 outside of a module definition, so a Verilog-2005 file
  still reads one inside a primitive or a configuration. Name resolution
  and elaboration make the report, and the command prints it once, in the
  included file or the macro that writes the directive. The parser now
  reads a SystemVerilog primitive through its optional `endprimitive` label.
  A directive before the label is inside the primitive. Icarus Verilog 13.0
  refuses the directive inside a module, an interface or a program and
  accepts it inside a package or a primitive; Verilator 5.054 accepts it
  inside each.
- The label after a SystemVerilog closing keyword is one identifier (IEEE
  1800-2017 A.1.2, A.5.1). `endmodule : m::other`, and the keyword in
  `endmodule : new`, were read as a label and are now syntax errors. The
  label of a constructor is still `new` (A.1.9).
