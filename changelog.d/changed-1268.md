- `iapyx::vcd` writes the `$date` and `$version` header sections of IEEE
  1800-2017 §21.7.2 (#1268). `Writer::new` takes them in a `Header`, with the
  time scale, and refuses a text containing `$end`.
