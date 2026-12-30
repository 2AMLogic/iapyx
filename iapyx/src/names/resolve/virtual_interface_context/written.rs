//! Whether an `always_comb` or `always_latch` procedure writes what it reads,
//! which leaves the read out of the inferred sensitivity list (IEEE 1800
//! §9.2.2.2.1, §9.2.2.3).
//!
//! What the procedure writes includes what a function it calls writes, the
//! functions that one calls in turn included (§9.2.2.2.1), and the actual
//! of an `output` or `inout` argument of a task or function it calls. The
//! body of a task adds nothing. A subprogram is found by its name, simple or
//! after `::`; a hierarchical call and a method of an object are not
//! followed. A write counts when its first name is the declaration the read's
//! first name is, so that a local of a function hides no write of the
//! variable it shadows.
//!
//! The same calls decide what the list reads: a function the procedure
//! calls adds what it reads, without what it declares itself.
//!
//! Names and selects are compared as written, by longest static prefix
//! (§11.5.3). Only an integer literal is read as the value of an index: any
//! other index may select the same part as another, so that no report rests
//! on a value this pass does not know.

use super::super::{lookup, method_arguments, Builder};
use super::has_token;
use crate::names::{path, FileId, ScopeId, SymbolId, SymbolKind};
use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind::{
    KW_always_comb, KW_always_latch, ALWAYS, ARG, ARG_LIST, CALL, COLON, COMMA, DASH_COLON, DOT,
    LBRACKET, LVALUE, NAME, PATH_EXPR, PLUS_COLON, RBRACKET, SELECT, TASK_ENABLE,
};
use std::collections::BTreeSet;

/// One part of the way from a name to what is read or written.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Name(String),
    /// The lowest and highest index selected, when literals give them.
    Select(Option<(i128, i128)>),
}

/// An `always_comb` or `always_latch` procedure that calls a function, with
/// what its calls reach.
pub(in crate::names) struct InferredProcedure {
    file: FileId,
    node: SyntaxNode,
    reach: Reach,
}

/// What a procedure and the functions it calls reach.
struct Reach {
    /// The `PATH_EXPR`s written, each with the file it is in.
    written: Vec<(FileId, SyntaxNode)>,
    functions: BTreeSet<SymbolId>,
}

impl Builder {
    /// Whether `read`, a `PATH_EXPR` of the body of a function, is in the
    /// inferred sensitivity list of an `always_comb` or `always_latch` that
    /// calls the function, directly or not, and does not write all of it
    /// (IEEE 1800 §9.2.2.2.1). What the function declares is in no list.
    pub(super) fn read_by_called_function(
        &self,
        file: FileId,
        read: &SyntaxNode,
        component: TextRange,
    ) -> bool {
        let inside = |symbol: SymbolId| {
            let symbol = &self.symbols[symbol];
            let outer = symbol.node.text_range();
            symbol.file == file && outer.start <= component.start && component.end <= outer.end
        };
        let procedures = self
            .inferred_procedures
            .get_or_init(|| self.inferred_procedures());
        let declaration = self.first_declaration(file, read);
        procedures.iter().any(|procedure| {
            procedure.reach.functions.iter().any(|&function| {
                inside(function)
                    && !declaration.is_some_and(|declared| {
                        let declared = &self.symbols[declared];
                        let inner = declared.node.text_range();
                        let outer = self.symbols[function].node.text_range();
                        declared.file == file
                            && outer.start <= inner.start
                            && inner.end <= outer.end
                    })
            }) && !self.procedure_writes((procedure.file, &procedure.node), (file, read), component)
        })
    }

    /// The `always_comb` and `always_latch` procedures that call a function.
    fn inferred_procedures(&self) -> Vec<InferredProcedure> {
        let mut found = Vec::new();
        for (file, source) in self.files.iter().enumerate() {
            let mut pending = vec![source.parse.syntax()];
            while let Some(node) = pending.pop() {
                if node.kind() == ALWAYS
                    && (has_token(&node, KW_always_comb) || has_token(&node, KW_always_latch))
                {
                    let reach = self.reach(file, &node);
                    if !reach.functions.is_empty() {
                        found.push(InferredProcedure { file, node, reach });
                    }
                } else {
                    pending.extend(node.children());
                }
            }
        }
        found
    }

    /// Whether `procedure` writes all of what `read`, a `PATH_EXPR`, reads
    /// through the component named at `component`.
    pub(super) fn procedure_writes(
        &self,
        (procedure_file, procedure): (FileId, &SyntaxNode),
        (file, read): (FileId, &SyntaxNode),
        component: TextRange,
    ) -> bool {
        let (read_steps, through) = steps(read, Some(component));
        // The name is not one of the path, as that of a member of a call
        // result.
        let Some(through) = through else {
            return false;
        };
        let writes: Vec<Vec<Step>> = self
            .written_in(
                procedure_file,
                procedure,
                self.first_declaration(file, read),
            )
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
        covered(
            &read_steps,
            &writes.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        )
    }

