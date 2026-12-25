- A parameter value assignment written inside a parameter override, the
  `#(8)` of the class type in `leaf #(.T(C#(8))) c ();` or of the class
  scope in `val #(.W(C#(8)::P)) h ();`, gives its values to the class it
  specializes and none to the instance (IEEE 1800-2017 §6.20.3, §8.25,
  §23.10). The overrides of an instance are the values of its own list:
  the instance recorded each nested value as a further override,
  `Instance::params`, and the hierarchy pass reported ``the parameter `T`
  is overridden twice``, ``too many parameter overrides: `leaf` takes at
  most 1`` or, for the named value of `C#(.N(8))`, ``no parameter named
  `N` in `leaf` ``, for text that holds no such error. A positional value
  of the class also took the place of the next positional override, so
  `two #(C#(8, 9), 5)` gave the second parameter 8, and name resolution,
  which reads the parameters of an instance from the same pass, gave the
  first type of `child #(.U(C#(t_t, s_t)::TD), .W(s_t))` to `W`.
  Verilator 5.054 accepts each form; Icarus Verilog 13.0 reads no class
  declaration and gives no verdict. A class type and a name in a class
  scope given to a parameter are reported as not elaborated yet, as
  before.
