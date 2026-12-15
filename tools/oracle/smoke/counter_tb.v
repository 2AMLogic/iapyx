`timescale 1ns / 1ps
module counter_tb;
    reg        clk;
    reg        rst_n;
    reg        en;
    wire [7:0] count;
    integer    i;

    counter dut (
        .clk   (clk),
        .rst_n (rst_n),
        .en    (en),
        .count (count)
    );

    always #5 clk = ~clk;

    initial begin
        clk   = 1'b0;
        rst_n = 1'b0;
        en    = 1'b0;
        @(negedge clk);
        $display("cycle=0 reset=1 en=0 count=%0d", count);
        rst_n = 1'b1;
        for (i = 1; i <= 6; i = i + 1) begin
            en = i[0];
            @(negedge clk);
            $display("cycle=%0d reset=0 en=%0d count=%0d", i, en, count);
        end
        $finish;
    end
endmodule
