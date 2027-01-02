//! Compiler directives the parser keeps as tokens, shared by name
//! resolution and elaboration (IEEE 1364-2005 clause 19).

use iapyx_preproc::directive::DEFAULT_NET_TYPES;
use iapyx_syntax::SyntaxKind::DIRECTIVE;
use iapyx_syntax::{SyntaxNode, SyntaxToken};

use crate::design::NetType;

/// The default net type by byte offset in one file (IEEE 1800 §6.10,
/// §22.8). `None` records an explicit `` `default_nettype none ``.
#[derive(Clone)]
pub(crate) struct NetTypeHistory {
    changes: Vec<(u32, Option<NetType>)>,
}

impl NetTypeHistory {
    /// Pass the previous file of the same compilation unit, if any.
    /// A malformed directive leaves the preceding default in effect.
    pub(crate) fn read(
        root: &SyntaxNode,
        previous: Option<&Self>,
        mut report: impl FnMut(&SyntaxToken, String),
    ) -> Self {
        let mut changes = Vec::new();
        if let Some(&(_, net)) = previous.and_then(|history| history.changes.last()) {
            changes.push((0, net));
        }
        for token in root
            .descendant_tokens()
            .filter(|token| token.kind() == DIRECTIVE)
        {
            let text = strip_comments(token.text());
            let mut words = text.split_whitespace();
            let net = match (words.next(), words.next()) {
                (Some("`resetall"), _) => Some(NetType::Wire),
                (Some("`default_nettype"), Some("none")) => None,
                (Some("`default_nettype"), Some(word)) => {
                    let Some(net) = NetType::parse(word) else {
                        report(
                            &token,
                            format!("`default_nettype {word}` names no net type"),
                        );
                        continue;
                    };
                    if !DEFAULT_NET_TYPES.contains(&word) {
                        report(&token, format!("`{word}` is not a valid default net type"));
                        continue;
                    }
                    Some(net)
                }
                (Some("`default_nettype"), None) => {
                    report(&token, "`default_nettype` names no net type".to_owned());
                    continue;
                }
                _ => continue,
            };
            changes.push((token.text_range().start.as_u32(), net));
        }
        Self { changes }
    }

    /// Each compilation unit starts with `wire`.
    pub(crate) fn at(&self, offset: u32) -> Option<NetType> {
        let end = self.changes.partition_point(|(at, _)| *at <= offset);
        self.changes[..end]
            .last()
            .map_or(Some(NetType::Wire), |&(_, net)| net)
    }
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
