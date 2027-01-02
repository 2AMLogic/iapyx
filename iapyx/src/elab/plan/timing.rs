//! Time scales shared by hierarchy evaluation and design lowering.
//! IEEE 1364-2005 clause 19 and IEEE 1800 §3.14.2.

use iapyx_syntax::ast::{AstNode, Item, ModuleDecl, TimeunitDecl};
use iapyx_syntax::SyntaxKind::{DIRECTIVE, MODULE_ITEM};
use iapyx_syntax::SyntaxNode;

use super::{loc, Code, Diagnostic};
use crate::design::{Scale, TimeScale};
use crate::directives::{design_element_at, strip_comments};
use crate::time_rules;

pub(super) struct UnitTiming {
    scale: Option<TimeScale>,
    directives: Vec<(u32, Option<TimeScale>)>,
}

impl UnitTiming {
    pub(super) fn collect(
        root: &SyntaxNode,
        file: usize,
        diagnostics: &mut Vec<Diagnostic>,
        precisions: &mut Vec<Scale>,
    ) -> Self {
        let mut scale = None;
        let mut directives = Vec::new();
        for token in root
            .descendant_tokens()
            .filter(|token| token.kind() == DIRECTIVE)
        {
            let text = strip_comments(token.text());
            let mut words = text.split_whitespace();
            let range = token.text_range();
            match words.next() {
                Some(reset @ "`resetall") => {
                    // NetTypeHistory reports a misplaced reset once for both defaults.
                    if design_element_at(root, range.start, reset).is_some() {
                        continue;
                    }
                    scale = None;
                }
                Some("`timescale") => {
                    let text = words.collect::<Vec<_>>().join(" ");
                    if let Some(parsed) = parse_time_scale(&text) {
                        precisions.push(parsed.precision);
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
        // Every declaration counts for the global precision (IEEE 1800-2017
        // §3.14.3), also one a later one of its scope replaces.
        precisions.extend(
            root.descendants()
                .filter_map(TimeunitDecl::cast)
                .filter(|decl| decl.keyword() != Some("timeunit") || decl.precision().is_some())
                .filter_map(|decl| time_rules::declare(None, &decl).ok())
                .map(|scale| scale.precision),
        );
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
        enclosing: Option<TimeScale>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<TimeScale> {
        let start = module.syntax().text_range().start.as_u32();
        let index = self.directives.partition_point(|(at, _)| *at <= start);
        let mut scale = enclosing
            .or_else(|| {
                index
                    .checked_sub(1)
                    .and_then(|index| self.directives[index].1)
            })
            .or(self.scale);
        for decl in module.timeunits() {
            scale = apply_time_decl(scale, &decl, file, diagnostics);
        }
        scale.map(TimeScale::coherent)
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
    match time_rules::declare(fallback, decl) {
        Ok(scale) => Some(scale),
        Err(message) => {
            let range = decl
                .syntax()
                .first_token()
                .map_or_else(|| decl.syntax().text_range(), |token| token.text_range());
            diagnostics.push(Diagnostic::error(
                Code::TimeScale,
                loc(file, range),
                message,
            ));
            fallback
        }
    }
}
