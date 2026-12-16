# iapyx

A from-scratch, MIT-licensed Rust simulator for Verilog and SystemVerilog.
This `0.0.0` release holds the name and the first stage of elaboration,
`elab`: the hierarchy of instances a design elaborates to, with every
parameter and localparam evaluated per instance, the scopes the generate
constructs take, and the `defparam` overrides. Its coverage by language
section is in the repository, `docs/elaboration-coverage.md`. The plan and
status are at <https://github.com/2AMLogic/iapyx>.
