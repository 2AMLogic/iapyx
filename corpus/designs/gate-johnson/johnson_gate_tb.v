`timescale 1ps/1ps

// Drives the gate-level Johnson counter and prints every change of its
// outputs with the time it happened, so that the SDF delays show in the log.
module johnson_gate_tb;
    reg  clk = 0;
    reg  rst_n = 0;
    wire [3:0] q;
    wire any_low;

    johnson_gate uut (.clk(clk), .rst_n(rst_n), .q(q), .any_low(any_low));

    always #5000 clk = ~clk;

    always @(q or any_low)
        $display("%0t q=%b any_low=%b", $time, q, any_low);

    initial begin
        $timeformat(-12, 0, " ps", 0);
        $sdf_annotate("johnson_gate.sdf", uut);
        repeat (3) @(posedge clk);
        rst_n <= 1;
        repeat (9) @(negedge clk);
        rst_n <= 0;
        @(negedge clk);
        rst_n <= 1;
        repeat (2) @(negedge clk);
        $display("done q=%b", q);
        $finish;
    end
endmodule
