//! A hand-written lexer and recursive-descent parser for IEEE 1364-2005
//! Verilog, producing a lossless syntax tree (every token and trivia kept)
//! and a typed view over it.
//!
//! [`parse`] takes the text of one file and returns a [`Parse`]: the tree,
//! every diagnostic, and the line index that gives an offset its line and
//! column. Parsing never fails: a bad construct is reported, skipped to the
//! next boundary and the rest of the file is parsed, so one run reports
//! several diagnostics. The tree keeps every byte, trivia included, so
//! `tree.text()` is the source text again.
//!
//! ```
//! let parse = iapyx_syntax::parse("module m; wire w; endmodule\n");
//! assert!(parse.diagnostics().is_empty());
//! assert_eq!(parse.syntax().text(), "module m; wire w; endmodule\n");
//! assert_eq!(parse.syntax().child_node(iapyx_syntax::SyntaxKind::MODULE_DECL).unwrap().text(), "module m; wire w; endmodule");
//! ```

#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

extern crate alloc;

pub mod ast;
pub mod diagnostics;
pub mod green;
pub mod lexer;
pub mod parser;
pub mod syntax;
pub mod syntax_kind;
pub mod text;

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

pub use diagnostics::{Diagnostic, Severity};
pub use green::{Event, GreenElement, GreenNode, GreenToken};
pub use lexer::{lex, LexError, Lexed, RawToken};
pub use syntax::{dump, SyntaxElement, SyntaxNode, SyntaxToken};
pub use syntax_kind::SyntaxKind;
pub use text::{LineIndex, Span, TextRange, TextSize};

/// The result of parsing one file.
#[derive(Clone)]
pub struct Parse {
    source: Arc<str>,
    green: Arc<GreenNode>,
    diagnostics: Vec<Diagnostic>,
    lines: LineIndex,
}

impl Parse {
    /// The root of the tree.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone(), self.source.clone())
    }

    /// The source text, whole.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Every diagnostic, in the order the parser found them.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Whether the file parsed without an error.
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    /// The line index: an offset to its line and column.
    pub fn line_index(&self) -> &LineIndex {
        &self.lines
    }

    /// Every diagnostic rendered as `file:line:column: error: message`, one
    /// per line, in source order.
    pub fn render(&self, file: &str) -> String {
        diagnostics::render_all(&self.diagnostics, file, &self.source, &self.lines)
    }
}

impl core::fmt::Debug for Parse {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Parse")
            .field("diagnostics", &self.diagnostics)
            .field("tree", &self.syntax())
            .finish()
    }
}

/// Lexes and parses the text of one file, which need not be preprocessed:
/// a compiler directive is kept as trivia and a text macro substitution
/// as an opaque item.
pub fn parse(source: &str) -> Parse {
    parser::parse(source)
}
