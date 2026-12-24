`timescale 1ns/1ps
// IEEE 1364-2005 (--verilog) non-ANSI headers, defparam overrides,
// hierarchical cross-instance probes, and built-in gate primitives.
// Note: 'priority' is a legal net identifier in Verilog-2005 (reserved in IEEE 1800)!

module tap_stage (clk, rst, din, dout);
  parameter WIDTH = 8;
  parameter GAIN  = 1;

  input                  clk;
  input                  rst;
  input      [WIDTH-1:0] din;
  output     [WIDTH-1:0] dout;

  reg  [WIDTH-1:0] acc;
  wire [WIDTH-1:0] priority;

  assign priority = din * GAIN;

  always @(posedge clk) begin
    if (rst)
      acc <= 0;
    else
      acc <= acc + priority;
  end

  assign dout = acc;
endmodule

module legacy_filter_top (clk, rst, sample_in, filtered_out, tap0_probe, parity_xor_o);
  input         clk;
  input         rst;
  input  [11:0] sample_in;
  output [11:0] filtered_out;
  output [11:0] tap0_probe;
  output        parity_xor_o;

  wire [11:0] mid_bus;

  // Hierarchical defparam overrides re-dimension child ports & registers to 12 bits
  defparam u_stage0.WIDTH = 12;
  defparam u_stage0.GAIN  = 3;
  defparam u_stage1.WIDTH = 12;
  defparam u_stage1.GAIN  = 5;

  tap_stage u_stage0 (
    .clk(clk),
    .rst(rst),
    .din(sample_in),
    .dout(mid_bus)
  );

  tap_stage u_stage1 (
    .clk(clk),
    .rst(rst),
    .din(mid_bus),
    .dout(filtered_out)
  );

  // Hierarchical object resolution + IEEE 1364 gate primitive
  assign tap0_probe = u_stage0.acc;
  xor u_parity_gate (parity_xor_o, u_stage0.acc[0], u_stage1.acc[0]);
endmodule
