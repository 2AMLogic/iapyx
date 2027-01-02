- SystemVerilog array queries such as `$size` and `$left` now return 32 X
  bits when the requested dimension is out of range or the operand has no
  dimensions (IEEE 1800-2017 §20.7, #1570).
