- Report invalid members after SystemVerilog `$signed` and `$unsigned` calls.
  Both name resolution and constant evaluation treat the result as a packed
  vector, so it has no fields or methods.
