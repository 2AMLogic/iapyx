- A parameter declared `shortreal` keeps that element through elaboration
  (IEEE 1800-2017 §6.3.3, §6.20.2), where the keyword was read as `real`:
  the design lists it as `shortreal`, `type(p) == type(shortreal)` is true
  of it, and its value is rounded to single precision as a `shortreal`
  variable's is: once, from the value it is given, as the cast
  `shortreal'(...)` rounds it, so an integral value or a string is not
  rounded to a `real` on the way. The same holds for an element of an
  array of them, for a parameter whose type is a type parameter given
  `shortreal`, and for an instance override. A `realtime` parameter is
  listed as `realtime` and still matches `type(real)` and `type(realtime)`
  (§6.22.1), and a `real` parameter is not a `shortreal`. The public
  `iapyx::elab::ParamType::Real` now carries the element it names:
  `ParamType::Real(Element)`. No reference separates the two types:
  Verilator 5.054 promotes `shortreal` to `real` and Icarus Verilog 13.0
  refuses an unpacked array parameter, so this is read from the standard.
