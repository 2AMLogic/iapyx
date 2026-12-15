`timescale 1ns/1ps

// Self-checking bench for the byte-stream CRC-32 and scrambler. The byte
// stream comes from a 32-bit xorshift generator seeded by the +seed=N plus
// argument (1 when absent), so one seed is one test and the same seed gives
// the same stream in any simulator. A byte-at-a-time model in this file
// computes the expected state, checked after every byte. The last line of
// the log is `PASS seed=N ... checksum=XXXXXXXX` or `FAIL seed=N ...`, and
// a failing seed exits with status 1.
module t_crc32_stream;
    parameter BYTES = 8000;

    reg         clk = 0;
    reg         rst_n = 0;
    reg         valid = 0;
    reg  [7:0]  data = 0;
    wire        busy;
    wire        done;
    wire [31:0] crc;
    wire [15:0] lfsr;
    wire [7:0]  mixed;

    reg [31:0] seed = 1;
    reg [31:0] rng;
    integer     accepted = 0;
    integer     errors = 0;
    reg  [31:0] checksum = 0;

    reg [31:0] m_crc;
    reg [15:0] m_lfsr;
    reg [31:0] e_crc;
    reg [15:0] e_lfsr;
    reg [7:0]  e_mixed;

    crc32_stream dut (
        .clk(clk), .rst_n(rst_n), .valid(valid), .data(data), .busy(busy),
        .done(done), .crc(crc), .lfsr(lfsr), .mixed(mixed)
    );

    always #5 clk = ~clk;

    function [31:0] xorshift;
        input [31:0] state;
        reg [31:0] x;
        begin
            x = state;
            x = x ^ (x << 13);
            x = x ^ (x >> 17);
            x = x ^ (x << 5);
            xorshift = x;
        end
    endfunction

    // The model: a whole byte at a time, bit by bit in a loop.
    task crc_byte;
        input [7:0] d;
        integer i;
        reg fb;
        begin
            for (i = 0; i < 8; i = i + 1) begin
                fb = m_crc[0] ^ d[i];
                m_crc = (m_crc >> 1) ^ (fb ? 32'hedb88320 : 32'h0);
                fb = m_lfsr[0] ^ d[i];
                m_lfsr = (m_lfsr >> 1) ^ (fb ? 16'hb400 : 16'h0);
            end
        end
    endtask

    // Check the byte that completed, then take the model over the byte the
    // design is taking at this edge.
    always @(posedge clk) begin
        if (rst_n) begin
            if (done) begin
                if (crc !== e_crc || lfsr !== e_lfsr || mixed !== e_mixed || busy !== 1'b0) begin
                    errors = errors + 1;
                    if (errors <= 5)
                        $display("mismatch byte=%0d crc=%08h/%08h lfsr=%04h/%04h mixed=%02h/%02h",
                                 accepted, crc, e_crc, lfsr, e_lfsr, mixed, e_mixed);
                end
                checksum = checksum ^ crc ^ {lfsr, mixed, 8'h00};
            end
            if (!busy && valid) begin
                crc_byte(data);
                e_crc = m_crc;
                e_lfsr = m_lfsr;
                e_mixed = m_lfsr[7:0] ^ data;
                accepted = accepted + 1;
            end
        end
    end

    initial begin
        if (!$value$plusargs("seed=%d", seed))
            seed = 1;
        rng = seed ^ 32'h9e3779b9;
        if (rng == 0)
            rng = 1;
        m_crc = 32'hffffffff;
        m_lfsr = 16'hace1;
        repeat (4) @(posedge clk);
        rst_n <= 1;
        repeat (2) @(posedge clk);
        #1;
        while (accepted < BYTES) begin
            // One gap in four cycles while idle, so `valid` is not a constant.
            valid <= (accepted == 0 || rng[1:0] != 2'b00 || busy);
            data <= rng[15:8] ^ {rng[3:0], rng[31:28]};
            rng <= xorshift(rng);
            @(posedge clk);
            #1;
        end
        valid <= 0;
        repeat (4) @(posedge clk);
        #2;
        if (errors == 0)
            $display("PASS seed=%0d bytes=%0d crc=%08h lfsr=%04h checksum=%08h", seed, accepted, m_crc, m_lfsr, checksum);
        else
            $display("FAIL seed=%0d bytes=%0d errors=%0d checksum=%08h", seed, accepted, errors, checksum);
        if (errors != 0)
            $fatal(1, "t_crc32_stream: %0d mismatches", errors);
        $finish;
    end
endmodule
