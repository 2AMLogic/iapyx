- A constant function call no longer fails when the declaration that
  completes a non-ANSI argument names a local parameter of the function
  body, as `input [7:0] a; localparam N = 8; reg [N-1:0] a;`: the range is
  read among the declarations before it, and a parameter of the module with
  the same name no longer shadows the function's own.
