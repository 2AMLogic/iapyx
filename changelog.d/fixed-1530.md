- Constant functions now report a write to a method result such as
  `q.size`, `s.len` or `s.toupper().len` at the whole target, even in a
  branch that never runs. The same check covers a select of the result,
  compound assignments, increments and decrements (IEEE 1800-2017 Annex
  A.8.2, A.8.5).
- A write to a function call, such as `g(i) = 3;` or `{a, g(i)} = 3;`, is
  now an error in Verilog-2005 as it is in SystemVerilog (IEEE 1364-2005
  Annex A.8.5).
