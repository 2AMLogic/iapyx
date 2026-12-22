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
- An instance that writes `.*` more than once in its port connections, such
  as `leaf u(.*, .*);` and `leaf u(.*, .a(p), .*);`, is refused with one
  error at each `.*` after the first, by elaboration and by name resolution
  alike, where both accepted the list and connected the ports from the last
  `.*` written. IEEE 1800-2017 gives a list one: "The .* token shall appear
  at most once in a list of port connections" (Annex A, footnote 29, on
  `list_of_port_connections` and `list_of_checker_port_connections`), and
  "The .* token can only appear at most once in the port list" (§23.3.2.4).
  The first `.*` is now the one that connects, and a later one connects
  nothing. Name resolution reports it in the instance of a module, an
  interface, a program and a checker and in the instantiation of a `bind`.
  Verilator 5.054 refuses each form at the same position, with `Duplicate
  .* in an instance`, and Icarus Verilog 13.0 accepts each it reads,
  measured with the pinned releases on 2026-12-22;
  `docs/elaboration-coverage.md` and `docs/name-resolution-coverage.md`
  record the disagreement. The rule is a fifth refusal of
  `match_connections`, beside the four of the entry above.
