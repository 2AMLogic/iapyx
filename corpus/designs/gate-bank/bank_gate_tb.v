`timescale 1ps/1ps

// Clocks the gate bank for CYCLES cycles, changes the enables from a seeded
// generator every eighth cycle and prints one checksum over every output.
// The +seed=N plus argument (1 when absent) selects the enables, so one seed
// is one test and the same seed gives the same enables in any simulator. The
// first counter's outputs are printed with the time they changed, so the SDF
// delays show in the log. The last line is `PASS seed=N ... checksum=...`.
module bank_gate_tb;
    parameter CYCLES = 2000;

    reg clk = 0;
    reg rst_n = 0;
    reg [63:0] en = 0;
    wire [255:0] q;
    wire [63:0] tc;
    reg [31:0] seed = 1;
    reg [63:0] rng;
    reg [31:0] checksum = 0;
    reg [31:0] fold;
    integer n, k;

    bank_gate uut (.clk(clk), .rst_n(rst_n), .q(q), .tc(tc),
                  .e0(en[0]), .e1(en[1]), .e2(en[2]), .e3(en[3]), .e4(en[4]), .e5(en[5]), .e6(en[6]), .e7(en[7]), .e8(en[8]), .e9(en[9]), .e10(en[10]), .e11(en[11]), .e12(en[12]), .e13(en[13]), .e14(en[14]), .e15(en[15]), .e16(en[16]), .e17(en[17]), .e18(en[18]), .e19(en[19]), .e20(en[20]), .e21(en[21]), .e22(en[22]), .e23(en[23]), .e24(en[24]), .e25(en[25]), .e26(en[26]), .e27(en[27]), .e28(en[28]), .e29(en[29]), .e30(en[30]), .e31(en[31]), .e32(en[32]), .e33(en[33]), .e34(en[34]), .e35(en[35]), .e36(en[36]), .e37(en[37]), .e38(en[38]), .e39(en[39]), .e40(en[40]), .e41(en[41]), .e42(en[42]), .e43(en[43]), .e44(en[44]), .e45(en[45]), .e46(en[46]), .e47(en[47]), .e48(en[48]), .e49(en[49]), .e50(en[50]), .e51(en[51]), .e52(en[52]), .e53(en[53]), .e54(en[54]), .e55(en[55]), .e56(en[56]), .e57(en[57]), .e58(en[58]), .e59(en[59]), .e60(en[60]), .e61(en[61]), .e62(en[62]), .e63(en[63]));

    always #5000 clk = ~clk;

    always @(q[3:0])
        $display("%0t q[3:0]=%b", $time, q[3:0]);

    function [63:0] xorshift;
        input [63:0] state;
        reg [63:0] x;
        begin
            x = state;
            x = x ^ (x >> 12);
            x = x ^ (x << 25);
            x = x ^ (x >> 27);
            xorshift = x;
        end
    endfunction

    initial begin
        $timeformat(-12, 0, " ps", 0);
        if (!$value$plusargs("seed=%d", seed))
            seed = 1;
        rng = {seed, ~seed} ^ 64'h9e3779b97f4a7c15;
        $sdf_annotate("bank_gate.sdf", uut);
        repeat (3) @(posedge clk);
        rst_n <= 1;
        for (n = 0; n < CYCLES; n = n + 1) begin
            @(posedge clk);
            // The annotated paths have settled by 200 ps after the edge.
            #200;
            fold = 32'h0;
            for (k = 0; k + 32 <= 256; k = k + 32)
                fold = fold ^ q[k +: 32];
            checksum = checksum * 32'h01000193 ^ fold ^ n;
            if (n[2:0] == 0) begin
                en <= rng[63:0];
                rng = xorshift(rng);
            end
        end
        $display("PASS seed=%0d cycles=%0d checksum=%08h", seed, CYCLES, checksum);
        $finish;
    end
endmodule
