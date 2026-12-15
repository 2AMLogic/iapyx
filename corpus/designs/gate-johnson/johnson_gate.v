`timescale 1ns/1ps

// A 4-bit Johnson counter as a gate-level netlist over the generic gates,
// with an output that is high when any of its low three bits is set.
module johnson_gate (
    input  wire       clk,
    input  wire       rst_n,
    output wire [3:0] q,
    output wire       any_low
);
    wire [3:0] d;
    wire low_pair;

    g_inv  n0 (.y(d[0]),  .a(q[3]));

    g_dff  f0 (.q(q[0]), .qn(), .d(d[0]), .clk(clk), .rst_n(rst_n));
    g_dff  f1 (.q(q[1]), .qn(), .d(q[0]), .clk(clk), .rst_n(rst_n));
    g_dff  f2 (.q(q[2]), .qn(), .d(q[1]), .clk(clk), .rst_n(rst_n));
    g_dff  f3 (.q(q[3]), .qn(), .d(q[2]), .clk(clk), .rst_n(rst_n));

    g_or2  o1 (.y(low_pair), .a(q[1]), .b(q[0]));
    g_or2  o0 (.y(any_low),  .a(q[2]), .b(low_pair));
endmodule
