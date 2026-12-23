- A constant function call reads a declaration of the body that reads the
  type of an argument the body completes below it, once that argument is
  complete and among the names declared above it: `reg [$bits(a)-1:0] v;
  localparam M = 4; reg [M-1:0] a;` no longer makes the call give no value.
  An argument completed from a declaration that reads its own type is
  reported by name, where the call gave no value with nothing that said why.
