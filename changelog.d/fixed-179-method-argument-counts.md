- A method of a string, an enum or an array given a count of arguments it
  does not take is an error in a statement of a constant function that does
  not run (IEEE 1800-2017 §6.16, §6.19.5, §7.5, §7.9, §7.10.2), where it
  was accepted: `if (0) q.push_back();`, `if (0) x = q.size(3);`, and, named
  without parentheses, `if (0) x = s.getc;`. Verilator 5.054 refuses them;
  Icarus Verilog 13.0 reads them.
