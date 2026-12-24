`define BIND_TAP(dst, src) assign dst = src

module byte_lane (
  input  logic       clk,
  input  logic [7:0] din,
  output logic [7:0] dout
);
  always_ff @(posedge clk) dout <= din;
endmodule

module diagnostic_showcase (
  input  logic        clk,
  input  logic [31:0] wide_in,
  output logic [19:0] bad_narrow_out
);
  logic [7:0] history_ring [0:3];
  logic [7:0] tap_mirror;

  // Error 1: 4-element instance array port 'dout' expects 8 (broadcast) or 32 (4*8) bits; got 20
  // Error 2: Unknown named port '.nonexistent_en' on byte_lane
  byte_lane u_lanes [3:0] (
    .clk(clk),
    .din(wide_in),
    .dout(bad_narrow_out),
    .nonexistent_en(1'b1)
  );

  // Error 3: Assignment incompatibility — 8-bit packed vector assigned to unpacked array [0:3]
  always_ff @(posedge clk) begin
    history_ring <= wide_in[7:0];
  end

  // Error 4: Undeclared RHS identifier inside macro expansion (with macro trace notes)
  `BIND_TAP(tap_mirror, missing_bus_sig);
endmodule
