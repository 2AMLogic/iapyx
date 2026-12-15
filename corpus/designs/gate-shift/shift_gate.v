`timescale 1ps/1ps

// A 4-bit shift register with a synchronous load as a gate-level netlist
// over the generic gates.
module shift_gate (
    input  wire       clk,
    input  wire       rst_n,
    input  wire       load,
    input  wire       sin,
    input  wire [3:0] din,
    output wire [3:0] q,
    output wire       ends,
    output wire       q0n
);
    wire [3:0] d;

    g_mux2 m0 (.y(d[0]), .a(q[1]), .b(din[0]), .s(load));
    g_mux2 m1 (.y(d[1]), .a(q[2]), .b(din[1]), .s(load));
    g_mux2 m2 (.y(d[2]), .a(q[3]), .b(din[2]), .s(load));
    g_mux2 m3 (.y(d[3]), .a(sin),  .b(din[3]), .s(load));

    g_dff f0 (.q(q[0]), .qn(), .d(d[0]), .clk(clk), .rst_n(rst_n));
    g_dff f1 (.q(q[1]), .qn(), .d(d[1]), .clk(clk), .rst_n(rst_n));
    g_dff f2 (.q(q[2]), .qn(), .d(d[2]), .clk(clk), .rst_n(rst_n));
    g_dff f3 (.q(q[3]), .qn(), .d(d[3]), .clk(clk), .rst_n(rst_n));

    g_or2 e0 (.y(ends), .a(q[0]), .b(q[3]));
    g_inv n0 (.y(q0n),  .a(q[0]));
endmodule
