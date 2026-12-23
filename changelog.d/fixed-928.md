- A generate `if`, `case` or `for` that stands directly in a module body,
  without `generate` and `endgenerate` around it, is now read as
  Verilog-2005 too. It was refused with `expected a module item`, where
  IEEE 1800 mode read it.
