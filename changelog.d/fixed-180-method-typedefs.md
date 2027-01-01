- Name resolution now checks method argument and return types through
  typedefs, including associative array indexes. It reports a mismatch
  at the external definition or override and shows what each name means
  in its scope. Method bounds can also refer to constants through a class
  or `$unit` (IEEE 1800 §6.18, §6.22.1, §7.8, §8.20, §8.24, #180).
