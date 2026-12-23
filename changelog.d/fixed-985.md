- An instance of a user-defined primitive takes a drive strength and a
  delay before its instances, `ud #1 u1 (o, x, y);` and
  `ud (strong0, strong1) #(1, 2) u1 (o, x, y);` (IEEE 1364-2005 and IEEE
  1800-2017 Annex A `udp_instantiation`), which were refused with
  ``expected `(`, found `1` ``. A delay that is an expression without
  parentheses, `ud #1 + 1 u1 (o, x, y);`, is reported there as it is for a
  gate. A `#( ... )` that is also the text of a module's parameter values
  stays one, `ud #(1) u1 (o, x, y);`. On an instance of a module, `#5`,
  `#(1:2:3)` and a drive strength are reported by elaboration; `#5` and
  `#(1:2:3)` as parameter values are not elaborated yet (#1016).
