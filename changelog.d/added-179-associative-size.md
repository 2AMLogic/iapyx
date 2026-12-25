- The `size` method of an associative array counts its entries, as `num`
  does, in a constant expression and in a constant function (IEEE
  1800-2017 §7.9.1), where it was reported as not supported yet. `first`,
  `last`, `next` and `prev` of an associative array with the wildcard index
  type `*`, and a `foreach` over one, are errors at the method name and at
  the loop variable (§7.8.1), where they were reported as not supported
  yet; Verilator 5.054 refuses each. `first`, `last`, `next` and `prev`
  give -1, and the key truncated, where their argument is of an integral
  type narrower than the index type (§7.9.8), where they gave 1. Verilator
  5.054 reads no such call and Icarus Verilog 13.0 reads no associative
  array, so that result is checked against the standard alone.
