- The bit-vector queries `$countones`, `$onehot`, `$onehot0`, `$isunknown`
  and `$countbits` read a fixed-size unpacked array or struct of bit-stream
  types as one bit-stream, the bits of its elements and members in order, in
  a constant expression and in a constant function (IEEE 1800-2017 §20.9,
  §6.24.3), where they were reported as not supported yet. Verilator 5.054
  reads `$isunknown` alone of such an operand and Icarus Verilog 13.0 reads
  none of the five.
- The bit-vector queries `$countones`, `$onehot`, `$onehot0`, `$isunknown`
  and `$countbits` read a dynamically sized bit-stream the same way: a value
  of the string type, a dynamic array, a queue, an associative array and an
  aggregate that holds one, in a constant expression and in a constant
  function (IEEE 1800-2017 §20.9, §6.24.3), where they were reported as not
  supported yet. No reference reads a count of one, and Verilator 5.054
  reads `$isunknown` alone.
