- A misplaced `resetall` now preserves the default net type and time scale.
  Name resolution and elaboration report the directive inside a SystemVerilog
  design element or a Verilog-2005 module or primitive. Previously it could
  enable implicit wires even under `default_nettype none` and clear the time
  scale for later modules.
