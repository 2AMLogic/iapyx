- A part select whose bounds run against the direction of the declaration,
  `a[1:2]` of `input [3:0] a`, is read in the branch of an `if` that a
  constant condition never takes, as Icarus Verilog 13.0 reads it: the
  `else` of `if (P == 2)`, the branch `if (1'b0)` leaves and the branch an
  `initial if (P != 2)` leaves elaborate with no diagnostic, where each was
  refused and the corpus designs `axil-adapter` and `axi-adapter` did not
  elaborate. A select in a statement that can run, under a condition that
  is not constant or holds an unknown bit, in the branch a constant
  condition takes, and in an arm of `?:` or of `case` is refused as before.
  IEEE 1800-2017 §11.5.1 gives no exception for a statement that cannot
  run;
  `docs/elaboration-coverage/disagreements/1071-reversed-select-untaken-branch.md`
  records the departure, and that IEEE 1364-2005 §5.2.1 has not been read
  for it. Verilator reads every form, warning `SELRANGE`.
