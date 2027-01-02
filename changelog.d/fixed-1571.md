- Constant functions now check the bodies of functions called in an empty
  `foreach` or a skipped `for` step. An invalid assignment in the called
  function is reported at the assignment even though the call never runs
  (#1571).