    /// The `PATH_EXPR`s written by `procedure` and by the functions it calls
    /// whose first name is `declaration`.
    fn written_in(
        &self,
        file: FileId,
        procedure: &SyntaxNode,
        declaration: Option<SymbolId>,
    ) -> Vec<SyntaxNode> {
        self.reach(file, procedure)
            .written
            .into_iter()
            .filter(|(file, target)| self.first_declaration(*file, target) == declaration)
            .map(|(_, target)| target)
            .collect()
    }

    /// What `procedure` writes, and the functions it calls, those one calls
    /// in turn included, with what they write.
    fn reach(&self, file: FileId, procedure: &SyntaxNode) -> Reach {
        let mut targets = Vec::new();
        let mut followed = BTreeSet::new();
        let mut bodies = vec![(file, procedure.clone())];
        while let Some((file, body)) = bodies.pop() {
            let mut written = Vec::new();
            written_names(&body, false, &mut written);
            let mut calls = Vec::new();
            calls_under(&body, &mut calls);
            for (callee, arguments) in calls {
                let Some(subprogram) = self.called_subprogram(file, &callee) else {
                    continue;
                };
                let symbol = &self.symbols[subprogram];
                if let Some(arguments) = arguments {
                    written_actuals(&symbol.node, &arguments, &mut written);
                }
                if symbol.kind == SymbolKind::Function && followed.insert(subprogram) {
                    bodies.push((symbol.file, symbol.node.clone()));
                }
            }
            targets.extend(written.into_iter().map(|target| (file, target)));
        }
        Reach {
            written: targets,
            functions: followed,
        }
    }

    /// The innermost scope whose construct holds `node`.
    fn scope_around(&self, file: FileId, node: &SyntaxNode) -> ScopeId {
        let range = node.text_range();
        self.scopes
            .iter()
            .enumerate()
            .filter(|(_, scope)| scope.file == file)
            .filter_map(|(id, scope)| Some((id, scope.node.as_ref()?.text_range())))
            .filter(|(_, outer)| outer.start <= range.start && range.end <= outer.end)
            .min_by_key(|(_, outer)| outer.end.as_usize() - outer.start.as_usize())
            .map_or(self.unit, |(id, _)| id)
    }

    /// The declaration the first name of a `PATH_EXPR` denotes where it is
    /// written, when a simple name lookup finds one.
    fn first_declaration(&self, file: FileId, node: &SyntaxNode) -> Option<SymbolId> {
        let path = path::parse(node);
        let first = path.segments.first()?;
        let scope = self.scope_around(file, node);
        lookup(&self.tables(), scope, &first.text, None)
            .ok()
            .map(|(symbol, _)| symbol)
    }

    /// The task or function a call of `callee` names: a simple name, or a
    /// name of a package or a class before `::`.
    fn called_subprogram(&self, file: FileId, callee: &SyntaxNode) -> Option<SymbolId> {
        let path = path::parse(callee);
        let mut scope = self.scope_around(file, callee);
        let (last, qualifiers) = path.segments.split_last()?;
        if path.links.iter().any(|link| *link != path::Link::Scope) {
            return None;
        }
        for qualifier in qualifiers {
            scope = match lookup(&self.tables(), scope, &qualifier.text, None) {
                Ok((symbol, _)) => match self.symbols[symbol].kind {
                    SymbolKind::Element(element) => self.elements[element].scope,
                    _ => return None,
                },
                Err(_) => self.elements[self.package_named(&qualifier.text)?].scope,
            };
        }
        let (symbol, _) = lookup(&self.tables(), scope, &last.text, None).ok()?;
        matches!(
            self.symbols[symbol].kind,
            SymbolKind::Function | SymbolKind::Task
        )
        .then_some(symbol)
    }
}

/// The calls under `node`: the name called and the argument list, if any.
fn calls_under(node: &SyntaxNode, calls: &mut Vec<(SyntaxNode, Option<SyntaxNode>)>) {
    // A task enable or void call written without parentheses has no `CALL`.
    if matches!(node.kind(), CALL | TASK_ENABLE) {
        if let Some(callee) = node.child_node(PATH_EXPR) {
            calls.push((callee, node.child_node(ARG_LIST)));
        }
    }
    for child in node.children() {
        calls_under(&child, calls);
    }
}

/// Adds to `names` those the call of `subprogram` writes through its `output`
/// and `inout` arguments, by position or by name (§13.5).
fn written_actuals(subprogram: &SyntaxNode, arguments: &SyntaxNode, names: &mut Vec<SyntaxNode>) {
    let formals = method_arguments(subprogram);
    let mut position = 0;
    for element in arguments.children_with_tokens() {
        if element.kind() == COMMA {
            position += 1;
        }
        let SyntaxElement::Node(argument) = element else {
            continue;
        };
        if argument.kind() != ARG {
            continue;
        }
        let named = argument
            .children_with_tokens()
            .any(|element| element.kind() == DOT);
        let formal = if named {
            let name = argument.child_node(NAME).and_then(|n| path::identifier(&n));
            formals
                .iter()
                .find(|formal| Some(&formal.name) == name.as_ref())
        } else {
            formals.get(position)
        };
        if formal.is_some_and(|formal| matches!(formal.direction, "output" | "inout")) {
            written_names(&argument, true, names);
        }
    }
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
