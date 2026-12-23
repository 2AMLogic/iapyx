- A constant function call reads every declaration that completes a non-ANSI
  argument among the names the function body declares before it. A second one,
  as in `reg [7:0] a, b; localparam Z = 3; reg [Z-1:0] c;`, no longer loses
  `Z` or takes a parameter of the module in its place, and one that stands
  before another no longer reads a parameter declared after it.
