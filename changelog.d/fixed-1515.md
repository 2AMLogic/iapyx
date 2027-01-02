- In a constant function, a lone `;` as the first branch of an `if` holds
  the position of its branch (IEEE 1364-2005 §9.4, IEEE 1800-2017 §12.4):
  `if (c) ; else s` runs nothing where `c` holds and `s` where it does not.
  Before, `s` ran where `c` held and was skipped where it did not, with no
  diagnostic, so a parameter took the wrong value and a generate condition
  that read it elaborated the wrong block; `begin end` in place of the `;`
  was read correctly. The same statement is now checked without being run in
  the call that skips it, and, after a `matches` condition, stands outside
  the scope of the variables of the pattern (§12.6.2), where a read of one
  was accepted. Icarus Verilog 13.0 and Verilator 5.054 give the values
  elaboration now gives.
