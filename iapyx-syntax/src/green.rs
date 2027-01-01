//! The immutable, position-independent tree every syntax node points at.
//!
//! A green tree holds kinds and lengths only: a token is its kind and its
//! byte length, and a node is its kind, its children and the offsets at
//! which they start. Nothing in it refers to the source text, so the text
//! is sliced once, from the range a node's offset and length give.

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::mem;

use crate::syntax_kind::SyntaxKind;
use crate::text::TextSize;

/// A leaf: a token's kind and length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GreenToken {
    kind: SyntaxKind,
    len: TextSize,
}

impl GreenToken {
    pub fn new(kind: SyntaxKind, len: TextSize) -> Self {
        Self { kind, len }
    }

    pub fn kind(&self) -> SyntaxKind {
        self.kind
    }

    pub fn text_len(&self) -> TextSize {
        self.len
    }
}

/// A child of a green node.
#[derive(Debug, Clone)]
pub enum GreenElement {
    Node(Arc<GreenNode>),
    Token(GreenToken),
}

impl GreenElement {
    pub fn text_len(&self) -> TextSize {
        match self {
            GreenElement::Node(node) => node.text_len(),
            GreenElement::Token(token) => token.text_len(),
        }
    }

    pub fn kind(&self) -> SyntaxKind {
        match self {
            GreenElement::Node(node) => node.kind(),
            GreenElement::Token(token) => token.kind(),
        }
    }
}

/// A node of the green tree: its kind, its children and where each child
/// starts, relative to the node.
pub struct GreenNode {
    kind: SyntaxKind,
    contains_error_node: bool,
    text_len: TextSize,
    children: Vec<GreenElement>,
    offsets: Vec<TextSize>,
}

impl GreenNode {
    /// Builds a node from its children, checking that they are contiguous
    /// in length; a child wider than the parent's length cannot happen
    /// because the parent's length is their sum.
    pub fn new(kind: SyntaxKind, children: Vec<GreenElement>) -> Self {
        let mut offsets = Vec::with_capacity(children.len() + 1);
        let mut text_len = TextSize::new(0);
        offsets.push(text_len);
        let mut contains_error_node = kind == SyntaxKind::ERROR;
        for child in &children {
            contains_error_node |=
                matches!(child, GreenElement::Node(node) if node.contains_error_node);
            text_len = TextSize::new(text_len.as_u32() + child.text_len().as_u32());
            offsets.push(text_len);
        }
        Self {
            kind,
            text_len,
            children,
            offsets,
            contains_error_node,
        }
    }

    pub(crate) fn contains_error_node(&self) -> bool {
        self.contains_error_node
    }

    pub fn kind(&self) -> SyntaxKind {
        self.kind
    }

    pub fn text_len(&self) -> TextSize {
        self.text_len
    }

    pub fn children(&self) -> &[GreenElement] {
        &self.children
    }

    /// The offset of the `index`-th child relative to this node.
    pub fn child_offset(&self, index: usize) -> TextSize {
        self.offsets[index]
    }

    /// The index of the child that holds the byte at `offset`, relative to
    /// this node; `None` past its end.
    pub(crate) fn child_index_at(&self, offset: TextSize) -> Option<usize> {
        // The last child that starts at or before `offset`. An empty child
        // starts where the next one does, so it is never the last.
        (offset < self.text_len).then(|| self.offsets.partition_point(|&start| start <= offset) - 1)
    }
}

impl Drop for GreenNode {
    /// Releases the subtree iteratively. The default drop recursed once per
    /// nesting level, and a left-associative binary chain is one level per
    /// operator, so a long valid expression overflowed the stack when its
    /// tree was dropped.
    fn drop(&mut self) {
        let mut work = mem::take(&mut self.children);
        while let Some(element) = work.pop() {
            if let GreenElement::Node(node) = element {
                // Only the last owner unpacks a node: one that another parent
                // or a cursor still holds is released here and dropped there.
                if let Ok(mut node) = Arc::try_unwrap(node) {
                    work.append(&mut node.children);
                }
            }
        }
    }
}

impl fmt::Debug for GreenNode {
    /// Prints the subtree in the layout a derived `Debug` gives `{:?}`,
    /// walking it with a stack of the nodes still open: each is closed with
    /// its `offsets` once its children are printed. The derived impl recursed
    /// once per nesting level, and a left-associative binary chain is one
    /// level per operator, so formatting a long valid expression overflowed
    /// the stack. `{:#?}` prints the same line: an indented layout would have
    /// to continue the indentation of whatever value encloses this node,
    /// which the walk cannot see.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Each entry is a node whose children are still being printed, and
        // how many of them are printed.
        let mut open = vec![(self, 0)];
        write_head(f, self)?;
        while let Some(&(node, printed)) = open.last() {
            if printed == node.children.len() {
                write!(f, "], offsets: {:?} }}", node.offsets)?;
                open.pop();
                // Every node but the root is printed inside a `Node(`.
                if !open.is_empty() {
                    f.write_str(")")?;
                }
                continue;
            }
            open.last_mut().unwrap().1 += 1;
            if printed > 0 {
                f.write_str(", ")?;
            }
            match &node.children[printed] {
                GreenElement::Token(token) => write!(f, "Token({token:?})")?,
                GreenElement::Node(child) => {
                    f.write_str("Node(")?;
                    open.push((child.as_ref(), 0));
                    write_head(f, child)?;
                }
            }
        }
        Ok(())
    }
}

/// The fields of a node up to the bracket that opens its children; the
/// `Debug` for `GreenNode` closes them once the children are printed.
fn write_head(f: &mut fmt::Formatter<'_>, node: &GreenNode) -> fmt::Result {
    write!(
        f,
        "GreenNode {{ kind: {:?}, text_len: {:?}, children: [",
        node.kind, node.text_len
    )
}

/// The events a parser emits in the order it reads the text: open a node,
/// read a token, close a node. [`TreeBuilder`] turns them into a green tree.
#[derive(Debug, Clone, Copy)]
pub enum Event {
    Start(SyntaxKind),
    Token(SyntaxKind, TextSize),
    Finish,
}

/// Turns a sequence of [`Event`] into a green tree.
#[derive(Debug, Default)]
pub struct TreeBuilder {
    parents: Vec<(SyntaxKind, usize, TextSize)>,
    children: Vec<GreenElement>,
    text_len: TextSize,
}

impl TreeBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(&mut self, kind: SyntaxKind) {
        self.parents
            .push((kind, self.children.len(), self.text_len));
    }

    pub fn token(&mut self, kind: SyntaxKind, len: TextSize) {
        self.text_len = TextSize::new(self.text_len.as_u32() + len.as_u32());
        self.children
            .push(GreenElement::Token(GreenToken::new(kind, len)));
    }

    /// Closes the innermost open node.
    pub fn finish(&mut self) {
        let (kind, first_child, started_at) = self.parents.pop().expect("finish without a start");
        let inner = self.children.split_off(first_child);
        let node = GreenNode::new(kind, inner);
        let len = node.text_len();
        debug_assert_eq!(
            TextSize::new(started_at.as_u32() + len.as_u32()),
            self.text_len
        );
        self.children.push(GreenElement::Node(Arc::new(node)));
    }

    /// The tree, once every open node is closed.
    pub fn finish_tree(mut self) -> Arc<GreenNode> {
        match self.children.pop() {
            Some(GreenElement::Node(root)) => root,
            _ => Arc::new(GreenNode::new(SyntaxKind::SOURCE_FILE, Vec::new())),
        }
    }
}

/// A boxed slice of events, as the parser hands them over.
pub type Events = Box<[Event]>;
