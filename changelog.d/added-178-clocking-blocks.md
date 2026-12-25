- A clocking block, `clocking cb @(posedge clk); ... endclocking`,
  `default clocking` and `global clocking` (IEEE 1800 clause 14), is held
  by each instance as it is written, where it was reported as not
  elaborated yet: its event, the default skews of its `default` item and
  each of its signals with its direction, its skews and its default value.
  A `default clocking` names the block a cycle delay waits for, and a
  cycle delay in a module that declares none is an error, as Verilator
  5.054 refuses it. A signal declared twice in one block, a second default
  clocking block, a `default clocking` that names no block and a skew
  written `#2step` are errors with the code `clocking`.
