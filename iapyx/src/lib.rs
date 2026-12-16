//! iapyx: a from-scratch Verilog and SystemVerilog simulator.
//!
//! [`names`] resolves scopes, packages, hierarchical names and interfaces
//! over the syntax tree. [`elab`] reads parsed compilation units directly
//! and builds the [`design`] tables for the planned simulation kernel.
//! See `docs/name-resolution-coverage.md` and `docs/elaboration-coverage.md`
//! for coverage by language section and `docs/elaborated-design.md` for
//! the design representation.

#![forbid(unsafe_code)]

pub mod design;
pub mod elab;
pub mod names;
