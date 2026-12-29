- `iapyx::evcd` now follows IEEE 1800-2017 §21.7: a strong driver against a
  weak one is recorded as `d`, `u`, `l` or `h`, only ports whose value
  changed are listed, each module has one `$scope` with its full path, the
  header has `$date` and `$version` (`Writer::new` takes them in a `Header`),
  and `$dumpportsoff` and `$dumpportson` in one time step both write their
  sections.
