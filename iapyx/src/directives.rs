//! Compiler directives the parser keeps as tokens, shared by name
//! resolution and elaboration (IEEE 1364-2005 clause 19).

use iapyx_preproc::directive::DEFAULT_NET_TYPES;
use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextSize;
use iapyx_syntax::SyntaxKind::{
    CHECKER_DECL, CONFIG_DECL, DIRECTIVE, INTERFACE_DECL, MODULE_DECL, NAME, PACKAGE_DECL,
    PROGRAM_DECL, UDP_DECL,
};
use iapyx_syntax::{Language, SyntaxNode, SyntaxToken};

use crate::design::NetType;
use crate::typing::scope::identifier_key;

/// The default net type by byte offset in one file (IEEE 1800 §6.10,
/// §22.8). `None` records an explicit `` `default_nettype none ``.
#[derive(Clone)]
pub(crate) struct NetTypeHistory {
    changes: Vec<(u32, Option<NetType>)>,
}

impl NetTypeHistory {
    /// Pass the previous file of the same compilation unit, if any.
    /// A malformed or misplaced directive leaves the preceding default in
    /// effect. Check the operand first so a directive with both faults is
    /// reported once, as the preprocessor reports it.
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
            let at = token.text_range().start;
            let mut words = text.split_whitespace();
            let directive = words.next().unwrap_or_default();
            let net = match directive {
                "`resetall" => Some(NetType::Wire),
                "`default_nettype" => match default_net_type(words.next()) {
                    Ok(net) => net,
                    Err(message) => {
                        report(&token, message);
                        continue;
                    }
                },
                _ => continue,
            };
            if let Some(element) = design_element_at(root, at, directive) {
                report(
                    &token,
                    format!("{directive}` is not allowed inside {element}"),
                );
                continue;
            }
            changes.push((at.as_u32(), net));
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

/// The net type the operand of `` `default_nettype `` names, `None` for
/// `none`, or what is wrong with the operand (IEEE 1800-2017 §22.8).
fn default_net_type(operand: Option<&str>) -> Result<Option<NetType>, String> {
    let Some(word) = operand else {
        return Err("`default_nettype` names no net type".to_owned());
    };
    if word == "none" {
        return Ok(None);
    }
    let Some(net) = NetType::parse(word) else {
        return Err(format!("`default_nettype {word}` names no net type"));
    };
    if !DEFAULT_NET_TYPES.contains(&word) {
        return Err(format!("`{word}` is not a valid default net type"));
    }
    Ok(Some(net))
}

/// The innermost declaration that forbids this directive at `offset`.
/// IEEE 1800-2017 §22.3 and §22.8 keep both directives outside all design
/// elements (§3.2). IEEE 1364-2005 excludes module definitions for
/// `` `default_nettype `` (§19.2) and module and UDP definitions for
/// `` `resetall `` (§19.6).
///
/// A node holds no trivia before its first token, and an element that is
/// closed holds none after its last, so a directive before the keyword of an
/// element, or after the keyword and the label that close it, is outside the
/// element. An element without its closing keyword holds the directives before
/// the token where the parser ends it.
pub(crate) fn design_element_at(
    root: &SyntaxNode,
    offset: TextSize,
    directive: &str,
) -> Option<String> {
    let verilog = root.language() == Language::Verilog2005;
    let mut found = None;
    let mut node = root.clone();
    while let Some(child) = node.child_at(offset) {
        let what = match child.kind() {
            MODULE_DECL => Some("module"),
            UDP_DECL if !verilog || directive == "`resetall" => Some("primitive"),
            _ if verilog => None,
            INTERFACE_DECL => Some("interface"),
            PROGRAM_DECL => Some("program"),
            PACKAGE_DECL => Some("package"),
            CHECKER_DECL => Some("checker"),
            CONFIG_DECL => Some("configuration"),
            _ => None,
        };
        if let Some(what) = what {
            found = Some((what, child.clone()));
        }
        node = child;
    }
    let (what, element) = found?;
    let name = match element.kind() {
        // A module, an interface and a program share one header (§A.1.2).
        MODULE_DECL | INTERFACE_DECL | PROGRAM_DECL => ast::ModuleDecl::from_syntax(element)
            .name()
            .map(str::to_owned),
        CONFIG_DECL => ast::ConfigDecl::from_syntax(element)
            .name()
            .map(str::to_owned),
        UDP_DECL => ast::UdpDecl::from_syntax(element).name().map(str::to_owned),
        _ => element.child_text(NAME).map(str::to_owned),
    };
    Some(match name {
        Some(name) => format!("the {what} `{}`", identifier_key(&name)),
        // A header the parser could not read declares no name.
        None => format!("a {what}"),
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
