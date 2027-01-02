- Elaboration now reports a `connection` error when a gate or user-defined
  primitive takes a whole unpacked array, a word with a dimension left or
  a slice at a terminal. It leaves only that terminal unconnected. This
  includes slices with parameter bounds and, on single instances,
  hierarchical names such as `su.words` and clocking block inputs.
  An instance array gets one diagnostic for all its elements. The check
  applies in Verilog-2005 and SystemVerilog and does not inspect calls,
  concatenations or conditionals.
