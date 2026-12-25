- A name that is no method of the value it is written after, and a method
  of a constant of the scope given a count of arguments it does not take,
  are errors in a statement of a constant function that does not run (IEEE
  1800-2017 §6.16, §6.19.5, §7.5, §7.8, §7.10.2), where they were
  accepted: `if (0) x = q.bogus();`, `if (0) x = s.bogus;` and `if (0) x =
  P.len(3);`. Verilator 5.054 refuses them; Icarus Verilog 13.0 reads them.
- An error in the condition of an `if`, of a `while`, of a `do` or of a
  `for` of a constant function is reported once, where it was reported
  twice: the condition was read once for its type and again for its value.
- The typing layer, its tests and its two documents cite `foreach` under
  IEEE 1800-2017 §12.7.3, as the elaborator does, where some of their
  citations gave §12.7.5, which the elaborator cites for the `do ... while`
  loop.
