- Name resolution reports a missing direction at the non-ANSI port name
  in the header (IEEE 1800 §23.2.2.1). In `module top(x); wire x; endmodule`
  the internal net used to satisfy the header. The body keeps its net and
  the header now requires a port declaration such as `output x;`.
