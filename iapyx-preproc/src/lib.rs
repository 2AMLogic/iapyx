//! The Verilog and SystemVerilog preprocessor.
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

pub mod diagnostic;
pub mod directive;
mod macros;
pub mod preprocessor;
pub mod scan;
pub mod source;

pub use diagnostic::{Diagnostic, Diagnostics, Severity};
pub use preprocessor::{
    preprocess, preprocess_for_elaboration, preprocess_with, FsLoader, Loader, Options,
    Preprocessed,
};
pub use source::{Expansion, FileId, Origin, Position, SourceFile, SourceMap, Span};
