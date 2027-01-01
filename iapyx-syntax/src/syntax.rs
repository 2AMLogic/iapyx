//! The lossless syntax tree a parser produces, and the cursor types that
//! read it.
//!
//! Every byte of the source is in exactly one token of the tree, trivia
//! included, so the concatenation of every token's text in order is the
//! source text again. A [`SyntaxNode`] knows its kind, its range and its
//! children; it holds no reference to its parent, so a tree is shared by
//! copying a pointer.

use alloc::fmt::{self, Write as _};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use crate::green::{GreenElement, GreenNode, GreenToken};
use crate::syntax_kind::SyntaxKind;
use crate::text::{slice, TextRange, TextSize};
use crate::Language;

/// A node of the tree: a nonterminal with children.
#[derive(Clone)]
pub struct SyntaxNode {
    green: Arc<GreenNode>,
    offset: TextSize,
    source: Arc<str>,
    language: Language,
}

/// A token of the tree: a leaf with a kind, trivia included.
#[derive(Clone)]
pub struct SyntaxToken {
    green: GreenToken,
    offset: TextSize,
    source: Arc<str>,
}

/// A child of a node.
#[derive(Clone)]
pub enum SyntaxElement {
    Node(SyntaxNode),
    Token(SyntaxToken),
}

impl SyntaxNode {
    /// A cursor at the root of a Verilog-2005 green tree over `source`.
    pub fn new_root(green: Arc<GreenNode>, source: Arc<str>) -> Self {
        Self::new_root_in(green, source, Language::Verilog2005)
    }

    /// A cursor at the root of a green tree built in `language`.
    pub fn new_root_in(green: Arc<GreenNode>, source: Arc<str>, language: Language) -> Self {
        Self {
            green,
            offset: TextSize::new(0),
            source,
            language,
        }
    }

    /// The language the source was parsed in.
    pub fn language(&self) -> Language {
        self.language
    }

    pub fn kind(&self) -> SyntaxKind {
        self.green.kind()
    }

    /// Whether the parser recovered text in an `ERROR` node here or below.
    pub fn contains_error_node(&self) -> bool {
        self.green.contains_error_node()
    }

    /// The byte range of the node in the source.
    pub fn text_range(&self) -> TextRange {
        TextRange::new(self.offset, self.offset + self.green.text_len())
    }

    pub fn text(&self) -> &str {
        slice(&self.source, self.text_range())
    }

    /// The children that are nodes, in document order.
    pub fn children(&self) -> SyntaxNodeChildren {
        SyntaxNodeChildren {
            green: self.green.clone(),
            offset: self.offset,
            source: self.source.clone(),
            language: self.language,
            index: 0,
        }
    }

    /// Every child, tokens and trivia included.
    pub fn children_with_tokens(&self) -> SyntaxElementChildren {
        SyntaxElementChildren {
            green: self.green.clone(),
            offset: self.offset,
            source: self.source.clone(),
            language: self.language,
            index: 0,
        }
    }

    /// The first child node of a kind.
    pub fn child_node(&self, kind: SyntaxKind) -> Option<SyntaxNode> {
        self.children().find(|node| node.kind() == kind)
    }

    /// The children of a kind.
    pub fn child_nodes(&self, kind: SyntaxKind) -> impl Iterator<Item = SyntaxNode> {
        self.children().filter(move |node| node.kind() == kind)
    }

    /// The child node whose text holds the byte at `offset` of the source;
    /// `None` when a token holds it or it is outside this node. It does not
    /// scan the children, as a search of [`Self::children`] does.
    pub fn child_at(&self, offset: TextSize) -> Option<SyntaxNode> {
        if offset < self.offset {
            return None;
        }
        let index = self.green.child_index_at(offset - self.offset)?;
        let GreenElement::Node(node) = &self.green.children()[index] else {
            return None;
        };
        Some(SyntaxNode {
            green: node.clone(),
            offset: self.offset + self.green.child_offset(index),
            source: self.source.clone(),
            language: self.language,
        })
    }

    /// The first child node that is not an attribute instance: what an
    /// item holds after the attribute instances that precede it (IEEE
    /// 1364-2005 §5.1; IEEE 1800 §5.12).
    pub fn child_after_attributes(&self) -> Option<SyntaxNode> {
        self.children()
            .find(|node| node.kind() != SyntaxKind::ATTRIBUTE)
    }

    /// The first token in the node, trivia excluded.
    pub fn first_token(&self) -> Option<SyntaxToken> {
        self.descendant_tokens()
            .find(|token| !token.kind().is_trivia())
    }

