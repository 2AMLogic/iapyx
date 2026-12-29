- A method that writes an array and requires no argument is read without
  its parentheses in a constant function (IEEE 1800-2017 Annex A.8.2,
  §7.5.3, §7.9.2, §7.10.2), where it was reported as not supported yet:
  `q.delete;`, `d.delete;` and `a.delete;` of a queue, a dynamic array and
  an associative array, and `q.pop_front` and `q.pop_back` as a statement,
  under `void'( ... )` and wherever a value is read. Each is checked as the
  call with its parentheses is, a `const` array refusing it where the
  statement runs and where it does not. `q.push_back;`, a method that
  requires arguments, is an error at the method name, where it was accepted
  in a statement that did not run. Verilator 5.054 reads the same function
  bodies at run time and Icarus Verilog 13.0 those of static functions; of
  two pops in one expression Icarus Verilog pops the left operand first and
  Verilator the right one, and this crate the left one.
