`timescale 1ns/1ps

// A byte-stream CRC-32 (the reflected 0xEDB88320 polynomial) and a 16-bit
// Galois LFSR scrambler over the same bits, one bit per clock. Written in
// this repository for the benchmark design set.
module crc32_stream (
    input  wire        clk,
    input  wire        rst_n,
    input  wire        valid,
    input  wire [7:0]  data,
    output reg         busy,
    output reg         done,
    output reg  [31:0] crc,
    output reg  [15:0] lfsr,
    output reg  [7:0]  mixed
);
    reg [7:0] bits;
    reg [7:0] held;
    reg [2:0] count;

    wire        fb_crc  = crc[0] ^ bits[0];
    wire        fb_lfsr = lfsr[0] ^ bits[0];
    wire [31:0] crc_next  = (crc >> 1) ^ (fb_crc  ? 32'hedb88320 : 32'h0);
    wire [15:0] lfsr_next = (lfsr >> 1) ^ (fb_lfsr ? 16'hb400    : 16'h0);

    always @(posedge clk or negedge rst_n) begin
        if (!rst_n) begin
            busy <= 1'b0;
            done <= 1'b0;
            crc <= 32'hffffffff;
            lfsr <= 16'hace1;
            mixed <= 8'h00;
            bits <= 8'h00;
            held <= 8'h00;
            count <= 3'd0;
        end else begin
            done <= 1'b0;
            if (!busy) begin
                if (valid) begin
                    bits <= data;
                    held <= data;
                    count <= 3'd0;
                    busy <= 1'b1;
                end
            end else begin
                crc <= crc_next;
                lfsr <= lfsr_next;
                bits <= {1'b0, bits[7:1]};
                if (count == 3'd7) begin
                    busy <= 1'b0;
                    done <= 1'b1;
                    mixed <= lfsr_next[7:0] ^ held;
                end
                count <= count + 3'd1;
            end
        end
    end
endmodule