    /// The last token in the node, trivia excluded.
    pub fn last_token(&self) -> Option<SyntaxToken> {
        let mut last = None;
        for token in self.descendant_tokens() {
            if !token.kind().is_trivia() {
                last = Some(token);
            }
        }
        last
    }

    /// Every token under the node, depth first, trivia included.
    pub fn descendant_tokens(&self) -> DescendantTokens {
        let mut tokens = DescendantTokens { levels: Vec::new() };
        tokens.levels.push(self.children_with_tokens());
        tokens
    }

    /// Every node under this one, depth first, itself excluded.
    pub fn descendants(&self) -> Descendants {
        Descendants {
            levels: vec![self.children()],
        }
    }

    /// The text of the first token of the first child node of a kind,
    /// sliced from the source.
    pub fn child_text(&self, kind: SyntaxKind) -> Option<&str> {
        let child = self.child_node(kind)?;
        Some(self.text_at(child.first_token()?.text_range()))
    }

    /// The text of the first token of the first descendant node of a kind,
    /// itself included.
    pub fn descendant_text(&self, kind: SyntaxKind) -> Option<&str> {
        let node = self.descendant(kind)?;
        Some(self.text_at(node.first_token()?.text_range()))
    }

    /// The source text at an absolute range inside this node.
    pub fn text_at(&self, range: TextRange) -> &str {
        slice(&self.source, range)
    }

    /// The text of the first token in the node, trivia excluded.
    pub fn first_token_text(&self) -> Option<&str> {
        let token = self.first_token()?;
        Some(slice(&self.source, token.text_range()))
    }

    /// The first descendant node of a kind, itself included, outermost
    /// first.
    pub fn descendant(&self, kind: SyntaxKind) -> Option<SyntaxNode> {
        if self.kind() == kind {
            return Some(self.clone());
        }
        self.descendants().find(|node| node.kind() == kind)
    }

    /// Whether the node holds no token that is not trivia.
    pub fn is_empty(&self) -> bool {
        self.first_token().is_none()
    }
}

impl SyntaxToken {
    pub fn kind(&self) -> SyntaxKind {
        self.green.kind()
    }

    pub fn text_range(&self) -> TextRange {
        TextRange::new(self.offset, self.offset + self.green.text_len())
    }

    pub fn text(&self) -> &str {
        slice(&self.source, self.text_range())
    }

    /// The byte range of the token, for slicing the source.
    pub fn range(&self) -> Range<usize> {
        let (start, end) = self.text_range().as_usize();
        start..end
    }

    /// Whether the token is trivia: white space, a comment or a directive.
    pub fn is_trivia(&self) -> bool {
        self.kind().is_trivia()
    }
}

/// Two cursors are equal when they point at the same node of the same
/// tree; a tree parsed again is a different tree.
impl PartialEq for SyntaxNode {
    fn eq(&self, other: &Self) -> bool {
        self.offset == other.offset
            && self.language == other.language
            && Arc::ptr_eq(&self.green, &other.green)
            && Arc::ptr_eq(&self.source, &other.source)
    }
}

impl Eq for SyntaxNode {}

impl PartialEq for SyntaxToken {
    fn eq(&self, other: &Self) -> bool {
        self.offset == other.offset
            && self.green == other.green
            && Arc::ptr_eq(&self.source, &other.source)
    }
}

impl Eq for SyntaxToken {}

