- A null generate block, a lone `;` as a branch of a generate `if` or as an
  item of a generate `case`, is read as Verilog-2005 (IEEE 1364-2005 A.4.2),
  as it already was as IEEE 1800: `if (1) ; else begin : g ... end`,
  `default: ;` and `default ;`. The parser refused each with ``expected a
  module item, found `;` ``. A branch taken that is null is an empty
  `genblk<n>` scope. A `;` anywhere else among the items of a Verilog-2005
  module, the body of a generate loop among them, is still a syntax error.
