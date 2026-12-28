- A pure evaluator of the built-in gate and switch primitives:
  `iapyx::design::gate::evaluate` returns the scalar drive, the value and
  the strength of each of its sides, of every output of an instance of
  `and` to `notif1`, the `nmos`, `pmos`, `cmos` and resistive switches and
  the pull sources, from its terminal values and strengths, with the `L`
  and `H` of an unknown control and the strength reduction of a resistive
  switch. It is checked by the clause-derived tables of IEEE 1364-2005
  clause 7 and by a differential test against the pinned references,
  `iapyx/tests/gate_differential.rs`, run by the `pinned-oracles` job; see
  `docs/gates.md`.
