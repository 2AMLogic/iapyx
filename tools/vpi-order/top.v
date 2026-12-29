// The design of the callback-order probe: events at times 5, 10 and 20, and
// none afterwards, so that the simulation ends for want of events.
`timescale 1ns/1ns
module top;
  reg a /* verilator public_flat_rw */;
  initial begin
    a = 0;
    #5 a = 1;
    #5 a = 0;
    #10 a = 1;
  end
endmodule
