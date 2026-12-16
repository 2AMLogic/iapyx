# iapyx

A from-scratch, MIT-licensed Rust simulator for Verilog and SystemVerilog.
The `elab` module builds the instance hierarchy, resolves parameters and
localparams per instance, builds generate scopes and applies `defparam`
overrides. The `typing` module provides data types, expression typing and
constant evaluation. Nothing simulates yet. See the repository for the
[plan and status](https://github.com/2AMLogic/iapyx).
