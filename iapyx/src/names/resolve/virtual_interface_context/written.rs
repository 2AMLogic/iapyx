//! Whether an `always_comb` or `always_latch` procedure writes what it reads,
//! which leaves the read out of the inferred sensitivity list (IEEE 1800
//! §9.2.2.2.1, §9.2.2.3).
//!
//! Names and selects are compared as written, by longest static prefix
//! (§11.5.3). Only an integer literal is read as the value of an index: any
//! other index may select the same part as another, so that no report rests
//! on a value this pass does not know.

use crate::names::path;
use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind::{
    COLON, DASH_COLON, LBRACKET, LVALUE, PATH_EXPR, PLUS_COLON, RBRACKET, SELECT,
};

/// One part of the way from a name to what is read or written.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Name(String),
    /// The lowest and highest index selected, when literals give them.
    Select(Option<(i128, i128)>),
}

/// Whether `procedure` writes all of what `read`, a `PATH_EXPR`, reads through
/// the component named at `component`.
pub(super) fn writes(procedure: &SyntaxNode, read: &SyntaxNode, component: TextRange) -> bool {
    let (read, through) = steps(read, Some(component));
    // The name is not one of the path, as that of a member of a call result.
    let Some(through) = through else {
        return false;
    };
    let mut targets = Vec::new();
    written_names(procedure, false, &mut targets);
    let writes: Vec<Vec<Step>> = targets
        .iter()
        .map(|target| {
            let (mut written, _) = steps(target, None);
            // A select of the component, or within it, that is not static
            // ends the prefix, so the whole of what it selects is written.
            if let Some(end) = written
                .iter()
                .skip(through)
                .position(|step| *step == Step::Select(None))
            {
                written.truncate(through + end);
            }
            written
        })
        // A write of the virtual interface itself writes no component of it.
        .filter(|written| written.len() >= through)
        .collect();
    covered(&read, &writes.iter().map(Vec::as_slice).collect::<Vec<_>>())
}

/// The names the assignments under `node` write; the names in the indices of
/// their targets are read.
fn written_names(node: &SyntaxNode, target: bool, names: &mut Vec<SyntaxNode>) {
    match node.kind() {
        SELECT if target => {}
        PATH_EXPR if target => names.push(node.clone()),
        kind => {
            for child in node.children() {
                written_names(&child, target || kind == LVALUE, names);
            }
        }
    }
}

/// The steps of a `PATH_EXPR`, and how many of them lead to the name at
/// `component`.
fn steps(node: &SyntaxNode, component: Option<TextRange>) -> (Vec<Step>, Option<usize>) {
    let mut steps = Vec::new();
    let mut through = None;
    for segment in path::parse(node).segments {
        steps.push(Step::Name(segment.text));
        if Some(segment.node.text_range()) == component {
            through = Some(steps.len());
        }
        steps.extend(
            segment
                .selects
                .iter()
                .map(|select| Step::Select(selected(select))),
        );
    }
    (steps, through)
}

/// The indices a `SELECT` selects, `[i]`, `[h:l]`, `[s+:w]` or `[s-:w]`, when
/// they are written as integer literals.
fn selected(select: &SyntaxNode) -> Option<(i128, i128)> {
    let mut operator = None;
    let mut sides = [String::new(), String::new()];
    for element in select.children_with_tokens() {
        let text = match &element {
            SyntaxElement::Token(token) => match token.kind() {
                LBRACKET | RBRACKET => continue,
                kind @ (COLON | PLUS_COLON | DASH_COLON) => {
                    operator = Some(kind);
                    continue;
                }
                _ => token.text(),
            },
            SyntaxElement::Node(node) => node.text(),
        };
        sides[usize::from(operator.is_some())].push_str(text);
    }
    let literal = |text: &str| text.trim().replace('_', "").parse::<i128>().ok();
    let first = literal(&sides[0])?;
    let Some(operator) = operator else {
        return Some((first, first));
    };
    let second = literal(&sides[1])?;
    match operator {
        PLUS_COLON => Some((first, first.checked_add(second.checked_sub(1)?)?)),
        DASH_COLON => Some((first.checked_sub(second.checked_sub(1)?)?, first)),
        _ => Some((first.min(second), first.max(second))),
    }
}

/// Whether `writes`, each the rest of a written prefix, together write all of
/// what the rest of a read, `read`, names.
fn covered(read: &[Step], writes: &[&[Step]]) -> bool {
    if writes.iter().any(|write| write.is_empty()) {
        return true;
    }
    let Some((step, rest)) = read.split_first() else {
        return false;
    };
    // The indices written in whole at this select, by one write or several.
    if let Step::Select(Some((low, high))) = *step {
        let mut whole: Vec<_> = writes
            .iter()
            .filter_map(|write| match write {
                [Step::Select(Some(range))] => Some(*range),
                _ => None,
            })
            .collect();
        whole.sort_unstable();
        let mut next = low;
        for (from, to) in whole {
            if from <= next && to >= next {
                if to >= high {
                    return true;
                }
                next = to + 1;
            }
        }
    }
    let within: Vec<&[Step]> = writes
        .iter()
        .filter(|write| match (step, &write[0]) {
            (Step::Select(Some((low, high))), Step::Select(Some((from, to)))) => {
                from <= low && high <= to
            }
            (Step::Select(_), Step::Select(_)) => true,
            (read, written) => read == written,
        })
        .map(|write| &write[1..])
        .collect();
    !within.is_empty() && covered(rest, &within)
}
