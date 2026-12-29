- A constant function calls a constant system function as a statement,
  `$clog2(x);` or `void'($clog2(x));`, and a function by its name alone under
  `void'`, `void'(f);` (IEEE 1800-2017 §13.4.1, Annex A.6.10, A.8.2), where
  each was refused. A cast to `void` as a statement of what is no call,
  `void'(x + 1);`, is now an error at its operand, in a statement that runs
  and in one that does not, where it was reported as not supported yet or,
  where the statement did not run, read.
