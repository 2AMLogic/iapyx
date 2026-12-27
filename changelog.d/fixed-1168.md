- An assignment to a local destination with more selects than it has
  dimensions is an error at the target, where it was accepted with no
  diagnostic: `pk[1][2][0] = 1'b1;` for `logic [1:0][3:0] pk`, in a blocking
  and a nonblocking assignment, in a concatenation, in an operator assignment
  and an increment, under `force`, in a continuous assignment, and with a
  part select past the last dimension (IEEE 1800-2017 §11.5.1). Each index
  consumes a dimension, an unpacked one first and a packed one next, then
  the bits of an integer atom, or the byte of a `string` and the bits of that
  byte, which are still selected: `b[0] = 1;` for a `byte`, `s[0] = "a";`
  and `s[0][0] = 0;` elaborate as before.
  A hierarchical destination such as `u.pk[1][2][0]` is reported once, where
  its name resolves, as before. Icarus Verilog 13.0 and Verilator 5.054
  reject all 14 over-indexed assignment targets in the differential test.
