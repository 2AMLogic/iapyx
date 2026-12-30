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
//! calls adds what it reads, without what it declares itself, and a default
//! argument of the function only where a call uses it (§13.5.3). The body of
//! a method declared outside its class is the one that is followed (§8.24),
//! and a method of a class is called without parentheses too (§13.5.5).
//!
//! Names and selects are compared as written, by longest static prefix
//! (§11.5.3). Only an integer literal is read as the value of an index: any
//! other index may select the same part as another, so that no report rests
//! on a value this pass does not know.

use super::super::{exported, lookup, method_arguments, Builder, MethodArgument};
use super::has_token;
use crate::names::{path, FileId, ScopeId, ScopeKind, SymbolId, SymbolKind};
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

/// An `always_comb` or `always_latch` procedure, with what it and its calls
/// reach.
pub(in crate::names) struct InferredProcedure {
    file: FileId,
    range: TextRange,
    reach: Reach,
}

/// What a procedure and the functions it calls reach.
#[derive(Default)]
struct Reach {
    /// What is written: the declaration its name starts at, when a lookup
    /// finds one, and the steps from there.
    written: Vec<(Option<SymbolId>, Vec<Step>)>,
    /// The text of the functions called that is read: their bodies, and the
    /// default arguments a call uses.
    read: Vec<ReadText>,
}

struct ReadText {
    function: SymbolId,
    file: FileId,
    range: TextRange,
    /// The default arguments within `range`, read only where a call uses
    /// them.
    unread: Vec<TextRange>,
}

impl Builder {
    /// Whether `read`, a `PATH_EXPR` of a function, is in the inferred
    /// sensitivity list of an `always_comb` or `always_latch` that calls the
    /// function, directly or not, and does not write all of it (IEEE 1800
    /// §9.2.2.2.1). What the function declares is in no list.
    pub(super) fn read_by_called_function(
        &self,
        file: FileId,
        read: &SyntaxNode,
        component: TextRange,
    ) -> bool {
        let holds = |outer: TextRange, inner: TextRange| {
            outer.start <= inner.start && inner.end <= outer.end
        };
        let (declaration, _) = self.rooted(file, read);
        self.inferred_procedures().iter().any(|procedure| {
            procedure.reach.read.iter().any(|text| {
                text.file == file
                    && holds(text.range, component)
                    && !text.unread.iter().any(|&skipped| holds(skipped, component))
                    && !declaration
                        .is_some_and(|declared| self.declared_in_function(declared, text.function))
            }) && !self.writes_all(&procedure.reach, (file, read), component)
        })
    }

    /// Whether `declared` is a formal or a local of `function`.
    fn declared_in_function(&self, declared: SymbolId, function: SymbolId) -> bool {
        let declared = &self.symbols[declared];
        let inner = declared.node.text_range();
        let within = |file: FileId, node: &SyntaxNode| {
            let outer = node.text_range();
            declared.file == file && outer.start <= inner.start && inner.end <= outer.end
        };
        let symbol = &self.symbols[function];
        let (body_file, body) = self.body_of(function);
        within(symbol.file, &symbol.node) || within(body_file, &body)
    }

    /// The `always_comb` and `always_latch` procedures, found once.
    fn inferred_procedures(&self) -> &[InferredProcedure] {
        self.inferred_procedures.get_or_init(|| {
            let mut found = Vec::new();
            for (file, source) in self.files.iter().enumerate() {
                let mut pending = vec![source.parse.syntax()];
                while let Some(node) = pending.pop() {
                    if node.kind() == ALWAYS
                        && (has_token(&node, KW_always_comb) || has_token(&node, KW_always_latch))
                    {
                        found.push(InferredProcedure {
                            file,
                            range: node.text_range(),
                            reach: self.reach(file, &node),
                        });
                    } else {
                        pending.extend(node.children());
                    }
                }
            }
            found
        })
    }

