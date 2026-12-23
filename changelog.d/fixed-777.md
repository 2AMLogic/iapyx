- A decimal number that mixes a digit with `x` or `z`, such as `8'd1x`,
  `8'dx1` and `8'd1z`, and a based number whose value has no digit, such as
  `8'h_`, are errors wherever they are written (IEEE 1364-2005 §2.5.1 and
  Annex A.8.7; IEEE 1800-2017 §5.7.1). Each was refused in a parameter, a
  generate condition, a variable initializer and a procedural assignment,
  and read without a diagnostic in a net declaration assignment, a
  continuous assignment, a condition, a case item, a system task argument,
  a delay, a port connection, an operand of an operator and a gate
  terminal; `8'h_` was also read as 0 in a range bound. An unsized based
  number whose digits need more than 1048576 bits is an error in those
  places as well, where its low 1048576 bits were kept without a
  diagnostic. Elaboration now reads the size, the base and the digits of
  an integer literal with one reader in every place. A literal of size
  zero draws its error alone, where a warning that it has more digits than
  its size keeps followed it, and a literal that is refused holds a zero,
  where one wider than 1048576 bits held its low digits. Icarus Verilog
  13.0 and Verilator 5.054 refuse each of the four literals named here in
  every one of those places.