impl PartialEq for SyntaxElement {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (SyntaxElement::Node(a), SyntaxElement::Node(b)) => a == b,
            (SyntaxElement::Token(a), SyntaxElement::Token(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for SyntaxElement {}

impl SyntaxElement {
    /// Whether the element is a trivia token.
    pub fn is_trivia(&self) -> bool {
        matches!(self, SyntaxElement::Token(token) if token.is_trivia())
    }

    pub fn kind(&self) -> SyntaxKind {
        match self {
            SyntaxElement::Node(node) => node.kind(),
            SyntaxElement::Token(token) => token.kind(),
        }
    }

    pub fn text_range(&self) -> TextRange {
        match self {
            SyntaxElement::Node(node) => node.text_range(),
            SyntaxElement::Token(token) => token.text_range(),
        }
    }

    pub fn into_node(self) -> Option<SyntaxNode> {
        match self {
            SyntaxElement::Node(node) => Some(node),
            SyntaxElement::Token(_) => None,
        }
    }

    pub fn into_token(self) -> Option<SyntaxToken> {
        match self {
            SyntaxElement::Node(_) => None,
            SyntaxElement::Token(token) => Some(token),
        }
    }
}

/// An iterator over the node children of a node. The children are
/// contiguous, so each one starts where the previous one ended.
#[derive(Clone)]
pub struct SyntaxNodeChildren {
    green: Arc<GreenNode>,
    offset: TextSize,
    source: Arc<str>,
    language: Language,
    index: usize,
}

impl Iterator for SyntaxNodeChildren {
    type Item = SyntaxNode;

    fn next(&mut self) -> Option<SyntaxNode> {
        loop {
            let child = self.green.children().get(self.index)?;
            let offset = self.offset;
            self.offset = self.offset + child.text_len();
            self.index += 1;
            if let GreenElement::Node(node) = child {
                return Some(SyntaxNode {
                    green: node.clone(),
                    offset,
                    source: self.source.clone(),
                    language: self.language,
                });
            }
        }
    }
}

/// An iterator over every child of a node, tokens and trivia included.
#[derive(Clone)]
pub struct SyntaxElementChildren {
    green: Arc<GreenNode>,
    offset: TextSize,
    source: Arc<str>,
    language: Language,
    index: usize,
}

impl Iterator for SyntaxElementChildren {
    type Item = SyntaxElement;

    fn next(&mut self) -> Option<SyntaxElement> {
        let child = self.green.children().get(self.index)?;
        let offset = self.offset;
        self.offset = self.offset + child.text_len();
        self.index += 1;
        let source = self.source.clone();
        Some(match child {
            GreenElement::Node(node) => SyntaxElement::Node(SyntaxNode {
                green: node.clone(),
                offset,
                source,
                language: self.language,
            }),
            GreenElement::Token(token) => SyntaxElement::Token(SyntaxToken {
                green: token.clone(),
                offset,
                source,
            }),
        })
    }
}

/// An iterator over every token under a node, depth first, each child
/// visited once.
#[derive(Clone)]
pub struct DescendantTokens {
    levels: Vec<SyntaxElementChildren>,
}

impl Iterator for DescendantTokens {
    type Item = SyntaxToken;

    fn next(&mut self) -> Option<SyntaxToken> {
        loop {
            let level = self.levels.last_mut()?;
            match level.next() {
                Some(SyntaxElement::Token(token)) => return Some(token),
                Some(SyntaxElement::Node(node)) => self.levels.push(node.children_with_tokens()),
                None => {
                    self.levels.pop();
                }
            }
        }
    }
}

/// An iterator over every node under a node, depth first, each child
/// visited once.
#[derive(Clone)]
pub struct Descendants {
    levels: Vec<SyntaxNodeChildren>,
}

impl Iterator for Descendants {
    type Item = SyntaxNode;

    fn next(&mut self) -> Option<SyntaxNode> {
        loop {
            let level = self.levels.last_mut()?;
            match level.next() {
                Some(node) => {
                    self.levels.push(node.children());
                    return Some(node);
                }
                None => {
                    self.levels.pop();
                }
            }
        }
    }
}

/// A tree printed one element per line: its kind, its byte range and, for
/// a token, its text.
pub fn dump(node: &SyntaxNode) -> String {
    let mut out = String::new();
    dump_into(&mut out, node);
    out
}

/// Walks the tree with a stack of the levels still being printed: a recursive
/// walk went one level per nested node and overflowed the stack on a tree as
/// deep as a long binary chain.
fn dump_into(out: &mut String, root: &SyntaxNode) {
    let (start, end) = root.text_range().as_usize();
    let _ = writeln!(out, "{:?}@{}..{}", root.kind(), start, end);
    let mut levels = vec![(root.children_with_tokens(), 0)];
    while let Some((children, depth)) = levels.last_mut() {
        let Some(element) = children.next() else {
            levels.pop();
            continue;
        };
        let depth = *depth + 1;
        for _ in 0..depth {
            out.push_str("  ");
        }
        match element {
            SyntaxElement::Node(node) => {
                let (start, end) = node.text_range().as_usize();
                let _ = writeln!(out, "{:?}@{}..{}", node.kind(), start, end);
                levels.push((node.children_with_tokens(), depth));
            }
            SyntaxElement::Token(token) => {
                let (start, end) = token.text_range().as_usize();
                let _ = writeln!(
                    out,
                    "{:?}@{}..{} {:?}",
                    token.kind(),
                    start,
                    end,
                    token.text()
                );
            }
        }
    }
}

impl fmt::Debug for SyntaxNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&dump(self))
    }
}

impl fmt::Debug for SyntaxToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?}@{:?} {:?}",
            self.kind(),
            self.text_range(),
            self.text()
        )
    }
}
