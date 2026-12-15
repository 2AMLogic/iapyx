`timescale 1ps/1ps

// Drives the gate-level counter and prints every change of its outputs with
// the time it happened, so that the SDF delays show in the log.
module counter_gate_tb;
    reg  clk = 0;
    reg  rst_n = 0;
    reg  en = 0;
    wire [3:0] q;
    wire tc;

    counter_gate uut (.clk(clk), .rst_n(rst_n), .en(en), .q(q), .tc(tc));

    always #5000 clk = ~clk;

    always @(q or tc)
        $display("%0t q=%b tc=%b", $time, q, tc);

    initial begin
        $timeformat(-12, 0, " ps", 0);
        $sdf_annotate("counter_gate.sdf", uut);
        repeat (3) @(posedge clk);
        rst_n <= 1;
        @(negedge clk);
        en <= 1;
        repeat (20) @(posedge clk);
        @(negedge clk);
        en <= 0;
        repeat (2) @(negedge clk);
        $display("done q=%b", q);
        $finish;
    end
endmodule
