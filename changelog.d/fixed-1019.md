- A `defparam` whose target starts at `$root` (IEEE 1364-2005 §12.2.1;
  IEEE 1800 §23.3.1, §23.10.2, A.9.3) sets the parameter of the instance
  its path leads to, from any module the defparam is written in. The first
  name after `$root` is a top-level instance and no scope is searched
  upward, and the path leads through an instance, an element of an
  instance array and into a second top-level module as one without
  `$root` does: `defparam $root.top.u.P = 3;` gives `P` the value 3. The
  target was reported as not elaborated yet and its value was not applied.
  A name of the path that is not found, at its start, in its middle or as
  the parameter, is now an error at the name. Icarus Verilog 13.0 and
  Verilator 5.054 refuse the form with a syntax error, which
  `docs/elaboration-coverage.md` records.
