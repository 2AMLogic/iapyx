//! A hierarchical name as the tree lays it out, read into its parts.

use std::fmt;

use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode};
use iapyx_syntax::SyntaxKind::*;

/// How two names of a path are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    /// `a.b`, or `a[i].b`.
    Member,
    /// `a::b`.
    Scope,
}

/// One name of a path, with the selects written after it.
#[derive(Clone, Debug)]
pub(crate) struct Segment {
    /// The name, an escaped identifier without its backslash.
    pub text: String,
    /// The `PATH_NAME` node.
    pub node: SyntaxNode,
    /// Whether the name is a system name, `$root`.
    pub system: bool,
    /// The keyword the name spells, for `this`, `local` and `super`.
    pub keyword: Option<&'static str>,
    /// The `[ ... ]` after the name.
    pub selects: Vec<SyntaxNode>,
    /// The parameter assignment on a qualifying class name.
    pub assignment: Option<SyntaxNode>,
}

#[derive(Clone, Debug)]
pub(crate) struct Path {
    pub segments: Vec<Segment>,
    /// The link between `segments[i]` and `segments[i + 1]`.
    pub links: Vec<Link>,
}

/// The name a `PATH_NAME` node spells: an escaped identifier reads as the
/// identifier it escapes (IEEE 1364-2005 §2.7.1).
pub(crate) fn identifier(node: &SyntaxNode) -> Option<String> {
    let token = node.first_token()?;
    Some(identifier_text(token.text()).to_owned())
}

pub(super) fn identifier_text(text: &str) -> &str {
    text.strip_prefix('\\').unwrap_or(text)
}

/// Whether the first token of `node` is one of the keywords a name may
/// start with.
fn keyword(node: &SyntaxNode) -> Option<&'static str> {
    let token = node.first_token()?;
    if !token.kind().is_keyword() {
        return None;
    }
    match token.text() {
        "this" => Some("this"),
        "local" => Some("local"),
        "super" => Some("super"),
        _ => None,
    }
}

/// Reads a `PATH_EXPR`: `a`, `a.b`, `a[0].b`, `pkg::a`, `$root.top.a` and
/// `local::a`.
pub(crate) fn parse(node: &SyntaxNode) -> Path {
    let mut path = Path {
        segments: Vec::new(),
        links: Vec::new(),
    };
    for element in node.children_with_tokens() {
        match element {
            SyntaxElement::Token(token) => match token.kind() {
                DOT => path.links.push(Link::Member),
                COLON2 => path.links.push(Link::Scope),
                _ => {}
            },
            SyntaxElement::Node(child) => match child.kind() {
                PATH_NAME => {
                    let Some(text) = identifier(&child) else {
                        continue;
                    };
                    path.segments.push(Segment {
                        text,
                        node: child.clone(),
                        system: child
                            .first_token()
                            .is_some_and(|token| token.kind() == SYSTEM_IDENT),
                        keyword: keyword(&child),
                        selects: Vec::new(),
                        assignment: None,
                    });
                }
                PARAM_VALUE_ASSIGNMENT => {
                    if let Some(last) = path.segments.last_mut() {
                        last.assignment = Some(child);
                    }
                }
                SELECT => {
                    if let Some(last) = path.segments.last_mut() {
                        last.selects.push(child);
                    }
                }
                _ => {}
            },
        }
    }
    path
}

impl Path {
    /// The name as written, without white space.
    pub(crate) fn text(&self) -> String {
        self.rendered(false)
    }

    fn rendered(&self, assignments: bool) -> String {
        let mut text = String::new();
        for (index, segment) in self.segments.iter().enumerate() {
            if index > 0 {
                text.push_str(match self.links.get(index - 1) {
                    Some(Link::Scope) => "::",
                    _ => ".",
                });
            }
            text.push_str(&segment.text);
            if assignments {
                if let Some(assignment) = &segment.assignment {
                    text.push_str(&assignment.text().replace(char::is_whitespace, ""));
                }
            }
            for select in &segment.selects {
                text.push_str(
                    &select
                        .children_with_tokens()
                        .map(|element| match element {
                            SyntaxElement::Token(token) => token.text().to_owned(),
                            SyntaxElement::Node(node) => node.text().to_owned(),
                        })
                        .collect::<String>()
                        .replace(char::is_whitespace, ""),
                );
            }
        }
        text
    }
}

/// Diagnostics quote the path with the parameter assignment of each class
/// name, such as `C#(3)::p`.
impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rendered(true))
    }
}
