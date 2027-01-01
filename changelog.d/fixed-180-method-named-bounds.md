- Name resolution compares the array bounds and packed ranges of a method
  with its prototype when they name a local parameter, or a parameter of a
  package or of the compilation unit. Each header is read in its own scope
  (IEEE 1800 §8.20, §8.24), and a report gives the type a bound was read as.
  A `min:typ:max` bound is no longer compared: its value depends on the
  delay selection of a run (#180).
