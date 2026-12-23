- A number with an exponent no longer takes a time unit: `x = 1e3ns;`,
  `localparam real P = 1E2ps;` and `assign #1e3ns a = b;` are syntax errors,
  as in Icarus Verilog and Verilator, where each was read as a time literal.
  The unit of a time literal follows an integer or a fixed-point number
  (IEEE 1800-2017 §5.8, A.8.4), and `1ns` and `2.1ms` read as before. The
  legal `#1e3ns = 1;`, a delay of `1e3` before an assignment to a variable
  `ns`, was refused and is now read.
