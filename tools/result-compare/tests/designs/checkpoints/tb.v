`timescale 1ns/1ns
module top;
  parameter [3:0] W = 4'd10;
  reg flag;
  event pulse;
  initial begin
    $dumpfile("checkpoints.vcd");
    $dumpvars(0, top);
    flag = 0;
    #1 -> pulse;
    #1 begin
      $dumpoff;
      flag = 1;
    end
    #2 $dumpon;
    #1 $dumpall;
    #1 -> pulse;
    #1 $finish;
  end
endmodule
