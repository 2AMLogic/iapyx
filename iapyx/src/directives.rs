//! The compiler directives the parser keeps as tokens, read once for name
//! resolution and for elaboration (IEEE 1364-2005 clause 19). What each
//! layer does with a directive, and how far it carries its effect, stays in
//! the layer.

use iapyx_syntax::SyntaxKind::DIRECTIVE;
use iapyx_syntax::{SyntaxNode, SyntaxToken};

use crate::design::NetType;
use crate::elab::net_type;

/// What a directive makes of an undeclared name in the positions of an
/// implicit net (IEEE 1800 §6.10) from where it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DefaultNettype {
    /// The name declares a net of this type: `` `default_nettype tri ``, or
    /// the `wire` that `` `resetall `` restores.
    Net(NetType),
    /// `` `default_nettype none ``: no net is declared.
    Forbidden,
    /// The word is no net type, so the directive changes nothing.
    Unknown(String),
    /// The directive gives no word, so it changes nothing.
    Missing,
}

/// The `` `default_nettype `` and `` `resetall `` directives of a file, in
/// order.
pub(crate) fn default_nettypes(
    root: &SyntaxNode,
) -> impl Iterator<Item = (SyntaxToken, DefaultNettype)> + use<> {
    root.descendant_tokens()
        .filter(|token| token.kind() == DIRECTIVE)
        .filter_map(|token| {
            let text = strip_comments(token.text());
            let mut words = text.split_whitespace();
            let read = match (words.next()?, words.next()) {
                ("`resetall", _) => DefaultNettype::Net(NetType::Wire),
                ("`default_nettype", Some("none")) => DefaultNettype::Forbidden,
                ("`default_nettype", Some(word)) => net_type(word).map_or_else(
                    || DefaultNettype::Unknown(word.to_owned()),
                    DefaultNettype::Net,
                ),
                ("`default_nettype", None) => DefaultNettype::Missing,
                _ => return None,
            };
            Some((token, read))
        })
}

/// The directive text without its `//` and `/* */` comments, each of which
/// reads as a space (IEEE 1364-2005 §3.2).
pub(crate) fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('/') {
        let after = &rest[at + 1..];
        if after.starts_with('/') {
            out.push_str(&rest[..at]);
            rest = after.find('\n').map_or("", |end| &after[end..]);
        } else if let Some(body) = after.strip_prefix('*') {
            out.push_str(&rest[..at]);
            out.push(' ');
            rest = body.find("*/").map_or("", |end| &body[end + 2..]);
        } else {
            out.push_str(&rest[..=at]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}
