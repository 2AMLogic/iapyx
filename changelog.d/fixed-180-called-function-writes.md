- Name resolution no longer reports a component of a virtual interface as
  part of the sensitivity list of `always_comb` or `always_latch` when a
  function the procedure calls writes it, or when it is the actual of an
  `output` or `inout` argument (IEEE 1800 §9.2.2.2.1).
