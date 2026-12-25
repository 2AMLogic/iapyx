- Two type references are now compared by `===` and `!==` as by `==` and
  `!=`, and a `case` whose selector and items are all type references is
  read, as a generate construct and in a constant function:
  `case (type(bus_t)) type(bit [12:0]): ...` takes the first item whose type
  matches (IEEE 1800-2017 §6.23, whose example it is). Each was reported as
  an error of the program. A type reference beside a value in a `case` stays
  an error, and is now one in a generate `case` where an earlier item
  matches, which was read without a diagnostic. Verilator 5.054 selects the
  same items; Icarus Verilog 13.0 does not parse a type reference.
