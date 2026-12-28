- A `SETUPHOLD` entry of an SDF file annotates `$setup` with its first
  value and `$hold` with its second, a `RECREM` entry `$recovery` and
  `$removal` in the same way, as IEEE 1364-2001 Table 63 requires; each
  reached the combined `$setuphold` or `$recrem` check alone, so a cell that
  declares the separate checks warned that the entry matched no timing
  check and kept its limits. One entry annotates a cell with the combined
  check, the separate ones or both; a null value leaves the separate check's
  limit, and the edges and conditions of the entry restrict the separate
  checks as they do the combined one. A `SCOND` or `CCOND` reaches a check
  that has a timestamp or a timecheck condition, `$setuphold` and `$recrem`
  alone. A negative value is not given to a separate check, which takes
  none: it keeps its limit, and the entry is reported. See
  `docs/gate-level.md`, "Annotation".
