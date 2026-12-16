//! iapyx: a from-scratch Verilog and SystemVerilog simulator.
//!
//! The [`elab`] module builds the instance hierarchy and resolves parameters,
//! generate constructs and `defparam` overrides. The [`typing`] module
//! provides data types, expression typing and constant evaluation. See
//! <https://github.com/2AMLogic/iapyx> for the plan and status.

#![forbid(unsafe_code)]

pub mod elab;
pub mod typing;
