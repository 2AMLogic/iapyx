// Run from the repository root:
//   mkdir -p target/timing-probe
//   tools/oracle/iverilog -g2012 -gspecify -s timing_probe -o target/timing-probe/test.vvp iapyx/tests/timing/oracle_probe.v
//   tools/oracle/vvp -n target/timing-probe/test.vvp
//   tools/oracle/verilator --binary --timing -Wwarn-SPECIFYIGN -Wno-fatal --top-module timing_probe --Mdir target/timing-probe/obj iapyx/tests/timing/oracle_probe.v
//   target/timing-probe/obj/Vtiming_probe
//
// Each check has one violation and its own notifier. The setup and hold
// gaps are 1 ns, the high pulse is 2 ns, and the clock period is 5 ns.
`timescale 1ns/1ns
module cell_under_test(input clk, input d);
  reg n_setup = 0, n_hold = 0, n_width = 0, n_period = 0;
  specify
    $setup(posedge d, posedge clk, 2, n_setup);
    $hold(posedge clk, negedge d, 2, n_hold);
    $width(posedge clk, 3, 0, n_width);
    $period(posedge clk, 6, n_period);
  endspecify
endmodule

module timing_probe;
  reg clk = 0, d = 0;
  cell_under_test dut(clk, d);
  initial begin
    #10 d = 1;
    #1 clk = 1;
    #1 d = 0;
    #1 clk = 0;
    #3 clk = 1;
    #1 $display("setup=%b hold=%b width=%b period=%b",
                dut.n_setup, dut.n_hold, dut.n_width, dut.n_period);
    $finish;
  end
endmodule
