- `timeunit` and `timeprecision` declarations are read by one rule, in
  elaboration and in the typing layer's flat scope (IEEE 1800-2017 §3.14.2).
  Elaboration now refuses a precision longer than its unit,
  `timeunit 1ns / 10ns;`, which it read as `1ns / 1ns`, and accepts a number
  with a fraction of zeros, `timeunit 1.0ns;`. A module with no other scale
  that declares only `timeprecision 1ps;` is now `1ns / 1ps`, not
  `1ps / 1ps`. In the flat scope, `timeunit 1us;` after
  `timeprecision 1ps;` now keeps the precision.
