- A block label that spells the genvar of the generate loop the block stands
  in is reported as declared twice, as the standard gives: each block of a
  loop generate construct declares an implicit localparam with the name of
  the loop index (IEEE 1800-2017 §27.4), and the label declares that name
  again in the block name space of the block (§3.13, §23.9). Verilator 5.054
  refuses each program, with the genvar declared apart for the loop and
  declared in the header of the loop; Icarus Verilog 13.0 reads it. The
  disagreement is recorded under `docs/elaboration-coverage/disagreements/`
  and a differential test holds both programs against both references.
