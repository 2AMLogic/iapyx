//! A hand-written lexer and recursive-descent parser for IEEE 1364-2005
//! Verilog and for IEEE 1800 SystemVerilog, its synthesizable half and
//! all of its verification half, producing a lossless
//! syntax tree (every token and trivia kept) and a typed view over it.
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
//!
//! The language is chosen per call. [`parse`] and [`lex`] read Verilog-2005,
//! where the words IEEE 1800 reserves are identifiers; [`parse_systemverilog`]
//! reads IEEE 1800, and [`parse_in`] and [`lex_in`] name either:
//!
//! ```
//! let source = "module m; always_comb begin a = ~b; end endmodule";
//! assert!(!iapyx_syntax::parse(source).is_ok());
//! assert!(iapyx_syntax::parse_systemverilog(source).is_ok());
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
pub mod string;
pub mod syntax;
pub mod syntax_kind;
pub mod text;

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

pub use diagnostics::{Diagnostic, Severity};
pub use green::{Event, GreenElement, GreenNode, GreenToken};
pub use lexer::{lex, lex_in, LexError, Lexed, RawToken};
pub use syntax::{dump, SyntaxElement, SyntaxNode, SyntaxToken};
pub use syntax_kind::SyntaxKind;
pub use text::{LineIndex, Span, TextRange, TextSize};

/// The language a text is read as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    /// IEEE 1364-2005 Verilog. The words IEEE 1800 reserves are
    /// identifiers here, as IEEE 1364-2005 requires.
    Verilog2005,
    /// IEEE 1800 SystemVerilog.
    SystemVerilog,
}

impl Language {
    /// Whether the language is IEEE 1800.
    pub fn is_systemverilog(self) -> bool {
        self == Self::SystemVerilog
    }

    /// Splits `source` into tokens, trivia included.
    pub fn lex(self, source: &str) -> Lexed {
        lex_in(source, self)
    }

    /// Lexes and parses the text of one file read in this language.
    pub fn parse(self, source: &str) -> Parse {
        parse_in(source, self)
    }
}

/// The result of parsing one file.
#[derive(Clone)]
pub struct Parse {
    source: Arc<str>,
    green: Arc<GreenNode>,
    language: Language,
    diagnostics: Vec<Diagnostic>,
    lines: LineIndex,
}

impl Parse {
    /// The root of the tree.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root_in(self.green.clone(), self.source.clone(), self.language)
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

/// Lexes and parses the text of one file as Verilog-2005, which need not
/// be preprocessed: a compiler directive is kept as trivia and a text macro
/// substitution as an opaque item.
pub fn parse(source: &str) -> Parse {
    parse_in(source, Language::Verilog2005)
}

/// Lexes and parses the text of one file in `language`.
pub fn parse_in(source: &str, language: Language) -> Parse {
    parser::parse_in(source, language)
}

/// Lexes and parses the text of one file as IEEE 1800 SystemVerilog.
pub fn parse_systemverilog(source: &str) -> Parse {
    parse_in(source, Language::SystemVerilog)
}
