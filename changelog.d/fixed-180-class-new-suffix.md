- The parser now reports a member, method or select written after a typed
  constructor call (`C::new().a`, `C::new()[0]`, `super.new().a`,
  `T::new().a`), at the `.` or the `[` (IEEE 1800-2017 A.2.4, A.8.2, A.8.4).
  Before, the suffix was read, and name resolution reported a member of a
  one-bit value or nothing at all. `c = C::new;` and `c = C::new();` are
  unchanged. Verilator and Icarus Verilog refuse these suffixes at syntax.
