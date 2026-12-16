# iapyx

A from-scratch, MIT-licensed Rust simulator for Verilog and SystemVerilog.
This `0.0.0` release implements two stages of the front end.
`names` resolves scopes, packages, hierarchical names and interfaces over
the syntax tree of `iapyx-syntax`. `elab` builds the instance hierarchy,
evaluates parameters and localparams per instance, selects generate scopes
and applies `defparam` overrides. The repository tracks coverage for
[name resolution](../docs/name-resolution-coverage.md) and
[elaboration](../docs/elaboration-coverage.md).
The plan and status are at <https://github.com/2AMLogic/iapyx>.
