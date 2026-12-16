//! iapyx: a from-scratch Verilog and SystemVerilog simulator.
//!
//! This release holds the crate name and the first part of the elaboration
//! stage, the module [`typing`]: the type system, the typing of expressions
//! and the evaluation of constant expressions. Nothing simulates yet. See
//! <https://github.com/2AMLogic/iapyx> for the plan and status.

#![forbid(unsafe_code)]

pub mod typing;
