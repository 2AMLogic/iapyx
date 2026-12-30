- SystemVerilog parameter port lists preserve `localparam` across changes
  of data type. Positional overrides skip inherited localparams, and a
  named override or `defparam` targeting one reports an error.
