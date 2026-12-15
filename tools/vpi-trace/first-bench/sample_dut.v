`timescale 1ns/1ps
module sample_dut (
    input  wire clk,
    input  wire rst_n,
    input  wire [3:0] data_in,
    output reg  [7:0] data_out
);
    always @(posedge clk or negedge rst_n) begin
        if (!rst_n) data_out <= 8'h00;
        else        data_out <= {4'h0, data_in} + 8'd1;
    end
endmodule
