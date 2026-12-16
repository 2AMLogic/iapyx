//! iapyx: a from-scratch Verilog and SystemVerilog simulator.
//!
//! This release holds the crate name and the first stage of elaboration,
//! [`elab`]: the hierarchy of instances a design elaborates to, with every
//! parameter and localparam evaluated per instance, the scopes the generate
//! constructs take, and the `defparam` overrides. The plan and the status
//! are in the repository: <https://github.com/2AMLogic/iapyx>.

pub mod elab;
