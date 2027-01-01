- Name resolution now uses one check for diagnostics when evaluating
  constants in class specializations. If an unpacked array bound reaches
  the recursion limit, other bounds can still use the same parameters.
