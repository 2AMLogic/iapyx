//! Whether an `always_comb` or `always_latch` procedure writes what it reads,
//! which leaves the read out of the inferred sensitivity list (IEEE 1800
//! §9.2.2.2.1, §9.2.2.3).
//! The same resolved calls distinguish output destinations from input and
//! inout reads in the implicit list of `@*` (§9.4.2.2, §13.5.1).
//!
//! What the procedure writes includes what a function it calls writes, the
//! functions that one calls in turn included (§9.2.2.2.1), and the actual
//! of an `output` or `inout` argument of a task or function it calls. The
//! body of a task adds nothing. A subprogram called by a name, simple or
//! after `::`, is the one that name resolved to at the call; a hierarchical
//! call and a method of an object are not followed. A write counts when its first name is the declaration the read's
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

use super::super::{
    constant_cast_operand, exported, lookup, method_arguments, source_loc, Builder, MethodArgument,
};
use super::has_token;
use crate::names::{path, FileId, InstanceId, ScopeId, ScopeKind, SymbolId, SymbolKind, Target};
use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind::{
    KW_always_comb, KW_always_latch, ALWAYS, ARG, ARG_LIST, CALL, CAST_EXPR, COLON, DASH_COLON,
    DOT, EXPR, LBRACKET, LVALUE, MEMBER_EXPR, NAME, NEW_EXPR, PAREN_EXPR, PATH_EXPR, PATH_NAME,
    PLUS_COLON, RBRACKET, SELECT, SELECT_EXPR, TASK_ENABLE,
};
use std::collections::{BTreeMap, BTreeSet};

/// One part of the way from a name to what is read or written.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Name(String),
    /// The lowest and highest index selected, when literals give them.
    Select(Option<(i128, i128)>),
}

/// An `always_comb` or `always_latch` procedure, with what it and its calls
/// reach.
struct InferredProcedure {
    file: FileId,
    range: TextRange,
    reach: Reach,
}

/// The tasks or functions a call denotes, each with the instance it denotes
/// it in; `None` when the name is the same in every instance.
pub(in crate::names) type Callees =
    BTreeMap<crate::design::Loc, Vec<(Option<InstanceId>, SymbolId)>>;

