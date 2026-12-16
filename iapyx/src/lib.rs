//! iapyx: a from-scratch Verilog and SystemVerilog simulator.
//!
//! [`names`] resolves scopes, packages, hierarchical names and interfaces
//! over the syntax tree. [`elab`] elaborates the instance hierarchy,
//! evaluates parameters and localparams per instance, selects generate
//! scopes and applies `defparam` overrides.
//! See <https://github.com/2AMLogic/iapyx> for the plan and status.

pub mod elab;
pub mod names;
