`timescale 1ps/1ps

// Generic gate library for the corpus's gate-level designs. Each cell names
// its timing paths in a specify block (IEEE 1364-2005 clause 15) so that an
// SDF file can annotate them (IEEE 1497). The paths carry no delay here; the
// delay comes from the SDF file the testbench annotates.

module g_inv (output wire y, input wire a);
    assign y = ~a;
    specify
        (a => y) = (0, 0);
    endspecify
endmodule

module g_and2 (output wire y, input wire a, input wire b);
    assign y = a & b;
    specify
        (a => y) = (0, 0);
        (b => y) = (0, 0);
    endspecify
endmodule

module g_or2 (output wire y, input wire a, input wire b);
    assign y = a | b;
    specify
        (a => y) = (0, 0);
        (b => y) = (0, 0);
    endspecify
endmodule

module g_xor2 (output wire y, input wire a, input wire b);
    assign y = a ^ b;
    specify
        (a => y) = (0, 0);
        (b => y) = (0, 0);
    endspecify
endmodule

module g_mux2 (output wire y, input wire a, input wire b, input wire s);
    assign y = s ? b : a;
    specify
        (a => y) = (0, 0);
        (b => y) = (0, 0);
        (s => y) = (0, 0);
    endspecify
endmodule

// The clock has a minimum pulse width, so the SDF files can annotate a
// `WIDTH` check as a library's `min_pulse_width` arc becomes one.
module g_dff (output reg q, output wire qn, input wire d, input wire clk, input wire rst_n);
    assign qn = ~q;
    always @(posedge clk or negedge rst_n) begin
        if (!rst_n)
            q <= 1'b0;
        else
            q <= d;
    end
    specify
        $setup(d, posedge clk, 0);
        $width(posedge clk, 100);
        (posedge clk => (q +: d)) = (0, 0);
        (negedge rst_n => (q +: d)) = (0, 0);
    endspecify
endmodule
