`timescale 1ns/1ps

// A pipelined multiply-accumulator: a 16 by 16 product, then a 40-bit
// accumulate or subtract of the previous result, in three stages. The
// accumulator is a loop-carried dependency, so every operation waits on the
// one before it. Written in this repository for the benchmark design set.
module mulacc_pipelined (
    input  wire        clk,
    input  wire        rst_n,
    input  wire        start,
    input  wire        sub,
    input  wire [15:0] a,
    input  wire [15:0] b,
    output reg         valid,
    output reg  [39:0] acc,
    output reg         overflow
);
    reg        sub1;
    reg        valid1;
    reg [15:0] a1, b1;

    reg        sub2;
    reg        valid2;
    reg [31:0] product2;

    reg [39:0] sum;
    reg        carries;

    always @(posedge clk or negedge rst_n) begin
        if (!rst_n) begin
            sub1 <= 1'b0;
            valid1 <= 1'b0;
            a1 <= 16'd0;
            b1 <= 16'd0;
        end else begin
            sub1 <= sub;
            valid1 <= start;
            a1 <= a;
            b1 <= b;
        end
    end

    always @(posedge clk or negedge rst_n) begin
        if (!rst_n) begin
            sub2 <= 1'b0;
            valid2 <= 1'b0;
            product2 <= 32'd0;
        end else begin
            sub2 <= sub1;
            valid2 <= valid1;
            product2 <= a1 * b1;
        end
    end

    always @(*) begin
        if (sub2) begin
            {carries, sum} = {1'b0, acc} - {1'b0, product2};
        end else begin
            {carries, sum} = {1'b0, acc} + {1'b0, product2};
        end
    end

    always @(posedge clk or negedge rst_n) begin
        if (!rst_n) begin
            valid <= 1'b0;
            acc <= 40'd0;
            overflow <= 1'b0;
        end else begin
            valid <= valid2;
            if (valid2) begin
                acc <= sum;
                overflow <= carries;
            end
        end
    end
endmodule
