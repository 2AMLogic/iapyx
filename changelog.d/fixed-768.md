- An instantiation that mixes positional and named port connections, such
  as `leaf u(p, .b(q), .y(r));`, `leaf u(.*, p);` and `leaf u(p, .*);`, is
  refused by elaboration with one error at the first connection written in
  the other form than the first, where the `iapyx` command accepted all
  three and reported `leaf u(.a(p), q, r)` and `leaf u(p, .a(q), .y(r))` as
  a port connected twice. "Positional and named module port connections
  shall not be mixed in the same module instantiation" (IEEE 1800-2017
  §23.3.2): name resolution already held the rule, Icarus Verilog 13.0
  refuses each form with a syntax error, and so does Verilator, with
  `Mixing positional and .*/named instantiation connection` (measured with
  the unpinned local 5.050 on 2026-12-22; `tools/oracle/pins.toml` pins
  5.054, which the `pinned-oracles` job runs). The connections of an
  instantiation are now matched to the ports of its definition by one
  function, `match_connections`, that name resolution and elaboration both
  read: which port a connection reaches by position or by name, which ports
  `.*` connects, and the four refusals, a port the definition does not
  have, a connection past the last port, a port connected twice and mixed
  forms. Each layer keeps the wording and the position of its diagnostics,
  and a connection of a mixed list connects nothing.
