// IEEE 1800 package + typedef enum + typedef struct packed
// Parsed by iapyx-syntax & resolved by iapyx::names (see Packages & Types tab);
// iapyx::elab honestly reports exit 3 UNSUPPORTED on [packages] while lowering
// the 3-stage pipeline hierarchy in pipeline_top.sv around it.
package pipe_pkg;
  parameter int DATA_W = 16;

  typedef enum logic [1:0] {
    OP_NOP = 2'b00,
    OP_ADD = 2'b01,
    OP_XOR = 2'b10,
    OP_SUB = 2'b11
  } alu_op_e;

  typedef struct packed {
    logic              valid;
    alu_op_e           op;
    logic [DATA_W-1:0] lhs;
    logic [DATA_W-1:0] rhs;
  } issue_pkt_t;
endpackage
