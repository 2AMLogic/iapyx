//! iapyx: a from-scratch Verilog and SystemVerilog simulator.
//!
//! This crate holds the elaborated design representation, [`design`], and
//! the elaborator that builds it from a syntax tree, [`elab`]. The [`typing`] module
//! provides data types, expression typing and constant evaluation. Nothing
//! simulates yet: the kernel that runs a design is planned. The design of
//! the representation is in `docs/elaborated-design.md`, and what
//! elaboration reads, by language section, is in
//! `docs/elaboration-coverage.md`.

#![forbid(unsafe_code)]

pub mod design;
pub mod elab;
pub mod typing;