pub(in crate::names) struct SensitivityLists {
    inferred: Vec<InferredProcedure>,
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
    /// Whether `read`, an expression of a function that names the
    /// component, is in the inferred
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
        let declaration = self
            .read_path(file, read, component)
            .and_then(|(declaration, ..)| declaration);
        self.sensitivity_lists().inferred.iter().any(|procedure| {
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

    /// Collect the reads and writes of inferred procedures once.
    fn sensitivity_lists(&self) -> &SensitivityLists {
        self.sensitivity_lists.get_or_init(|| {
            let mut found = Vec::new();
            let callees = self.resolved_callees();
            for (file, source) in self.files.iter().enumerate() {
                let mut pending = vec![source.parse.syntax()];
                while let Some(node) = pending.pop() {
                    if node.kind() == ALWAYS
                        && (has_token(&node, KW_always_comb) || has_token(&node, KW_always_latch))
                    {
                        found.push(InferredProcedure {
                            file,
                            range: node.text_range(),
                            reach: self.reach(callees, file, &node),
                        });
                    } else {
                        pending.extend(node.children());
                    }
                }
            }
            SensitivityLists { inferred: found }
        })
    }

    fn resolved_callees(&self) -> &Callees {
        self.resolved_callees.get_or_init(|| self.callees())
    }

    fn callees(&self) -> Callees {
        let mut callees = Callees::new();
        for reference in &self.references {
            // The first site repeats `target`.
            let once = reference.target.filter(|_| reference.sites.is_empty());
            for (instance, target) in once.map(|target| (None, target)).into_iter().chain(
                reference
                    .sites
                    .iter()
                    .filter_map(|site| Some((Some(site.instance), site.target?))),
            ) {
                let (Target::Symbol(symbol) | Target::Member(symbol)) = target else {
                    continue;
                };
                if self.is_subprogram(symbol) {
                    let found = callees
                        .entry(source_loc(reference.file, &reference.node))
                        .or_default();
                    if !found.contains(&(instance, symbol)) {
                        found.push((instance, symbol));
                    }
                }
            }
        }
        callees
    }

    /// The declarations selected at a call after name resolution, including
    /// the constructor selected by the context of an unqualified `new`.
    pub(in crate::names::resolve) fn call_targets(
        &self,
        file: FileId,
        call: &SyntaxNode,
    ) -> &[(Option<InstanceId>, SymbolId)] {
        let targets = match call.kind() {
            NEW_EXPR => self.constructors.get(&source_loc(file, call)),
            kind => {
                let callee = if kind == MEMBER_EXPR {
                    PATH_NAME
                } else {
                    PATH_EXPR
                };
                call.child_node(callee)
                    .and_then(|node| self.resolved_callees().get(&source_loc(file, &node)))
            }
        };
        targets.map(Vec::as_slice).unwrap_or_default()
    }

    /// An output argument only copies out (§13.5.1). The formal is that of
    /// the call in the instances `readers` that read the argument; an input
    /// or inout in any of them is a read. A `new` calls the constructor of
    /// the class it constructs (§8.7).
    pub(super) fn output_actual(
        &self,
        file: FileId,
        call: &SyntaxNode,
        arguments: &SyntaxNode,
        component: TextRange,
        readers: &[InstanceId],
    ) -> bool {
        let targets = self.call_targets(file, call);
        let Some((position, argument)) =
            arguments_of(arguments).find(|(_, arg)| arg.text_range().contains(component.start))
        else {
            return false;
        };
        let mut read_in = targets
            .iter()
            .filter(|(instance, _)| {
                readers.is_empty() || instance.is_none_or(|instance| readers.contains(&instance))
            })
            .peekable();
        read_in.peek().is_some()
            && read_in.all(|&(_, target)| {
                let formals = method_arguments(&self.symbols[target].node);
                formal_of(&formals, position, &argument)
                    .is_some_and(|at| formals[at].direction == "output")
            })
    }

    /// Whether `procedure` writes all of what `read`, an expression, reads
    /// through the component named at `component`.
    pub(super) fn procedure_writes(
        &self,
        (procedure_file, procedure): (FileId, &SyntaxNode),
        (file, read): (FileId, &SyntaxNode),
        component: TextRange,
    ) -> bool {
        let range = procedure.text_range();
        self.sensitivity_lists()
            .inferred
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
        // The name is not one of a path, as that of a member of a call
        // result.
        let Some((declaration, read_steps, Some(through))) = self.read_path(file, read, component)
        else {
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

    /// The declaration and the steps of `read`, with how many of them lead
    /// to the name at `component`: a `PATH_EXPR`, or the members and selects
    /// written after one that parentheses or a constant cast enclose, as
    /// `(v).a`. `None` when it starts from no name, as a call result does.
    fn read_path(
        &self,
        file: FileId,
        read: &SyntaxNode,
        component: TextRange,
    ) -> Option<(Option<SymbolId>, Vec<Step>, Option<usize>)> {
        match read.kind() {
            PATH_EXPR => {
                let (declaration, qualifiers) = self.rooted(file, read);
                let (steps, through) = steps(read, qualifiers, Some(component));
                Some((declaration, steps, through))
            }
            PAREN_EXPR | EXPR => self.read_path(file, &read.children().next()?, component),
            CAST_EXPR => self.read_path(file, &constant_cast_operand(read)?, component),
            SELECT_EXPR => {
                let (declaration, mut steps, through) =
                    self.read_path(file, &read.children().next()?, component)?;
                steps.extend(
                    read.child_nodes(SELECT)
                        .map(|select| Step::Select(selected(&select))),
                );
                Some((declaration, steps, through))
            }
            MEMBER_EXPR if read.child_node(ARG_LIST).is_none() => {
                let (declaration, mut steps, mut through) =
                    self.read_path(file, &read.children().next()?, component)?;
                let name = read.child_node(PATH_NAME)?;
                steps.push(Step::Name(path::identifier(&name)?));
                if name.text_range() == component {
                    through = Some(steps.len());
                }
                steps.extend(
                    read.child_nodes(SELECT)
                        .map(|select| Step::Select(selected(&select))),
                );
                Some((declaration, steps, through))
            }
            _ => None,
        }
    }

    /// What `procedure` writes, and what is read of the functions it calls,
    /// those one calls in turn included, with what they write.
    fn reach(&self, callees: &Callees, file: FileId, procedure: &SyntaxNode) -> Reach {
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
                // A hierarchical call and a method of an object are not
                // followed.
                let links = path::parse(&call.callee).links;
                if links.iter().any(|link| *link != path::Link::Scope) {
                    continue;
                }
                let Some(&subprogram) = callees
                    .get(&source_loc(file, &call.callee))
                    .and_then(|targets| targets.first())
                    .map(|(_, target)| target)
                else {
                    continue;
                };
                if !call.explicit && !self.is_method_call(subprogram, file, &call.callee) {
                    continue;
                }
                let symbol = &self.symbols[subprogram];
                if let Some(arguments) = &call.arguments {
                    for output in
                        arguments_with_directions(&symbol.node, arguments, &["output", "inout"])
                    {
                        written_names(&output, true, &mut written);
                    }
                }
                if symbol.kind != SymbolKind::Function {
                    continue;
                }
                let formals = method_arguments(&symbol.node);
                if followed.insert(subprogram) {
                    let (body_file, body) = self.body_of(subprogram);
                    // The defaults written in this body alone: those of a
                    // prototype are elsewhere, perhaps in another file.
                    let mut unread: Vec<_> = method_arguments(&body)
                        .iter()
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
}

/// A name that may call a subprogram.
struct Call {
    callee: SyntaxNode,
    arguments: Option<SyntaxNode>,
    /// Whether it is written as a call or a task enable.
    explicit: bool,
}

/// The expression of `ancestors`, outermost first, that reads the name they
/// lead to: its innermost `PATH_EXPR` or member of an expression, with what
/// is selected from it and from the parentheses around it.
pub(super) fn read_expression(ancestors: &[SyntaxNode]) -> Option<&SyntaxNode> {
    let mut at = ancestors
        .iter()
        .rposition(|node| matches!(node.kind(), PATH_EXPR | MEMBER_EXPR))?;
    while let Some(outer) = at.checked_sub(1).map(|at| &ancestors[at]) {
        let operand = match outer.kind() {
            MEMBER_EXPR | SELECT_EXPR | PAREN_EXPR | EXPR => outer.children().next(),
            CAST_EXPR => constant_cast_operand(outer),
            _ => None,
        };
        // The operand of a cast is past its parentheses.
        let holds = operand.is_some_and(|operand| {
            let (outer, inner) = (operand.text_range(), ancestors[at].text_range());
            let cast = ancestors[at - 1].kind() == CAST_EXPR;
            outer == inner || (cast && inner.start <= outer.start && outer.end <= inner.end)
        });
        if !holds {
            break;
        }
        at -= 1;
    }
    Some(&ancestors[at])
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
    let named = callee.as_ref().map(SyntaxNode::text_range);
    for child in node.children() {
        if Some(child.text_range()) != named {
            calls_under(&child, unread, calls);
        }
    }
    // The name of the callee is collected; its indices may call too, as that
    // of `objects[f()].g()`.
    for select in callee.iter().flat_map(|callee| callee.child_nodes(SELECT)) {
        calls_under(&select, unread, calls);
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
fn arguments_of(arguments: &SyntaxNode) -> impl Iterator<Item = (usize, SyntaxNode)> + use<> {
    arguments.child_nodes(ARG).enumerate()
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

/// Actuals whose formal has one of the requested directions, matched by
/// position or name (§13.5). A mutable reference and a const reference
/// have distinct directions here.
pub(in crate::names::resolve) fn arguments_with_directions(
    subprogram: &SyntaxNode,
    arguments: &SyntaxNode,
    directions: &'static [&str],
) -> impl Iterator<Item = SyntaxNode> + use<> {
    let formals = method_arguments(subprogram);
    arguments_of(arguments)
        .filter(move |(position, argument)| {
            formal_of(&formals, *position, argument)
                .is_some_and(|at| directions.contains(&formals[at].direction))
        })
        .map(|(_, argument)| argument)
}

/// The default expressions that stand for the actuals a call omits, of the
/// formals with one of the requested directions (§13.5.3). Each is written
/// in the declaration of `subprogram`, not at the call. A call written
/// without an argument list omits them all.
pub(in crate::names::resolve) fn defaults_with_directions(
    subprogram: &SyntaxNode,
    arguments: Option<&SyntaxNode>,
    directions: &'static [&str],
) -> impl Iterator<Item = SyntaxNode> + use<> {
    let formals = method_arguments(subprogram);
    let supplied = supplied_formals(&formals, arguments);
    formals
        .into_iter()
        .enumerate()
        .filter(move |(position, formal)| {
            directions.contains(&formal.direction) && !supplied.contains(position)
        })
        .filter_map(|(_, formal)| formal.default)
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
