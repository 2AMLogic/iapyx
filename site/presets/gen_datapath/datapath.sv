`include "datapath_macros.svh"

module mac_lane #(
  parameter int DATA_W = 16,
  parameter int ACC_W  = 18,
  parameter int LANE_ID = 0,
  // 4-state parameter demonstrating iapyx-value Vec4 dual bit-planes (0, 1, x, z)
  parameter logic [7:0] PROBE_MASK = 8'b1010_xz01
) (
  input  logic                     clk,
  input  logic                     rst_n,
  input  logic signed [DATA_W-1:0] sample_i,
  input  logic signed [DATA_W-1:0] weight_i,
  output logic signed [ACC_W-1:0]  lane_sum_o
);
  localparam int COEFF_BIAS = (LANE_ID + 1) * 3;
  logic signed [ACC_W-1:0] prod_q;

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n)
      prod_q <= '0;
    else
      prod_q <= (sample_i * weight_i) + COEFF_BIAS;
  end

  assign lane_sum_o = prod_q;
endmodule

module datapath_top #(
  parameter int LANES    = `LANES,
  parameter int DATA_W   = 16,
  parameter bit PIPE_REG = `PIPE_OUTPUT
) (
  input  logic                                    clk,
  input  logic                                    rst_n,
  input  logic signed [LANES*DATA_W-1:0]          samples_flat_i,
  input  logic signed [DATA_W-1:0]                shared_weight_i,
  output logic signed [DATA_W+clog2_safe(LANES)-1:0] total_o
);
  // Constant function evaluated at elaboration time by iapyx::typing
  function automatic int clog2_safe(input int depth);
    int v;
    int bits;
    begin
      v = (depth <= 1) ? 1 : (depth - 1);
      bits = 0;
      while (v > 0) begin
        bits = bits + 1;
        v = v >> 1;
      end
      return (depth <= 1) ? 1 : bits;
    end
  endfunction

  localparam int GUARD_BITS = clog2_safe(LANES);
  localparam int ACC_W      = DATA_W + GUARD_BITS;
  localparam int SAT_LIMIT  = `SAT_MAX(DATA_W);

  logic signed [ACC_W-1:0] lane_sums [0:LANES-1];
  logic signed [ACC_W-1:0] tree_acc;

  // Try changing -D LANES=8 above to watch 8 mac_lane scopes elaborate live
  for (genvar g = 0; g < LANES; g = g + 1) begin : lane
    mac_lane #(
      .DATA_W(DATA_W),
      .ACC_W(ACC_W),
      .LANE_ID(g)
    ) u_lane (
      .clk(clk),
      .rst_n(rst_n),
      .sample_i(samples_flat_i[g*DATA_W +: DATA_W]),
      .weight_i(shared_weight_i),
      .lane_sum_o(lane_sums[g])
    );
  end

  always_comb begin
    tree_acc = '0;
    for (int i = 0; i < LANES; i = i + 1) begin
      tree_acc = tree_acc + lane_sums[i];
    end
  end

  if (PIPE_REG) begin : gen_out_reg
    logic signed [ACC_W-1:0] out_q;
    always_ff @(posedge clk or negedge rst_n) begin
      if (!rst_n)
        out_q <= '0;
      else
        out_q <= tree_acc;
    end
    assign total_o = out_q;
  end else begin : gen_comb_bypass
    assign total_o = tree_acc;
  end
endmodule
