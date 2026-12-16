`timescale 1ns/1ps
module iapyx_top;
  tb tb_i();
  initial begin
    $dumpfile("dump.vcd");
    $dumpvars(0, iapyx_top);
  end
endmodule
