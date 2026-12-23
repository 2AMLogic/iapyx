//! Time scales shared by hierarchy evaluation and design lowering.
//! IEEE 1364-2005 clause 19 and IEEE 1800 §3.14.2.

use iapyx_syntax::ast::{AstNode, Item, ModuleDecl, TimeunitDecl};
use iapyx_syntax::SyntaxKind::{DIRECTIVE, MODULE_ITEM};
use iapyx_syntax::SyntaxNode;

use super::{loc, Code, Diagnostic};
use crate::design::{Scale, TimeScale};

pub(super) struct UnitTiming {
    scale: Option<TimeScale>,
    directives: Vec<(u32, Option<TimeScale>)>,
}

impl UnitTiming {
    pub(super) fn collect(
        root: &SyntaxNode,
        file: usize,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Self {
        let mut scale = None;
        let mut directives = Vec::new();
        for token in root
            .descendant_tokens()
            .filter(|token| token.kind() == DIRECTIVE)
        {
            let text = super::super::strip_comments(token.text());
            let mut words = text.split_whitespace();
            let range = token.text_range();
            match words.next() {
                Some("`resetall") => scale = None,
                Some("`timescale") => {
                    let text = words.collect::<Vec<_>>().join(" ");
                    if let Some(parsed) = parse_time_scale(&text) {
                        scale = Some(parsed);
                    } else {
                        let message = if text.is_empty() {
                            "`timescale` gives no time unit".to_owned()
                        } else {
                            format!("`timescale` reads `{text}`, which is not a time unit with an optional precision")
                        };
                        diagnostics.push(Diagnostic::error(
                            Code::TimeScale,
                            loc(file, range),
                            message,
                        ));
                    }
                }
                _ => continue,
            }
            directives.push((range.start.as_u32(), scale));
        }
        let mut scale = None;
        for node in root.child_nodes(MODULE_ITEM) {
            if let Item::Timeunit(decl) = Item::from_node(node) {
                scale = apply_time_decl(scale, &decl, file, diagnostics);
            }
        }
        Self { scale, directives }
    }

    pub(super) fn module(
        &self,
        module: &ModuleDecl,
        file: usize,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<TimeScale> {
        let start = module.syntax().text_range().start.as_u32();
        let index = self.directives.partition_point(|(at, _)| *at <= start);
        let mut scale = index
            .checked_sub(1)
            .and_then(|index| self.directives[index].1)
            .or(self.scale);
        for decl in module.timeunits() {
            scale = apply_time_decl(scale, &decl, file, diagnostics);
        }
        scale.map(|mut scale| {
            if scale.precision.femtoseconds() > scale.unit.femtoseconds() {
                scale.precision = scale.unit;
            }
            scale
        })
    }
}

fn parse_time_scale(text: &str) -> Option<TimeScale> {
    let (unit, precision) = match text.split_once('/') {
        Some((unit, precision)) => (unit, Some(precision)),
        None => (text, None),
    };
    let unit = Scale::parse(unit)?;
    let precision = precision.map_or(Some(unit), Scale::parse)?;
    Some(TimeScale { unit, precision })
}

fn apply_time_decl(
    fallback: Option<TimeScale>,
    decl: &TimeunitDecl,
    file: usize,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<TimeScale> {
    let mut read = |text: &str| {
        let scale = parse_time_literal(text);
        if scale.is_none() {
            let range = decl
                .syntax()
                .first_token()
                .map_or_else(|| decl.syntax().text_range(), |token| token.text_range());
            diagnostics.push(Diagnostic::error(
                Code::TimeScale,
                loc(file, range),
                format!("`{text}` does not read as a time unit"),
            ));
        }
        scale
    };
    let Some(first) = read(decl.unit().unwrap_or_default()) else {
        return fallback;
    };
    let mut scale = fallback.unwrap_or(TimeScale {
        unit: first,
        precision: first,
    });
    if decl.keyword() == Some("timeunit") {
        scale.unit = first;
        if let Some(text) = decl.precision() {
            let Some(precision) = read(text) else {
                return fallback;
            };
            scale.precision = precision;
        }
    } else {
        scale.precision = first;
    }
    Some(scale)
}

/// The time literal of a `timeunit` or a `timeprecision` declaration as a
/// scale. An underscore may separate the digits of the number (IEEE 1800
/// §5.7.1), but may not be its first character: `1_0ns` reads as `10ns`.
fn parse_time_literal(text: &str) -> Option<Scale> {
    if !text.starts_with(|c: char| c.is_ascii_digit()) {
        return Scale::parse(text);
    }
    let end = text
        .find(|c: char| !c.is_ascii_digit() && c != '_')
        .unwrap_or(text.len());
    let digits: String = text[..end].chars().filter(|&c| c != '_').collect();
    Scale::parse(&format!("{digits}{}", &text[end..]))
}
