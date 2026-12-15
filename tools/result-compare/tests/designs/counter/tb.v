`timescale 1ns/1ps
module tb;
  reg clk = 0;
  reg rst = 1;
  wire [3:0] q;
  real samples = 0.0;
  counter dut(.clk(clk), .rst(rst), .q(q));
  always #5 clk = ~clk;
  always @(posedge clk) samples = samples + 0.25;
  initial begin
    $display("start t=%0t", $time);
    repeat (2) @(posedge clk);
    @(negedge clk);
    rst = 0;
    repeat (6) @(posedge clk);
    #7;
    $display("q=%0d at %0t samples=%f", q, $time, samples);
    $finish;
  end
endmodule
