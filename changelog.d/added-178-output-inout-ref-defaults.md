- The default value of an `output`, an `inout` or a `ref` argument of a task
  or a function is read (IEEE 1800 §13.5.3), where each was reported as not
  elaborated yet. The default is lowered once per declaration, in the scope
  of the subroutine, as the default of an input is, and `Argument::default`
  holds it. A call that leaves the argument out passes it as its actual: by
  position, `t()`, with an empty argument, `t(, 2)`, or with an empty named
  one, `t(.o())`, in a process, in a task, in a function and through a
  hierarchy. A default a call passes is checked as an actual of its
  direction is, at the default: an `output` or an `inout` default shall be
  an lvalue and a `ref` default a variable, so a constant is an error. A
  default no call passes is not read. Icarus Verilog 13.0 refuses each such
  declaration as not yet supported and Verilator 5.054 refuses a call that
  leaves out an `output` default, where iapyx follows the standard;
  `docs/elaboration-coverage.md` records the disagreement.
