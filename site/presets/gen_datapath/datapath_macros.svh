// datapath_macros.svh — included virtual header (-D overrides LANES / PIPE_OUTPUT)
`ifndef DATAPATH_MACROS_SVH
`define DATAPATH_MACROS_SVH

`ifndef LANES
  `define LANES 4
`endif

`ifndef PIPE_OUTPUT
  `define PIPE_OUTPUT 1
`endif

`define SAT_MAX(w) ((1 << ((w) - 1)) - 1)

`endif
