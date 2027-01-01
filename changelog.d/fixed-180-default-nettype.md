- Name resolution now records the built-in net type of an implicit net
  where it is declared, along with explicit net types on nets and ports.
  A missing or invalid `default_nettype` operand is reported at the
  directive and leaves the previous default in effect (IEEE 1800 §6.10,
  §22.8 and IEEE 1364-2005 §4.5, clause 19). Elaboration classifies
  these errors as syntax errors. The command prints each directive
  error once even when both preprocessing and elaboration detect it.
