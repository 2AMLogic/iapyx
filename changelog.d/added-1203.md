- `iapyx::timing` says whether a timing check is violated: one elaborated
  `$setup`, `$hold`, `$setuphold`, `$recovery`, `$removal`, `$recrem`,
  `$width` or `$period`, its limits and the timed events of its signals into
  the violations, with edges and `&&&` conditions, and the next value of the
  notifier. Negative limits and the other checks are refused. Nothing runs it
  yet, and neither reference evaluates timing checks, so it has no
  differential test. `docs/gate-level.md` lists what is covered.
