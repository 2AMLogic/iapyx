- The enums of `iapyx::design` whose variants each have one spelling
  (`GateKind`, `Section`, `TimingCheckKind`, `PulseStyle`, `NetType` and
  `TimeUnit`) are declared once, through a shared macro that derives each
  enum, its `ALL` list and both lookups from one table of rows. `ALL` is now
  public for every one of them and is a slice; `TimingCheckKind::ALL` and
  `PulseStyle::ALL` were arrays. A section of the language can no longer be
  left out of the elaboration coverage table without a test failing.
