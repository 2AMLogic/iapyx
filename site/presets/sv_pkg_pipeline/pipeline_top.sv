module decode_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [1:0]   op_i,
  input  logic [W-1:0] a_i,
  input  logic [W-1:0] b_i,
  output logic         valid_o,
  output logic [1:0]   op_o,
  output logic [W-1:0] a_o,
  output logic [W-1:0] b_o
);
  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      valid_o <= 1'b0;
      op_o    <= 2'b00;
      a_o     <= '0;
      b_o     <= '0;
    end else begin
      valid_o <= valid_i;
      op_o    <= op_i;
      a_o     <= a_i;
      b_o     <= b_i;
    end
  end
endmodule

module execute_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [1:0]   op_i,
  input  logic [W-1:0] a_i,
  input  logic [W-1:0] b_i,
  output logic         valid_o,
  output logic [W-1:0] result_o
);
  logic [W-1:0] alu_y;
  always_comb begin
    case (op_i)
      2'b01:   alu_y = a_i + b_i;
      2'b10:   alu_y = a_i ^ b_i;
      2'b11:   alu_y = a_i - b_i;
      default: alu_y = a_i;
    endcase
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      valid_o  <= 1'b0;
      result_o <= '0;
    end else begin
      valid_o  <= valid_i;
      result_o <= alu_y;
    end
  end
endmodule

module writeback_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [W-1:0] result_i,
  output logic         retire_valid_o,
  output logic [W-1:0] retire_data_o
);
  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      retire_valid_o <= 1'b0;
      retire_data_o  <= '0;
    end else begin
      retire_valid_o <= valid_i;
      retire_data_o  <= result_i;
    end
  end
endmodule

module pipeline_top #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         issue_valid_i,
  input  logic [1:0]   issue_op_i,
  input  logic [W-1:0] issue_a_i,
  input  logic [W-1:0] issue_b_i,
  output logic         retire_valid_o,
  output logic [W-1:0] retire_data_o
);
  import pipe_pkg::*;

  issue_pkt_t   issue_monitor;
  logic         d_valid, x_valid;
  logic [1:0]   d_op;
  logic [W-1:0] d_a, d_b, x_res;

  decode_stage #(.W(W)) u_decode (
    .clk(clk), .rst_n(rst_n),
    .valid_i(issue_valid_i), .op_i(issue_op_i), .a_i(issue_a_i), .b_i(issue_b_i),
    .valid_o(d_valid), .op_o(d_op), .a_o(d_a), .b_o(d_b)
  );

  execute_stage #(.W(W)) u_execute (
    .clk(clk), .rst_n(rst_n),
    .valid_i(d_valid), .op_i(d_op), .a_i(d_a), .b_i(d_b),
    .valid_o(x_valid), .result_o(x_res)
  );

  writeback_stage #(.W(W)) u_writeback (
    .clk(clk), .rst_n(rst_n),
    .valid_i(x_valid), .result_i(x_res),
    .retire_valid_o(retire_valid_o), .retire_data_o(retire_data_o)
  );
endmodule
