`timescale 1ps/1ps

// A 4-bit enabling counter as a gate-level netlist over the generic gates.
module counter_gate (
    input  wire       clk,
    input  wire       rst_n,
    input  wire       en,
    output wire [3:0] q,
    output wire       tc
);
    wire [3:0] d;
    wire [2:0] t;

    g_and2 t1 (.y(t[0]), .a(en),   .b(q[0]));
    g_and2 t2 (.y(t[1]), .a(t[0]), .b(q[1]));
    g_and2 t3 (.y(t[2]), .a(t[1]), .b(q[2]));

    g_xor2 x0 (.y(d[0]), .a(q[0]), .b(en));
    g_xor2 x1 (.y(d[1]), .a(q[1]), .b(t[0]));
    g_xor2 x2 (.y(d[2]), .a(q[2]), .b(t[1]));
    g_xor2 x3 (.y(d[3]), .a(q[3]), .b(t[2]));

    g_dff  f0 (.q(q[0]), .qn(), .d(d[0]), .clk(clk), .rst_n(rst_n));
    g_dff  f1 (.q(q[1]), .qn(), .d(d[1]), .clk(clk), .rst_n(rst_n));
    g_dff  f2 (.q(q[2]), .qn(), .d(d[2]), .clk(clk), .rst_n(rst_n));
    g_dff  f3 (.q(q[3]), .qn(), .d(d[3]), .clk(clk), .rst_n(rst_n));

    g_and2 tc_and (.y(tc), .a(t[2]), .b(q[3]));
endmodule
