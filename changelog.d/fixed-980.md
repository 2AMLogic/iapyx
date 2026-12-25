- A parameter, a localparam, a specparam, a genvar in its generate loop and
  the loop variable of a `foreach` are now refused as the actual of an
  `output` or an `inout` argument of a task or a function: `o(Q);`,
  `o(Q[0]);` and `o({y, Q});` were read without a diagnostic. Each is the
  one error an assignment to the name gives, such as `` `Q` is a localparam
  and cannot be written ``, at the name (IEEE 1364-2005 §10.2.2; IEEE
  1800-2017 §13.5). Icarus Verilog 13.0 and Verilator 5.054 refuse a
  parameter and a localparam there too; `docs/elaboration-coverage.md`
  records where they part on a specparam and that both read a loop variable.
