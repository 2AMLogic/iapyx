//! iapyx: a from-scratch Verilog and SystemVerilog simulator.
//!
//! [`names`] resolves scopes, packages, hierarchical names and interfaces
//! over the syntax tree. [`typing`] types expressions and evaluates constants.
//! [`elab`] reads parsed compilation units directly and builds the [`design`]
//! tables for the planned simulation kernel. [`udp`] evaluates the tables of
//! the user-defined primitives of a design. [`sdf`] reads delay files and
//! [`sdf::annotate()`] matches them against an [`elab::SdfElaboration`]. [`memfile`]
//! reads and writes the memory files of `$readmemb`, `$readmemh`, `$writememb`
//! and `$writememh`, and [`scan`] reads the formatted input of `$sscanf` and
//! `$fscanf` into the values they assign. [`files`] is the file table of one
//! simulation instance, behind `$fopen`, `$fread` and the other file calls.
//! [`timing`] says whether a timing check is violated by a list of events.
//! [`path_delay`] chooses the delay of
//! a module path and filters pulses. [`plusargs`] evaluates `$test$plusargs`
//! and `$value$plusargs` over a list of arguments, and [`random`] computes
//! explicitly seeded legacy random draws and holds the SystemVerilog
//! generators of processes and objects. These tasks and functions await
//! execution support. [`vcd`] writes a waveform from a stream of
//! changes, and [`evcd`] the extended port dumps of `$dumpports`. [`vpi`] is
//! the read-only object lookup over a design, the handle table and the callback
//! registry that the VPI routines will use. Coverage by language section is in
//! `docs/name-resolution-coverage.md`, `docs/typing-coverage.md` and
//! `docs/elaboration-coverage.md`. See `docs/elaborated-design.md` for the
//! design representation. The connections of an instantiation are matched
//! to the ports of its definition once, for name resolution and for
//! elaboration alike, and the rules of the body of a task or a function that
//! need neither a type nor a scope are decided once for elaboration and for
//! the constant-function reader.

#![forbid(unsafe_code)]

mod body_rules;
mod connections;

pub mod design;
mod directives;
pub mod elab;
pub mod evcd;
pub mod files;
pub mod format;
mod lvalue;
pub mod memfile;
pub mod names;
pub mod path_delay;
pub mod plusargs;
pub mod random;
pub mod scan;
pub mod sdf;
mod time_rules;
pub mod timing;
pub mod typing;
pub mod udp;
pub mod vcd;
pub mod vpi;
pub mod vpi_value;
