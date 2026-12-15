`timescale 1ps/1ps

// Drives the gate-level shift register and prints every change of its
// outputs with the time it happened, so that the SDF delays show in the log.
module shift_gate_tb;
    reg  clk = 0;
    reg  rst_n = 0;
    reg  load = 0;
    reg  sin = 0;
    reg  [3:0] din = 0;
    wire [3:0] q;
    wire ends, q0n;

    shift_gate uut (.clk(clk), .rst_n(rst_n), .load(load), .sin(sin), .din(din),
                    .q(q), .ends(ends), .q0n(q0n));

    always #5000 clk = ~clk;

    always @(q or ends or q0n)
        $display("%0t q=%b ends=%b q0n=%b", $time, q, ends, q0n);

    initial begin
        $timeformat(-12, 0, " ps", 0);
        $sdf_annotate("shift_gate.sdf", uut);
        repeat (3) @(posedge clk);
        rst_n <= 1;
        @(negedge clk);
        load <= 1; din <= 4'b1010;
        @(negedge clk);
        load <= 0;
        @(negedge clk);
        sin <= 1;
        repeat (4) @(negedge clk);
        sin <= 0;
        repeat (3) @(negedge clk);
        $display("done q=%b", q);
        $finish;
    end
endmodule
