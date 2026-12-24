- A generate block whose label spells a net, a variable, an event, a
  parameter, a port or a genvar of the scope its construct stands in is
  reported as declared twice, at the later of the two with a note at the
  earlier, whether or not the block is selected. The label is a name of
  that scope (IEEE 1800-2017 §27.5, §23.9, §3.13); before, it was reported
  against another generate block, an instance and a specparam of the scope
  alone. The genvar of a generate loop is one of those names, as each block
  of the loop declares it as an implicit localparam (§27.4), so a label
  directly in the loop's block that spells it is reported too. Verilator
  5.054 refuses each program of a loop and Icarus Verilog 13.0 reads it:
  the standard is with Verilator 5.054. The disagreement is recorded under
  `docs/elaboration-coverage/disagreements/` and a differential test holds
  the programs against both references.
