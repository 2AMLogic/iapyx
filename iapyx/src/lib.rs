//! iapyx: a from-scratch Verilog and SystemVerilog simulator.
//!
//! [`names`] resolves scopes, packages, hierarchical names and interfaces
//! over the syntax tree. [`typing`] types expressions and evaluates constants.
//! [`elab`] reads parsed compilation units directly and builds the [`design`]
//! tables for the planned simulation kernel. Coverage by language section is
//! in `docs/name-resolution-coverage.md`, `docs/typing-coverage.md` and
//! `docs/elaboration-coverage.md`. See `docs/elaborated-design.md` for the
//! design representation.

#![forbid(unsafe_code)]

pub mod design;
pub mod elab;
pub mod names;
pub mod typing;
