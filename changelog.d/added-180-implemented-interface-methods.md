- A class that implements an interface class has a virtual method
  implementation of each pure virtual method of the interface class, its
  own or one inherited from a base class, and a virtual class that
  implements one defines or inherits a pure virtual method prototype or a
  virtual method implementation of each (IEEE 1800-2017 §8.26, §8.26.2,
  §8.26.7), where a class without one was read without a diagnostic. A
  subclass implements the interface classes its base classes implement. The
  report is at the interface class in the `implements` clause, and a class
  that implements one through a base class is reported at its own name. An
  inherited method that is not virtual provides no implementation, and a
  method written without the keyword in a class that overrides a virtual
  one stays virtual (§8.20). Verilator 5.054 reads an implementation
  written without the keyword, a property of the name, the methods of a
  parameterized interface class, and a virtual class that neither
  implements a method nor re-declares its prototype; Icarus Verilog 13.0
  reads no class, so those are checked against the standard alone.