    /// Whether `procedure` writes all of what `read`, a `PATH_EXPR`, reads
    /// through the component named at `component`.
    pub(super) fn procedure_writes(
        &self,
        (procedure_file, procedure): (FileId, &SyntaxNode),
        (file, read): (FileId, &SyntaxNode),
        component: TextRange,
    ) -> bool {
        let range = procedure.text_range();
        self.inferred_procedures()
            .iter()
            .find(|found| found.file == procedure_file && found.range == range)
            .is_some_and(|found| self.writes_all(&found.reach, (file, read), component))
    }

    fn writes_all(
        &self,
        reach: &Reach,
        (file, read): (FileId, &SyntaxNode),
        component: TextRange,
    ) -> bool {
        let (declaration, qualifiers) = self.rooted(file, read);
        let (read_steps, through) = steps(read, qualifiers, Some(component));
        // The name is not one of the path, as that of a member of a call
        // result.
        let Some(through) = through else {
            return false;
        };
        let writes: Vec<Vec<Step>> = reach
            .written
            .iter()
            .filter(|(written, _)| *written == declaration)
            .map(|(_, written)| {
                let mut written = written.clone();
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

    /// What `procedure` writes, and what is read of the functions it calls,
    /// those one calls in turn included, with what they write.
    fn reach(&self, file: FileId, procedure: &SyntaxNode) -> Reach {
        let mut reach = Reach::default();
        let mut followed = BTreeSet::new();
        let mut used = BTreeSet::new();
        let mut pending = vec![(file, procedure.clone(), Vec::<TextRange>::new())];
        while let Some((file, text, unread)) = pending.pop() {
            let mut written = Vec::new();
            written_names(&text, false, &mut written);
            let mut calls = Vec::new();
            calls_under(&text, &unread, &mut calls);
            for call in calls {
                let Some(subprogram) = self.called_subprogram(file, &call.callee) else {
                    continue;
                };
                if !call.explicit && !self.is_method_call(subprogram, file, &call.callee) {
                    continue;
                }
                let symbol = &self.symbols[subprogram];
                if let Some(arguments) = &call.arguments {
                    written_actuals(&symbol.node, arguments, &mut written);
                }
                if symbol.kind != SymbolKind::Function {
                    continue;
                }
                let formals = method_arguments(&symbol.node);
                if followed.insert(subprogram) {
                    let (body_file, body) = self.body_of(subprogram);
                    let mut unread: Vec<_> = formals
                        .iter()
                        .chain(&method_arguments(&body))
                        .filter_map(|formal| Some(formal.default.as_ref()?.text_range()))
                        .collect();
                    unread.sort_by_key(|range| range.start);
                    reach.read.push(ReadText {
                        function: subprogram,
                        file: body_file,
                        range: body.text_range(),
                        unread: unread.clone(),
                    });
                    pending.push((body_file, body, unread));
                }
                let supplied = supplied_formals(&formals, call.arguments.as_ref());
                for (position, formal) in formals.iter().enumerate() {
                    let Some(default) = &formal.default else {
                        continue;
                    };
                    if !supplied.contains(&position) && used.insert((subprogram, position)) {
                        reach.read.push(ReadText {
                            function: subprogram,
                            file: symbol.file,
                            range: default.text_range(),
                            unread: Vec::new(),
                        });
                        pending.push((symbol.file, default.clone(), Vec::new()));
                    }
                }
            }
            for target in written {
                let (declaration, qualifiers) = self.rooted(file, &target);
                let (target, _) = steps(&target, qualifiers, None);
                reach.written.push((declaration, target));
            }
        }
        reach
    }

    /// The node that holds the statements of a subprogram: its declaration,
    /// or the one outside its class that completes an `extern` prototype
    /// (§8.24).
    fn body_of(&self, subprogram: SymbolId) -> (FileId, SyntaxNode) {
        let symbol = &self.symbols[subprogram];
        symbol
            .members
            .and_then(|scope| self.out_of_block_bodies.get(&scope))
            .map_or_else(
                || (symbol.file, symbol.node.clone()),
                |(body, file, _)| (*file, body.clone()),
            )
    }

    /// Whether a name written without parentheses calls `subprogram`: a
    /// method of a class (§13.5.5), and not the variable that holds the
    /// result of a function within it.
    fn is_method_call(&self, subprogram: SymbolId, file: FileId, name: &SyntaxNode) -> bool {
        let symbol = &self.symbols[subprogram];
        if self.scopes[symbol.scope].kind != ScopeKind::Class {
            return false;
        }
        let range = name.text_range();
        let within = |of: FileId, node: &SyntaxNode| {
            let outer = node.text_range();
            of == file && outer.start <= range.start && range.end <= outer.end
        };
        let (body_file, body) = self.body_of(subprogram);
        path::parse(name).segments.len() > 1
            || !(within(symbol.file, &symbol.node) || within(body_file, &body))
    }

    /// The innermost scope whose construct holds `node`.
    fn scope_around(&self, file: FileId, node: &SyntaxNode) -> ScopeId {
        let range = node.text_range();
        self.scopes
            .iter()
            .enumerate()
            .filter(|(_, scope)| scope.file == file)
            .filter_map(|(id, scope)| Some((id, scope.node.as_ref()?.text_range())))
            .chain(
                self.out_of_block_bodies
                    .iter()
                    .filter(|(_, (_, body_file, _))| *body_file == file)
                    .map(|(&id, (body, _, _))| (id, body.text_range())),
            )
            .filter(|(_, outer)| outer.start <= range.start && range.end <= outer.end)
            .min_by_key(|(_, outer)| outer.end.as_usize() - outer.start.as_usize())
            .map_or(self.unit, |(id, _)| id)
    }

    /// The declaration that the first name of a `PATH_EXPR` after the
    /// packages and classes before `::` denotes, when a lookup finds one,
    /// with the number of those qualifiers. An imported name denotes what it
    /// imports.
    fn rooted(&self, file: FileId, node: &SyntaxNode) -> (Option<SymbolId>, usize) {
        let path = path::parse(node);
        let qualifiers = path
            .links
            .iter()
            .take_while(|link| **link == path::Link::Scope)
            .count();
        let found = self
            .qualified_scope(file, node, &path.segments[..qualifiers])
            .zip(path.segments.get(qualifiers))
            .and_then(|(scope, name)| {
                let (symbol, _) = lookup(&self.tables(), scope, &name.text, None).ok()?;
                match self.symbols[symbol].kind {
                    SymbolKind::Imported {
                        package: Some(package),
                    } => exported(&self.tables(), package, &name.text),
                    _ => Some(symbol),
                }
            });
        match found {
            Some(symbol) => (Some(symbol), qualifiers),
            None => (None, 0),
        }
    }

    /// The scope a name after `qualifiers`, written at `node`, is looked up
    /// in.
    fn qualified_scope(
        &self,
        file: FileId,
        node: &SyntaxNode,
        qualifiers: &[path::Segment],
    ) -> Option<ScopeId> {
        let mut scope = self.scope_around(file, node);
        for qualifier in qualifiers {
            scope = match lookup(&self.tables(), scope, &qualifier.text, None) {
                Ok((symbol, _)) => match self.symbols[symbol].kind {
                    SymbolKind::Element(element) => self.elements[element].scope,
                    _ => return None,
                },
                Err(_) => self.elements[self.package_named(&qualifier.text)?].scope,
            };
        }
        Some(scope)
    }

    /// The task or function a call of `callee` names: a simple name, or a
    /// name of a package or a class before `::`.
    fn called_subprogram(&self, file: FileId, callee: &SyntaxNode) -> Option<SymbolId> {
        let path = path::parse(callee);
        let (last, qualifiers) = path.segments.split_last()?;
        if path.links.iter().any(|link| *link != path::Link::Scope) {
            return None;
        }
        let scope = self.qualified_scope(file, callee, qualifiers)?;
        let (symbol, _) = lookup(&self.tables(), scope, &last.text, None).ok()?;
        matches!(
            self.symbols[symbol].kind,
            SymbolKind::Function | SymbolKind::Task
        )
        .then_some(symbol)
    }
}

/// A name that may call a subprogram.
struct Call {
    callee: SyntaxNode,
    arguments: Option<SyntaxNode>,
    /// Whether it is written as a call or a task enable.
    explicit: bool,
}

/// The names under `node` that may call a subprogram, without those within
/// `unread`.
fn calls_under(node: &SyntaxNode, unread: &[TextRange], calls: &mut Vec<Call>) {
    if unread.contains(&node.text_range()) {
        return;
    }
    // A task enable or void call written without parentheses has no `CALL`.
    let callee = matches!(node.kind(), CALL | TASK_ENABLE)
        .then(|| node.child_node(PATH_EXPR))
        .flatten();
    if let Some(callee) = &callee {
        calls.push(Call {
            callee: callee.clone(),
            arguments: node.child_node(ARG_LIST),
            explicit: true,
        });
    } else if node.kind() == PATH_EXPR {
        calls.push(Call {
            callee: node.clone(),
            arguments: None,
            explicit: false,
        });
    }
    let named = callee.map(|callee| callee.text_range());
    for child in node.children() {
        if Some(child.text_range()) != named {
            calls_under(&child, unread, calls);
        }
    }
}

/// The positions of the formals that `arguments` give a value, by position or
/// by name (§13.5); the others take their defaults (§13.5.3).
fn supplied_formals(formals: &[MethodArgument], arguments: Option<&SyntaxNode>) -> BTreeSet<usize> {
    let mut supplied = BTreeSet::new();
    for (position, argument) in arguments.into_iter().flat_map(arguments_of) {
        // A named argument holds its name and its parentheses, which are
        // empty for `.name()`; an empty positional argument holds nothing.
        let named = argument
            .children_with_tokens()
            .any(|element| element.kind() == DOT);
        let value = argument
            .children()
            .any(|child| !named || (child.kind() != NAME && child.children().next().is_some()));
        if value {
            supplied.extend(formal_of(formals, position, &argument));
        }
    }
    supplied
}

/// The `ARG`s of an argument list, each with its position.
fn arguments_of(arguments: &SyntaxNode) -> Vec<(usize, SyntaxNode)> {
    let mut found = Vec::new();
    let mut position = 0;
    for element in arguments.children_with_tokens() {
        if element.kind() == COMMA {
            position += 1;
        }
        match element {
            SyntaxElement::Node(argument) if argument.kind() == ARG => {
                found.push((position, argument));
            }
            _ => {}
        }
    }
    found
}

/// The position of the formal that `argument`, written at `position`, is for.
fn formal_of(formals: &[MethodArgument], position: usize, argument: &SyntaxNode) -> Option<usize> {
    let named = argument
        .children_with_tokens()
        .any(|element| element.kind() == DOT);
    if named {
        let name = argument.child_node(NAME).and_then(|n| path::identifier(&n));
        formals
            .iter()
            .position(|formal| Some(&formal.name) == name.as_ref())
    } else {
        (position < formals.len()).then_some(position)
    }
}

/// Adds to `names` those the call of `subprogram` writes through its `output`
/// and `inout` arguments, by position or by name (§13.5).
fn written_actuals(subprogram: &SyntaxNode, arguments: &SyntaxNode, names: &mut Vec<SyntaxNode>) {
    let formals = method_arguments(subprogram);
    for (position, argument) in arguments_of(arguments) {
        let formal = formal_of(&formals, position, &argument).map(|at| &formals[at]);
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

/// The steps of a `PATH_EXPR` after its first `skipped` names, and how many of
/// them lead to the name at `component`.
fn steps(
    node: &SyntaxNode,
    skipped: usize,
    component: Option<TextRange>,
) -> (Vec<Step>, Option<usize>) {
    let mut steps = Vec::new();
    let mut through = None;
    for segment in path::parse(node).segments.into_iter().skip(skipped) {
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
