`timescale 1ns/1ps

// Self-checking bench for the pipelined multiply-accumulator. The stimulus
// comes from a 32-bit xorshift generator seeded by the +seed=N plus argument
// (1 when absent), so one seed is one test and the same seed gives the same
// stimulus in any simulator. A behavioural model in this file tracks the
// pipeline and the accumulator is checked after every operation. The last
// line of the log is `PASS seed=N ... checksum=XXXXXXXX` or `FAIL seed=N ...`,
// and a failing seed exits with status 1.
module t_mulacc_pipelined;
    parameter OPS = 40000;

    reg         clk = 0;
    reg         rst_n = 0;
    reg         start = 0;
    reg         sub = 0;
    reg  [15:0] a = 0;
    reg  [15:0] b = 0;
    wire        valid;
    wire [39:0] acc;
    wire        overflow;

    reg [31:0] seed = 1;
    reg [31:0] rng;
    integer     ops = 0;
    integer     errors = 0;
    reg  [31:0] checksum = 0;

    reg        m_sub0, m_sub1;
    reg        m_valid0, m_valid1;
    reg [31:0] m_product0, m_product1;
    reg [39:0] m_acc = 0;
    reg        completed;
    reg        issue;

    mulacc_pipelined dut (
        .clk(clk), .rst_n(rst_n), .start(start), .sub(sub), .a(a), .b(b),
        .valid(valid), .acc(acc), .overflow(overflow)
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

    // The model: an operation enters as a product at the edge the design
    // takes it, and leaves two edges later, when the design adds it to its
    // accumulator.
    always @(posedge clk) begin
        m_product0 <= a * b;
        m_sub0 <= sub;
        m_valid0 <= start;
        m_product1 <= m_product0;
        m_sub1 <= m_sub0;
        m_valid1 <= m_valid0;
        if (rst_n && m_valid1) begin
            if (m_sub1)
                m_acc <= m_acc - m_product1;
            else
                m_acc <= m_acc + m_product1;
        end
        if (!rst_n) begin
            m_valid0 <= 0;
            m_valid1 <= 0;
            m_acc <= 0;
        end
    end

    // One check per completed operation, a little after the edge.
    always @(posedge clk) begin
        completed <= m_valid1 && rst_n;
        #1;
        if (completed) begin
            if (acc !== m_acc || valid !== 1'b1) begin
                errors = errors + 1;
                if (errors <= 5)
                    $display("mismatch op=%0d dut=%010h model=%010h", ops, acc, m_acc);
            end
            checksum = checksum ^ m_acc[31:0] ^ m_acc[39:8];
        end
    end

    initial begin
        if (!$value$plusargs("seed=%d", seed))
            seed = 1;
        rng = seed ^ 32'h9e3779b9;
        if (rng == 0)
            rng = 1;
        repeat (4) @(posedge clk);
        rst_n <= 1;
        repeat (2) @(posedge clk);
        while (ops < OPS) begin
            // Everything this iteration drives comes from the same state.
            issue = (rng[7:0] != 8'h00 || ops == 0);
            start <= issue;
            sub <= rng[8];
            a <= rng[23:9];
            b <= {rng[31:24], rng[3:0]};
            rng <= xorshift(rng);
            @(posedge clk);
            if (issue)
                ops = ops + 1;
        end
        start <= 0;
        repeat (6) @(posedge clk);
        #2;
        if (errors == 0)
            $display("PASS seed=%0d ops=%0d acc=%010h checksum=%08h", seed, ops, m_acc, checksum);
        else
            $display("FAIL seed=%0d ops=%0d errors=%0d checksum=%08h", seed, ops, errors, checksum);
        if (errors != 0)
            $fatal(1, "t_mulacc_pipelined: %0d mismatches", errors);
        $finish;
    end
endmodule
